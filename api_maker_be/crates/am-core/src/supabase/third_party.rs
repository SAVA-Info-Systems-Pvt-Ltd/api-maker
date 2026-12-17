//! The tokens of other services the endpoints take besides the project's own (`[auth.third_party]`) : Firebase, Auth0,
//! AWS Cognito, Clerk, WorkOS, and issuers of OpenID Connect of one's own. The Supabase CLI gives PostgREST, Storage,
//! Realtime and the functions the keys these issuers publish ; Auth takes only the project's own tokens. Here a token is
//! taken when its `iss` is one of these issuers, a key that issuer publishes signed it, and it has not expired : with the
//! leeway of the service which checks it, as for the project's own tokens ([`super::tokens`] : PostgREST gives `exp` 30
//! seconds). Its `role` claim is its role, `anon` when it has none, as PostgREST decides.
//!
//! The keys are read when the project starts, then every hour, and once more (not more than once a minute) for a key id
//! the issuer did not publish yet : one which rotated its keys since.

use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use am_crypto::jws::Refused;
use am_supabase::config::ThirdParty;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use parking_lot::{Mutex, RwLock};
use serde_json::{Map, Value};

/// How often the keys are read again.
pub const READ_EVERY: Duration = Duration::from_secs(60 * 60);
/// A token with a key id nobody published reads the keys again, not more often than this.
const READ_AGAIN_AFTER: Duration = Duration::from_secs(60);

/// The issuers of `[auth.third_party]` and the keys they publish, as last read.
#[derive(Debug, Default)]
pub struct ThirdPartyKeys {
    issuers: Vec<ThirdParty>,
    /// The keys, each with the issuer which published it.
    keys: RwLock<Vec<(String, Value)>>,
    /// When a token with a key id nobody published last made the keys be read again.
    asked_again: Mutex<Option<Instant>>,
}

impl ThirdPartyKeys {
    /// The issuers the settings name, no key read yet.
    #[must_use]
    pub fn of(issuers: Vec<ThirdParty>) -> Self {
        Self { issuers, ..Self::default() }
    }

    /// The issuers.
    #[must_use]
    pub fn issuers(&self) -> &[ThirdParty] {
        &self.issuers
    }

    /// How many keys are kept, of every issuer.
    #[must_use]
    pub fn count(&self) -> usize {
        self.keys.read().len()
    }

    /// Reads the keys of every issuer : its `/.well-known/openid-configuration` names a `jwks_uri`, which holds them. An
    /// issuer which could not be read keeps the keys read before. Why each one failed, after the setting which names it.
    pub async fn read(&self) -> Vec<String> {
        let mut failed = Vec::new();
        let mut read: Vec<(String, Value)> = Vec::new();
        let mut not_read: Vec<&str> = Vec::new();
        for issuer in &self.issuers {
            match keys_of(&issuer.issuer).await {
                Ok(keys) => read.extend(keys.into_iter().map(|key| (issuer.issuer.clone(), key))),
                Err(why) => {
                    failed.push(format!("{} : {why}", issuer.setting));
                    not_read.push(&issuer.issuer);
                }
            }
        }
        let mut keys = self.keys.write();
        read.extend(keys.iter().filter(|(issuer, _)| not_read.contains(&issuer.as_str())).cloned());
        *keys = read;
        failed
    }

