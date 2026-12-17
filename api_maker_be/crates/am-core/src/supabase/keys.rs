//! The keys of a project and the role of a caller, as Supabase's gateway and PostgREST decide it.
//!
//! | The request carries | Role |
//! |---|---|
//! | `apikey` = the legacy anon JWT, or a `sb_publishable_…` key | `anon` |
//! | plus `Authorization: Bearer <user JWT>` | the JWT's `role` (`authenticated`), its claims |
//! | `apikey` = the legacy `service_role` JWT, or a `sb_secret_…` key | `service_role` |
//!
//! A project which came from a local Supabase keeps the keys its CLI gives every local project (they are public, and
//! in its `.env`) : `.env` does not change. Any other project gets keys made once, kept in `api_maker/data/keys.json`
//! (never committed). The environment wins over both (`SUPABASE_JWT_SECRET`, `SUPABASE_ANON_KEY`…). User tokens are
//! signed with a key of P-256 of the project (ES256, published at `/auth/v1/.well-known/jwks.json`) ; tokens signed with
//! the JWT secret (HS256) are taken too. Besides, the tokens of the issuers of `[auth.third_party]`
//! ([`super::third_party`]), everywhere but in Auth.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use am_crypto::jws::{self, EcKey, Keys as JwsKeys, Refused};
use am_supabase::rest::error::ApiError;
use serde_json::{Map, Value, json};

/// The JWT secret every local Supabase project of the CLI has (CLI 3.6, public : it is in the docs and the CLI).
pub const LOCAL_JWT_SECRET: &str = "super-secret-jwt-token-with-at-least-32-characters-long";
/// The publishable key of a local Supabase project.
pub const LOCAL_PUBLISHABLE_KEY: &str = "sb_publishable_ACJWlzQHlZjBrEguHvfOxg_3BJgxAaH";
/// The secret key of a local Supabase project.
pub const LOCAL_SECRET_KEY: &str = "sb_secret_N7UND0UgjKTVK-Uodkm0Hg_xSvEMPvz";
/// When the legacy keys of a local Supabase project expire.
const LOCAL_KEYS_EXPIRE: i64 = 1_983_812_996;

/// The keys of a project.
#[derive(Debug, Clone)]
pub struct ProjectKeys {
    /// The JWT secret (HS256) : the legacy keys and the tokens signed before.
    pub jwt_secret: String,
    /// The legacy anon key (a JWT).
    pub anon_key: String,
    /// The legacy `service_role` key (a JWT).
    pub service_role_key: String,
    /// The publishable keys (`sb_publishable_…`), the default first.
    pub publishable: Vec<String>,
    /// The secret keys (`sb_secret_…`), the default first.
    pub secret: Vec<String>,
    /// The key user tokens are signed with.
    pub signing: EcKey,
    /// Other public keys tokens are checked with (a key which was rotated out).
    pub verifying: Vec<(String, Vec<u8>)>,
    /// The issuers of `[auth.third_party]` and the keys they publish : their tokens are taken besides the project's own.
    pub third_party: Arc<super::third_party::ThirdPartyKeys>,
}

/// What checks a token : the claims it gives, or the answer of the service which refused it.
type Check<'a> = &'a dyn Fn(&str, i64) -> Result<Map<String, Value>, ApiError>;

/// The kind of key a request came with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyKind {
    /// A publishable key or the legacy anon key.
    Public,
    /// A secret key or the legacy `service_role` key.
    Secret,
}

/// Who a request is from.
#[derive(Debug, Clone, PartialEq)]
pub struct Caller {
    /// The role it runs as : `anon`, `authenticated`, `service_role`.
    pub role: String,
    /// The claims of its JWT (the key's when it carries no user token).
    pub claims: Map<String, Value>,
    /// The user token it carried, as it came.
    pub user_token: Option<String>,
    /// The kind of API key.
    pub key: KeyKind,
}

impl Caller {
    /// Whether the role is not the anonymous one : a refused right is then 403, else 401.
    #[must_use]
    pub fn authenticated(&self) -> bool {
        self.role != "anon"
    }

    /// The id of the user (`sub`).
    #[must_use]
    pub fn user_id(&self) -> Option<&str> {
        self.claims.get("sub").and_then(Value::as_str)
    }

    /// The claims as JSON text.
    #[must_use]
    pub fn claims_text(&self) -> String {
        Value::Object(self.claims.clone()).to_string()
    }
}

/// A random text of letters and digits.
fn random_text(length: usize) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut bytes = vec![0_u8; length];
    let _ = getrandom::fill(&mut bytes);
    bytes.iter().map(|byte| LETTERS[usize::from(*byte) % LETTERS.len()] as char).collect()
}

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

/// The file `[auth] signing_keys_path` names : a path beside `api_maker/config.toml`, or beside the settings of
/// `supabase/` (`supabase gen signing-key --append` writes `./signing_keys.json` there), else one of the folder the
/// program runs in.
/// In none of them, it is the one which is missing beside the settings of the project (`local` : those of Supabase).
fn signing_keys_file(folder: &Path, path: &str, local: bool) -> PathBuf {
    let path = path.trim_start_matches("./");
    let own = folder.join(path);
    let of_supabase = folder.parent().unwrap_or(folder).join("supabase").join(path);
    let missing = if local { of_supabase.clone() } else { own.clone() };
    [own, of_supabase, PathBuf::from(path)].into_iter().find(|file| file.is_file()).unwrap_or(missing)
}

impl ProjectKeys {
    /// The keys of a project : the environment first (`SUPABASE_JWT_SECRET`, `SUPABASE_ANON_KEY`,
    /// `SUPABASE_SERVICE_ROLE_KEY`, `SUPABASE_PUBLISHABLE_KEY`, `SUPABASE_SECRET_KEY`), then `[auth]` of the settings,
    /// then the keys of a local Supabase project (`from_supabase`), then the ones kept in `data/keys.json` (made when
    /// missing).
    ///
    /// # Errors
    ///
    /// When `data/keys.json` can not be read or written, or holds no key.
    pub fn load(
        project: &am_supabase::config::Project,
        data: &Path,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Self, String> {
        let kept_file = data.join("keys.json");
        let mut kept: Map<String, Value> = match std::fs::read_to_string(&kept_file) {
            Ok(text) => {
                object(serde_json::from_str(&text).map_err(|error| format!("{} : {error}", kept_file.display()))?)
            }
            Err(_) => Map::new(),
        };
        let mut changed = false;
        let mut kept_text = |name: &str, make: &dyn Fn() -> String, changed: &mut bool| -> String {
            if let Some(found) = kept.get(name).and_then(Value::as_str) {
                return found.to_owned();
            }
            let made = make();
            kept.insert(name.to_owned(), Value::String(made.clone()));
            *changed = true;
            made
        };
        let from_env = |name: &str| env(name).filter(|value| !value.is_empty());
        let local = project.from_supabase;

        let jwt_secret = from_env("SUPABASE_JWT_SECRET")
            .or_else(|| project.text("auth.jwt_secret").map(str::to_owned))
            .unwrap_or_else(|| {
                if local {
                    LOCAL_JWT_SECRET.to_owned()
                } else {
                    kept_text("jwt_secret", &|| random_text(48), &mut changed)
                }
            });
        let legacy = |role: &str| -> String {
            if local && jwt_secret == LOCAL_JWT_SECRET {
                jws::sign_hs256(
                    &object(json!({ "iss": "supabase-demo", "role": role, "exp": LOCAL_KEYS_EXPIRE })),
                    jwt_secret.as_bytes(),
                )
            } else {
                jws::sign_hs256(
                    &object(
                        json!({ "iss": "supabase", "ref": project.name, "role": role, "iat": 1_765_000_000, "exp": 2_080_000_000 }),
                    ),
                    jwt_secret.as_bytes(),
                )
            }
        };
        let anon_key = from_env("SUPABASE_ANON_KEY").unwrap_or_else(|| legacy("anon"));
        let service_role_key = from_env("SUPABASE_SERVICE_ROLE_KEY").unwrap_or_else(|| legacy("service_role"));
        let publishable = vec![from_env("SUPABASE_PUBLISHABLE_KEY").unwrap_or_else(|| {
            if local {
                LOCAL_PUBLISHABLE_KEY.to_owned()
            } else {
                kept_text("publishable_key", &|| format!("sb_publishable_{}", random_text(31)), &mut changed)
            }
        })];
        let secret = vec![from_env("SUPABASE_SECRET_KEY").unwrap_or_else(|| {
            if local {
                LOCAL_SECRET_KEY.to_owned()
            } else {
                kept_text("secret_key", &|| format!("sb_secret_{}", random_text(31)), &mut changed)
            }
        })];
        // The signing key : a JWK file the settings name (Supabase's `signing_keys_path`), else the kept one.
        let signing = match project.text("auth.signing_keys_path") {
            Some(path) => {
                let file = signing_keys_file(data.parent().unwrap_or(data), path, local);
                let failed = |why: String| format!("[auth] signing_keys_path : {} : {why}", file.display());
                let text = std::fs::read_to_string(&file).map_err(|error| failed(error.to_string()))?;
                let keys: Value = serde_json::from_str(&text).map_err(|error| failed(error.to_string()))?;
                let first = match &keys {
                    Value::Array(list) => list.first().cloned().unwrap_or(Value::Null),
                    other => other.clone(),
                };
                EcKey::from_jwk(&first).map_err(|error| failed(error.to_string()))?
            }
            None => match (
                kept.get("signing_kid").and_then(Value::as_str),
                kept.get("signing_pkcs8").and_then(Value::as_str),
            ) {
                (Some(kid), Some(pkcs8)) => {
                    use base64::Engine as _;
                    let bytes =
                        base64::engine::general_purpose::STANDARD.decode(pkcs8).map_err(|error| error.to_string())?;
                    EcKey::from_pkcs8(kid, &bytes).map_err(|error| error.to_string())?
                }
                _ => {
                    use base64::Engine as _;
                    let kid = uuid::Uuid::new_v4().to_string();
                    let key = EcKey::generate(&kid).map_err(|error| error.to_string())?;
                    kept.insert("signing_kid".to_owned(), Value::String(kid));
                    kept.insert(
                        "signing_pkcs8".to_owned(),
                        Value::String(base64::engine::general_purpose::STANDARD.encode(key.pkcs8())),
                    );
                    changed = true;
                    key
                }
            },
        };
        if changed {
            std::fs::create_dir_all(data).map_err(|error| format!("{} : {error}", data.display()))?;
            let text = serde_json::to_string_pretty(&Value::Object(kept)).unwrap_or_default();
            write_private(&kept_file, &text).map_err(|error| format!("{} : {error}", kept_file.display()))?;
        }
        let third_party = Arc::new(super::third_party::ThirdPartyKeys::of(project.third_party.clone()));
        Ok(Self {
            jwt_secret,
            anon_key,
            service_role_key,
            publishable,
            secret,
            signing,
            verifying: Vec::new(),
            third_party,
        })
    }

    /// The JWKS : the public halves of the signing keys.
    #[must_use]
    pub fn jwks(&self) -> Value {
        json!({ "keys": [self.signing.public_jwk()] })
    }

    /// Checks a JWT : HS256 with the JWT secret, ES256 with the signing keys, and a token of an issuer of
    /// `[auth.third_party]` with the keys it publishes ; `exp` without leeway. What Realtime and API Maker's own APIs
    /// take : `/rest/v1`, `/graphql/v1`, Storage and the functions check a token as their service does
    /// ([`super::tokens`]), PostgREST with 30 seconds of leeway.
    ///
    /// # Errors
    ///
    /// Why it was refused.
    pub fn verify(&self, token: &str, now: i64) -> Result<Map<String, Value>, Refused> {
        let own = self.verify_own(token, now);
        if matches!(own, Err(Refused::Algorithm(_) | Refused::Signature)) && !self.third_party.issuers().is_empty() {
            return self.third_party.verify(token, now).unwrap_or(own);
        }
        own
    }

    /// Checks a JWT with the project's own keys only : HS256 with the JWT secret, ES256 with the signing keys. What
    /// Supabase's Auth takes.
    ///
    /// # Errors
    ///
    /// Why it was refused.
    pub fn verify_own(&self, token: &str, now: i64) -> Result<Map<String, Value>, Refused> {
        let signing = self.signing.public_bytes();
        let mut public: Vec<(&str, &[u8])> = vec![(self.signing.kid.as_str(), signing.as_slice())];
        for (kid, bytes) in &self.verifying {
            public.push((kid.as_str(), bytes.as_slice()));
        }
        jws::verify(token, &JwsKeys { secret: Some(self.jwt_secret.as_bytes()), public }, now)
    }

    /// The kind of an API key, and the claims it stands for : the legacy keys' own, the anon or service role key's for
    /// a publishable or secret key. `None` for a text which is no key of the project.
    #[must_use]
    pub fn api_key(&self, key: &str, now: i64) -> Option<(KeyKind, Map<String, Value>)> {
        if self.publishable.iter().any(|found| found == key) {
            return jws::read_unchecked(&self.anon_key).map(|(_, claims)| (KeyKind::Public, claims));
        }
        if self.secret.iter().any(|found| found == key) {
            return jws::read_unchecked(&self.service_role_key).map(|(_, claims)| (KeyKind::Secret, claims));
        }
        if key.starts_with("eyJ") {
            let claims = self.verify_own(key, now).ok()?;
            let kind = if claims.get("role").and_then(Value::as_str) == Some("service_role") {
                KeyKind::Secret
            } else {
                KeyKind::Public
            };
            return Some((kind, claims));
        }
        None
    }

    /// The keys of [`super::tokens`] : the secret, the project's own public keys, the keys of the issuers.
    fn token_keys<'a>(
        &'a self,
        own: &'a [(String, Vec<u8>)],
        outside: &'a [(String, Value)],
    ) -> super::tokens::Keys<'a> {
        super::tokens::Keys {
            secret: self.jwt_secret.as_bytes(),
            own: own.iter().map(|(kid, public)| (kid.as_str(), public.as_slice())).collect(),
            outside,
        }
    }

    /// The project's own public keys : the signing key, then the ones rotated out.
    fn own_keys(&self) -> Vec<(String, Vec<u8>)> {
        std::iter::once((self.signing.kid.clone(), self.signing.public_bytes()))
            .chain(self.verifying.iter().cloned())
            .collect()
    }

    /// Checks a user token as a service of Supabase does, with every key : the secret, the project's own, those of the
    /// issuers of `[auth.third_party]`, which are read again for a key id one of them has not published yet.
    fn checked_with_every_key<T, E>(
        &self,
        token: &str,
        check: impl FnOnce(&super::tokens::Keys<'_>) -> Result<T, E>,
    ) -> Result<T, E> {
        let own = self.own_keys();
        let checked = self.third_party.with_keys(|outside| check(&self.token_keys(&own, outside)));
        if checked.is_err() {
            self.third_party.ask_again_for(token);
        }
        checked
    }

    /// The caller of a request, from its `apikey` and `Authorization` headers, as PostgREST takes it (`/rest/v1`,
    /// `/graphql/v1`) : the user's token may be one of an issuer of `[auth.third_party]`.
    ///
    /// # Errors
    ///
    /// 401 when there is no key or a key which is not the project's ; PostgREST's answer to a token it refuses.
    pub fn caller(&self, apikey: Option<&str>, authorization: Option<&str>, now: i64) -> Result<Caller, ApiError> {
        self.caller_checked(apikey, authorization, now, &|token, now| {
            self.checked_with_every_key(token, |keys| super::tokens::postgrest(token, keys, now))
        })
    }

    /// [`Self::caller`] as Supabase's Auth takes it : the project's own tokens only.
    ///
    /// # Errors
    ///
    /// 401 when there is no key or a key which is not the project's ; for a token Auth refuses, code `bad_jwt` with
    /// what Auth says after `invalid JWT: unable to parse or verify signature, `.
    pub fn caller_own(&self, apikey: Option<&str>, authorization: Option<&str>, now: i64) -> Result<Caller, ApiError> {
        self.caller_checked(apikey, authorization, now, &|token, now| {
            let own = self.own_keys();
            super::tokens::gotrue(token, &self.token_keys(&own, &[]), now)
                .map_err(|said| ApiError::new(403, "bad_jwt", said))
        })
    }

    /// [`Self::caller`] as Storage takes it.
    ///
    /// # Errors
    ///
    /// 401 when there is no key or a key which is not the project's ; for a token Storage refuses, code `AccessDenied`
    /// with Storage's words.
    pub fn caller_storage(
        &self,
        apikey: Option<&str>,
        authorization: Option<&str>,
        now: i64,
    ) -> Result<Caller, ApiError> {
        self.caller_checked(apikey, authorization, now, &|token, now| {
            self.checked_with_every_key(token, |keys| super::tokens::storage(token, keys, now))
                .map_err(|said| ApiError::new(403, "AccessDenied", said))
        })
    }

    /// The claims of the token of a request to a function with `verify_jwt`, as the Edge Runtime checks it.
    ///
    /// # Errors
    ///
    /// Why the Edge Runtime refuses it.
    pub fn function_claims(&self, token: &str, now: i64) -> Result<Map<String, Value>, super::tokens::FunctionRefusal> {
        self.checked_with_every_key(token, |keys| super::tokens::edge_runtime(token, keys, now))
    }

    /// Whether a text is an opaque key of the project (`sb_publishable_…`, `sb_secret_…`).
    fn is_opaque_key(&self, text: &str) -> bool {
        self.publishable.iter().chain(&self.secret).any(|key| key == text)
    }

    fn caller_checked(
        &self,
        apikey: Option<&str>,
        authorization: Option<&str>,
        now: i64,
        verify: Check<'_>,
    ) -> Result<Caller, ApiError> {
        let bearer = authorization
            .and_then(|value| value.strip_prefix("Bearer ").or_else(|| value.strip_prefix("bearer ")))
            .map(str::trim)
            .filter(|token| !token.is_empty());
        let key = apikey.map(str::trim).filter(|key| !key.is_empty()).or(bearer);
        let Some(key) = key else {
            return Err(ApiError::new(401, "", "No API key found in request")
                .hint("No `apikey` request header or url param was found."));
        };
        let Some((kind, key_claims)) = self.api_key(key, now) else {
            return Err(ApiError::new(401, "", "Invalid API key")
                .hint("Double check your Supabase `anon` or `service_role` API key."));
        };
        // A user token in `Authorization` decides the role ; a key there is the key. Anything else there is a token, which
        // the service checks : Supabase's gateway passes it on as it came, a text which is no JWT too.
        let token = bearer.filter(|token| *token != key && !self.is_opaque_key(token));
        match token {
            Some(token) => match verify(token, now) {
                Ok(claims) => Ok(Caller {
                    role: claims.get("role").and_then(Value::as_str).unwrap_or("anon").to_owned(),
                    claims,
                    user_token: Some(token.to_owned()),
                    key: kind,
                }),
                Err(refused) => Err(refused),
            },
            None => Ok(Caller {
                role: key_claims.get("role").and_then(Value::as_str).unwrap_or("anon").to_owned(),
                claims: key_claims,
                user_token: None,
                key: kind,
            }),
        }
    }
}