    /// Checks a token of an issuer of the settings. `None` when its `iss` is none of them : it is no token of theirs.
    pub fn verify(self: &Arc<Self>, token: &str, now: i64) -> Option<Result<Map<String, Value>, Refused>> {
        if self.issuers.is_empty() {
            return None;
        }
        let (header, claims) = am_crypto::jws::read_unchecked(token)?;
        let said = claims.get("iss").and_then(Value::as_str)?;
        let issuer = self.issuers.iter().find(|known| crate::oidc::same_issuer(&known.issuer, said))?;
        let algorithm = header.get("alg").and_then(Value::as_str).unwrap_or_default();
        let kid = header.get("kid").and_then(Value::as_str);
        let Some((signed, signature)) = token.rsplit_once('.') else { return Some(Err(Refused::Malformed)) };
        let Ok(signature) = URL_SAFE_NO_PAD.decode(signature.trim_end_matches('=')) else {
            return Some(Err(Refused::Malformed));
        };
        let keys = self.keys.read();
        let candidates: Vec<&Value> = keys
            .iter()
            .filter(|(of, _)| *of == issuer.issuer)
            .map(|(_, key)| key)
            .filter(|key| key.get("use").and_then(Value::as_str).is_none_or(|purpose| purpose == "sig"))
            .filter(|key| kid.is_none_or(|kid| key.get("kid").and_then(Value::as_str) == Some(kid)))
            .collect();
        if candidates.is_empty() {
            drop(keys);
            self.read_again();
            return Some(Err(Refused::Algorithm(algorithm.to_owned())));
        }
        if !candidates.iter().any(|key| crate::oidc::key_verifies(key, algorithm, signed.as_bytes(), &signature)) {
            return Some(Err(Refused::Signature));
        }
        if let Some(expires) = claims.get("exp").and_then(Value::as_f64)
            && expires <= now as f64
        {
            return Some(Err(Refused::Expired));
        }
        Some(Ok(claims))
    }

    /// The keys as last read, each with its issuer.
    pub fn with_keys<R>(&self, read: impl FnOnce(&[(String, Value)]) -> R) -> R {
        read(&self.keys.read())
    }

    /// A token which names an issuer of the settings and a key id that issuer has not published yet : its keys are read
    /// again behind the request (it may have rotated them since).
    pub fn ask_again_for(self: &Arc<Self>, token: &str) {
        if self.issuers.is_empty() {
            return;
        }
        let Some((header, claims)) = am_crypto::jws::read_unchecked(token) else { return };
        let (Some(kid), Some(said)) =
            (header.get("kid").and_then(Value::as_str), claims.get("iss").and_then(Value::as_str))
        else {
            return;
        };
        let Some(issuer) = self.issuers.iter().find(|known| crate::oidc::same_issuer(&known.issuer, said)) else {
            return;
        };
        let known = self
            .keys
            .read()
            .iter()
            .any(|(of, key)| *of == issuer.issuer && key.get("kid").and_then(Value::as_str) == Some(kid));
        if !known {
            self.read_again();
        }
    }

    /// Reads the keys again behind the request, not more often than once a minute.
    fn read_again(self: &Arc<Self>) {
        {
            let mut asked = self.asked_again.lock();
            if asked.is_some_and(|at| at.elapsed() < READ_AGAIN_AFTER) {
                return;
            }
            *asked = Some(Instant::now());
        }
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            let keys = Arc::clone(self);
            runtime.spawn(async move {
                for why in keys.read().await {
                    tracing::warn!(%why, "the keys of an issuer of [auth.third_party] could not be read again");
                }
            });
        }
    }

    /// Reads the keys every hour, as long as the project runs.
    pub fn keep_reading(self: &Arc<Self>) {
        if self.issuers.is_empty() {
            return;
        }
        let keys: Weak<Self> = Arc::downgrade(self);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(READ_EVERY).await;
                let Some(keys) = keys.upgrade() else { return };
                for why in keys.read().await {
                    tracing::warn!(%why, "the keys of an issuer of [auth.third_party] could not be read again");
                }
            }
        });
    }
}

/// The keys an issuer publishes, as the Supabase CLI reads them : its discovery document names a `jwks_uri`, and the set
/// there holds keys.
async fn keys_of(issuer: &str) -> Result<Vec<Value>, String> {
    let discovery = crate::oidc::discover(issuer).await?;
    let keys = crate::oidc::keys(&discovery.jwks_uri, true).await?;
    if keys.is_empty() {
        return Err(format!(
            "JWKS at URL \"{}\" as discovered from \"{issuer}\" does not contain any JWK keys",
            discovery.jwks_uri
        ));
    }
    Ok(keys.as_ref().clone())
}

#[cfg(test)]
#[path = "third_party_tests.rs"]
mod tests;