/// Writes a file only its owner reads.
///
/// # Errors
///
/// The file can not be written.
pub fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    std::io::Write::write_all(&mut options.open(path)?, text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = include_str!("../../../../tools/supabase_to_api_maker_project/supabase/config.jsonc");

    /// A Supabase project of a settings file.
    fn of_supabase(name: &'static str, text: &str) -> am_supabase::config::Project {
        let file = am_supabase::config::SupabaseFile { name, text: text.to_owned() };
        am_supabase::config::Project::read(None, Some(&file), &no_env).expect("read")
    }

    fn no_env(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn a_project_of_a_local_supabase_keeps_its_keys() {
        let folder = tempfile::tempdir().expect("a folder");
        let project = of_supabase("config.jsonc", SAMPLE);
        let keys = ProjectKeys::load(&project, folder.path(), &no_env).expect("keys");
        assert_eq!(keys.jwt_secret, LOCAL_JWT_SECRET);
        assert_eq!(
            keys.anon_key,
            "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJpc3MiOiJzdXBhYmFzZS1kZW1vIiwicm9sZSI6ImFub24iLCJleHAiOjE5ODM4MTI5OTZ9.CRXP1A7WOeoJeXxjNni43kdQwgnWNReilDMblYTn_I0"
        );
        assert_eq!(
            keys.service_role_key,
            "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJpc3MiOiJzdXBhYmFzZS1kZW1vIiwicm9sZSI6InNlcnZpY2Vfcm9sZSIsImV4cCI6MTk4MzgxMjk5Nn0.EGIM96RAZx35lJzdJsyH-qQwv8Hdp7fsn3W0YpN81IU"
        );
        assert_eq!(keys.publishable, [LOCAL_PUBLISHABLE_KEY]);
        assert_eq!(keys.secret, [LOCAL_SECRET_KEY]);
        // The signing key is made once and kept.
        let again = ProjectKeys::load(&project, folder.path(), &no_env).expect("keys");
        assert_eq!(again.signing.kid, keys.signing.kid);
        assert_eq!(again.jwks(), keys.jwks());
    }

    #[test]
    fn a_project_alone_makes_its_keys_once() {
        let folder = tempfile::tempdir().expect("a folder");
        let project =
            am_supabase::config::Project::read(Some("[project]\nname = \"alone\"\n"), None, &no_env).expect("read");
        let keys = ProjectKeys::load(&project, folder.path(), &no_env).expect("keys");
        assert!(keys.publishable[0].starts_with("sb_publishable_"));
        assert!(keys.secret[0].starts_with("sb_secret_"));
        assert_ne!(keys.jwt_secret, LOCAL_JWT_SECRET);
        let again = ProjectKeys::load(&project, folder.path(), &no_env).expect("keys");
        assert_eq!(
            (&again.jwt_secret, &again.publishable, &again.secret),
            (&keys.jwt_secret, &keys.publishable, &keys.secret)
        );
        // The environment wins.
        let env = |name: &str| {
            (name == "SUPABASE_JWT_SECRET").then(|| "from-the-environment-0123456789-0123456789".to_owned())
        };
        let from_env = ProjectKeys::load(&project, folder.path(), &env).expect("keys");
        assert_eq!(from_env.jwt_secret, "from-the-environment-0123456789-0123456789");
    }

    #[test]
    fn the_signing_key_is_read_beside_the_settings_which_name_it() {
        use base64::Engine as _;
        let app = tempfile::tempdir().expect("a folder");
        let (folder, supabase) = (app.path().join("api_maker"), app.path().join("supabase"));
        let data = folder.join("data");
        for made in [&data, &supabase] {
            std::fs::create_dir_all(made).expect("a folder");
        }
        // A list of private JWKs : the private half is the 32 bytes after the fixed start of the PKCS#8.
        let write = |folder: &Path, kid: &str| {
            let key = EcKey::generate(kid).expect("a key");
            let mut jwk = key.public_jwk();
            jwk["d"] = json!(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&key.pkcs8()[36..68]));
            std::fs::write(folder.join("signing_keys.json"), json!([jwk]).to_string()).expect("written");
        };
        // The words of `supabase gen signing-key` : this line in supabase/config.toml, and the file beside it.
        let settings = "project_id = \"app\"\n[auth]\nsigning_keys_path = \"./signing_keys.json\"\n";
        let project = of_supabase("config.toml", settings);
        let said = ProjectKeys::load(&project, &data, &no_env).expect_err("no file yet");
        let missing = supabase.join("signing_keys.json").display().to_string();
        assert!(said.contains("signing_keys_path") && said.contains(&missing), "{said}");
        write(&supabase, "of-supabase");
        assert_eq!(ProjectKeys::load(&project, &data, &no_env).expect("keys").signing.kid, "of-supabase");
        write(&folder, "of-api-maker");
        assert_eq!(ProjectKeys::load(&project, &data, &no_env).expect("keys").signing.kid, "of-api-maker");
    }

    #[test]
    fn the_role_comes_from_the_key_and_the_user_token() {
        let folder = tempfile::tempdir().expect("a folder");
        let project = of_supabase("config.jsonc", SAMPLE);
        let keys = ProjectKeys::load(&project, folder.path(), &no_env).expect("keys");
        let now = 1_800_000_000;
        let anon = keys.caller(Some(LOCAL_PUBLISHABLE_KEY), None, now).expect("anon");
        assert_eq!((anon.role.as_str(), anon.key), ("anon", KeyKind::Public));
        assert!(!anon.authenticated());
        let service = keys.caller(Some(LOCAL_SECRET_KEY), None, now).expect("service");
        assert_eq!(service.role, "service_role");
        assert_eq!(service.claims.get("role"), Some(&json!("service_role")));
        let legacy =
            keys.caller(Some(&keys.anon_key.clone()), Some(&format!("Bearer {}", keys.anon_key)), now).expect("legacy");
        assert_eq!(legacy.role, "anon");
        let token =
            jws::sign_es256(&object(json!({ "sub": "u1", "role": "authenticated", "exp": now + 60 })), &keys.signing)
                .expect("signed");
        let user = keys.caller(Some(LOCAL_PUBLISHABLE_KEY), Some(&format!("Bearer {token}")), now).expect("user");
        assert_eq!((user.role.as_str(), user.user_id()), ("authenticated", Some("u1")));
        assert!(user.authenticated());
        // Refusals.
        assert_eq!(keys.caller(None, None, now).map_err(|error| error.status), Err(401));
        assert_eq!(keys.caller(Some("sb_publishable_nope"), None, now).map_err(|error| error.status), Err(401));
        let expired =
            keys.caller(Some(LOCAL_PUBLISHABLE_KEY), Some(&format!("Bearer {token}")), now + 120).expect_err("expired");
        assert_eq!((expired.status, expired.code.as_str(), expired.message.as_str()), (401, "PGRST303", "JWT expired"));
        let forged = jws::sign_hs256(&object(json!({ "role": "service_role" })), b"another secret");
        assert_eq!(
            keys.caller(Some(LOCAL_PUBLISHABLE_KEY), Some(&format!("Bearer {forged}")), now)
                .map_err(|error| error.code),
            Err("PGRST301".to_owned())
        );
    }
}
