//! The codes to come back with when the phone or the key of the second factor is lost (`[auth.mfa.recovery_codes]`) : ten of
//! them, shown once, each good once (`/factors/recovery-codes`). They are a factor of their own kind beside the others, never
//! the only one. After five wrong ones nobody tries for a quarter of an hour.
//!
//! On GoTrue's tables (`auth.mfa_recovery_code_sets`, `auth.mfa_recovery_codes`), hashed as GoTrue hashes them (Argon2id, in
//! the PHC form) : the codes of a project which moved here, or back, are still good.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD_NO_PAD;
use serde_json::{Map, Value, json};

use super::audit;
use super::mail::{self, Change};
use super::mfa::{self, Of};
use super::users::field;
use super::{AuthError, Result, Settings, no_method, nowhere, ok, params};
use crate::supabase::{Asked, Context, Reply};

/// How many codes a person gets.
const COUNT: usize = 10;
/// The letters of a code.
const LENGTH: usize = 16;
/// How many wrong ones may be tried in a row.
const MOST_WRONG: i64 = 5;
/// How long nobody tries after them, in minutes.
const LOCKED_MINUTES: i64 = 15;
/// The letters codes are made of : Base32, in small letters.
const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyz234567";
/// The name of the factor, when its owner gives none.
const NAME: &str = "Recovery codes";
/// The way of a session one of them raised.
const METHOD: &str = "mfa/recovery_code";
/// What a mail says of them.
const CHANGE: Change<'_> =
    Change { factor_type: "recovery_code", old_email: "", old_phone: "", provider: "", to: None };

/// A new code.
fn code() -> String {
    let mut bytes = [0_u8; LENGTH];
    let _ = getrandom::fill(&mut bytes);
    bytes.iter().map(|byte| char::from(LETTERS[usize::from(byte & 31)])).collect()
}

/// A code as somebody typed it in, written as it was given : no space, no dash, small letters.
fn plain(typed: &str) -> String {
    typed.chars().filter(|letter| *letter != '-' && !letter.is_whitespace()).collect::<String>().to_lowercase()
}

/// Argon2id of a code : `memory` in KiB, `passes`, `lanes`.
fn argon2id(code: &str, salt: &[u8], (memory, passes, lanes): (u32, u32, u32), length: usize) -> Option<Vec<u8>> {
    let params = argon2::Params::new(memory, passes, lanes, Some(length)).ok()?;
    let mut out = vec![0_u8; length];
    argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params)
        .hash_password_into(code.as_bytes(), salt, &mut out)
        .ok()?;
    Some(out)
}

/// The hash of a code, as GoTrue writes it.
fn hash_of(code: &str) -> Option<String> {
    const COST: (u32, u32, u32) = (19_456, 2, 1);
    let mut salt = [0_u8; 16];
    getrandom::fill(&mut salt).ok()?;
    let digest = argon2id(code, &salt, COST, 32)?;
    let (memory, passes, lanes) = COST;
    let (salt, digest) = (STANDARD_NO_PAD.encode(salt), STANDARD_NO_PAD.encode(digest));
    Some(format!("$argon2id$v=19$m={memory},t={passes},p={lanes}${salt}${digest}"))
}

/// Whether a code is the one of a hash. A hash which is none of these, or asks for more than a server gives, is no match.
fn is_of(hash: &str, code: &str) -> bool {
    let read = || {
        let mut parts = hash.strip_prefix("$argon2id$v=19$")?.split('$');
        let (cost, salt, digest) = (parts.next()?, parts.next()?, parts.next()?);
        let mut cost = cost.split(',');
        let mut number = |name: &str| cost.next()?.strip_prefix(name)?.strip_prefix('=')?.parse::<u32>().ok();
        let (memory, passes, lanes) = (number("m")?, number("t")?, number("p")?);
        let fits = parts.next().is_none()
            && (1..=20).contains(&passes)
            && (1..=16).contains(&lanes)
            && (8 * lanes..=1024 * 1024).contains(&memory);
        let (salt, digest) = (STANDARD_NO_PAD.decode(salt).ok()?, STANDARD_NO_PAD.decode(digest).ok()?);
        (fits && salt.len() >= 8 && digest.len() >= 16).then_some((memory, passes, lanes, salt, digest))
    };
    let Some((memory, passes, lanes, salt, digest)) = read() else { return false };
    argon2id(code, &salt, (memory, passes, lanes), digest.len())
        .is_some_and(|made| am_crypto::hash::same_secret(&made, &digest))
}

/// New codes and their hashes. (Each hash takes some milliseconds and 19 MB : not on the threads which answer.)
async fn made() -> Result<(Vec<String>, Vec<String>)> {
    let work = || {
        let mut codes: Vec<String> = Vec::with_capacity(COUNT);
        while codes.len() < COUNT {
            let code = code();
            if !codes.contains(&code) {
                codes.push(code);
            }
        }
        let hashes: Option<Vec<String>> = codes.iter().map(|code| hash_of(code)).collect();
        Some((codes, hashes?))
    };
    let failed = || AuthError::unexpected("Error generating recovery codes");
    tokio::task::spawn_blocking(work).await.ok().flatten().ok_or_else(failed)
}

/// `/factors/recovery-codes`, `…/verify`, `…/regenerate`.
///
/// # Errors
///
/// What each step refuses, in GoTrue's words.
pub(super) async fn route(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    of: Of<'_>,
    step: &str,
    now: i64,
) -> Result<Reply> {
    match (asked.method.as_str(), step) {
        ("GET", "") => status(context, of).await,
        ("POST", "") => generate(context, settings, asked, of).await,
        ("DELETE", "") => delete(context, settings, asked, of).await,
        ("POST", "/verify") => verify(context, settings, asked, of, now).await,
        ("POST", "/regenerate") => regenerate(context, settings, asked, of).await,
        (_, "" | "/verify" | "/regenerate") => Ok(no_method()),
        _ => Ok(nowhere(step)),
    }
}

fn not_enrolled() -> AuthError {
    AuthError::new(404, "mfa_factor_not_found", "The user has not enrolled recovery codes")
}

fn low(what: &str) -> AuthError {
    AuthError::new(403, "insufficient_aal", format!("AAL2 required to {what} recovery codes"))
}

/// The codes of a user : the set, its factor, how many there are and are left, whether nobody may try now.
async fn set_of(context: &Context, of: Of<'_>) -> Result<Option<Value>> {
    context
        .sql_json(
            "SELECT json_build_object('id', s.id, 'factor', s.mfa_factor_id, 'locked', coalesce(s.verification_locked_until > now(), false), \
             'name', (SELECT f.friendly_name FROM auth.mfa_factors f WHERE f.id = s.mfa_factor_id), \
             'total', (SELECT count(*) FROM auth.mfa_recovery_codes c WHERE c.mfa_recovery_code_set_id = s.id), \
             'remaining', (SELECT count(*) FROM auth.mfa_recovery_codes c WHERE c.mfa_recovery_code_set_id = s.id \
               AND c.consumed_at IS NULL))::text FROM auth.mfa_recovery_code_sets s WHERE s.user_id = $1::uuid",
            &[Some(of.id().to_owned())],
        )
        .await
        .map_err(|error| AuthError::database("Database error finding recovery code set", &error))
}

/// `GET` : how many are left. Never a code.
async fn status(context: &Context, of: Of<'_>) -> Result<Reply> {
    let set = set_of(context, of).await?.ok_or_else(not_enrolled)?;
    Ok(ok(&json!({
        "id": set["factor"], "type": "recovery_code", "total": set["total"], "remaining": set["remaining"],
    })))
}

/// The answer which shows the codes, this one time.
fn shown(factor: &str, name: &str, codes: &[String]) -> Reply {
    let mut answer = json!({ "id": factor, "type": "recovery_code" });
    if !name.is_empty() {
        answer["friendly_name"] = json!(name);
    }
    answer["total"] = json!(codes.len());
    answer["codes"] = json!(codes);
    ok(&answer)
}

fn may_make(settings: &Settings, of: Of<'_>, what: &str) -> Result<()> {
    if !settings.recovery_codes_enroll {
        let said = "MFA enroll is disabled for recovery codes";
        return Err(AuthError::new(422, "mfa_recovery_codes_enroll_not_enabled", said));
    }
    if of.session.raised { Ok(()) } else { Err(low(what)) }
}

/// `POST` : the first codes of a user who has another factor.
async fn generate(context: &Context, settings: &Settings, asked: &Asked, of: Of<'_>) -> Result<Reply> {
    let body = params::of_any(asked, &params::MAKE_RECOVERY_CODES);
    let body = if settings.recovery_codes_enroll { body? } else { Map::new() };
    may_make(settings, of, "generate")?;
    let there = || {
        let said = "Recovery codes are already enrolled for this user, use regenerate to rotate them";
        AuthError::new(422, "mfa_verified_factor_exists", said)
    };
    if set_of(context, of).await?.is_some() {
        return Err(there());
    }
    let name = body.get("friendly_name").and_then(Value::as_str).filter(|name| !name.trim().is_empty()).unwrap_or(NAME);
    let had = mfa::may_enroll(context, settings, of, name).await?;
    let usable = |kind: &str| match kind {
        "totp" => settings.totp_verify,
        "phone" => settings.phone_factor.verify,
        "webauthn" => settings.webauthn_verify,
        _ => false,
    };
    if !had.iter().any(|factor| factor.verified && usable(&factor.kind)) {
        let said = "At least one other verified factor is required to generate recovery codes";
        return Err(AuthError::new(422, "mfa_recovery_codes_sole_factor", said));
    }
    let (codes, hashes) = made().await?;
    let factor = uuid::Uuid::new_v4().to_string();
    context
        .sql(
            "WITH factor AS (INSERT INTO auth.mfa_factors (id, user_id, friendly_name, factor_type, status, created_at, updated_at, secret) \
               VALUES ($1::uuid, $2::uuid, $3::text, 'recovery_code', 'verified', now(), now(), '') RETURNING id), \
             made AS (INSERT INTO auth.mfa_recovery_code_sets (id, user_id, mfa_factor_id) \
               SELECT gen_random_uuid(), $2::uuid, id FROM factor RETURNING id) \
             INSERT INTO auth.mfa_recovery_codes (id, mfa_recovery_code_set_id, code_hash) \
             SELECT gen_random_uuid(), made.id, hash FROM made, jsonb_array_elements_text($4::jsonb) AS hash",
            &[
                Some(factor.clone()),
                Some(of.id().to_owned()),
                Some(name.to_owned()),
                Some(json!(hashes).to_string()),
            ],
        )
        .await
        .map_err(|error| {
            if error.code() == Some("23505") {
                there()
            } else {
                AuthError::database("Database error creating recovery codes", &error)
            }
        })?;
    let about = json!({ "count": codes.len(), "factor_id": factor });
    mfa::note(context, settings, asked, of, audit::RECOVERY_CODES_GENERATED, about).await;
    mail::notify(context, settings, mail::Kind::FactorEnrolled, of.id(), CHANGE).await;
    Ok(shown(&factor, name, &codes))
}

/// `POST …/regenerate` : new codes in the place of the old ones.
async fn regenerate(context: &Context, settings: &Settings, asked: &Asked, of: Of<'_>) -> Result<Reply> {
    may_make(settings, of, "regenerate")?;
    let set = set_of(context, of).await?.ok_or_else(not_enrolled)?;
    let (codes, hashes) = made().await?;
    let done = context
        .sql(
            "WITH held AS (UPDATE auth.mfa_recovery_code_sets SET failed_verification_count = 0, verification_locked_until = NULL, \
               updated_at = now() WHERE id = $1::uuid RETURNING id), \
             gone AS (DELETE FROM auth.mfa_recovery_codes c USING held WHERE c.mfa_recovery_code_set_id = held.id RETURNING c.id), \
             made AS (INSERT INTO auth.mfa_recovery_codes (id, mfa_recovery_code_set_id, code_hash) \
               SELECT gen_random_uuid(), held.id, hash FROM held, jsonb_array_elements_text($2::jsonb) AS hash RETURNING id) \
             SELECT id::text FROM held",
            &[set["id"].as_str().map(str::to_owned), Some(json!(hashes).to_string())],
        )
        .await
        .map_err(|error| AuthError::database("Database error replacing recovery codes", &error))?;
    if done.rows.is_empty() {
        return Err(not_enrolled());
    }
    let about = json!({ "count": codes.len(), "factor_id": set["factor"] });
    mfa::note(context, settings, asked, of, audit::RECOVERY_CODES_REGENERATED, about).await;
    Ok(shown(field(&set, "factor").unwrap_or_default(), field(&set, "name").unwrap_or_default(), &codes))
}

fn wrong() -> AuthError {
    AuthError::new(422, "mfa_verification_failed", "Invalid recovery code entered")
}

fn locked() -> AuthError {
    let said = "Too many failed verification attempts, try again later";
    AuthError::new(429, "mfa_recovery_codes_locked", said)
}

/// `POST …/verify` : one of them raises the session of the caller, and is used up.
async fn verify(context: &Context, settings: &Settings, asked: &Asked, of: Of<'_>, now: i64) -> Result<Reply> {
    if !settings.recovery_codes_verify {
        let said = "MFA verification is disabled for recovery codes";
        return Err(AuthError::new(422, "mfa_recovery_codes_verify_not_enabled", said));
    }
    let body = params::of(asked, &params::USE_RECOVERY_CODE)?;
    let typed = plain(body.get("code").and_then(Value::as_str).unwrap_or_default());
    if typed.is_empty() {
        return Err(AuthError::validation("Code needs to be non-empty"));
    }
    let set = set_of(context, of).await?.ok_or_else(wrong)?;
    if set["locked"].as_bool().unwrap_or(false) {
        return Err(locked());
    }
    let factor = field(&set, "factor").unwrap_or_default();
    let kept = context
        .sql(
            "SELECT id::text, code_hash FROM auth.mfa_recovery_codes WHERE mfa_recovery_code_set_id = $1::uuid \
             AND consumed_at IS NULL ORDER BY created_at, id",
            &[set["id"].as_str().map(str::to_owned)],
        )
        .await
        .map_err(|error| AuthError::database("Database error finding recovery codes", &error))?;
    // Each one is compared, whichever it is : how long it takes does not tell.
    let compared = move || {
        let mut found = None;
        for row in &kept.rows {
            let (Some(Some(id)), Some(Some(hash))) = (row.first(), row.get(1)) else { continue };
            if is_of(hash, &typed) && found.is_none() {
                found = Some(id.clone());
            }
        }
        found
    };
    let found = tokio::task::spawn_blocking(compared).await.ok().flatten();
    mfa::attempted(context, settings, of, (factor, "recovery_code"), found.is_some()).await?;
    let Some(found) = found else { return Err(tried(context, of).await?) };
    let token = mfa::token_of_raised(context, settings, of, METHOD, now).await?;
    let used = context
        .sql(
            "WITH held AS (SELECT id FROM auth.mfa_recovery_code_sets WHERE user_id = $1::uuid \
               AND (verification_locked_until IS NULL OR verification_locked_until <= now()) FOR UPDATE), \
             used AS (UPDATE auth.mfa_recovery_codes c SET consumed_at = now() FROM held WHERE c.id = $2::uuid \
               AND c.consumed_at IS NULL AND c.mfa_recovery_code_set_id = held.id RETURNING c.id), \
             reset AS (UPDATE auth.mfa_recovery_code_sets s SET failed_verification_count = 0, verification_locked_until = NULL, \
               updated_at = now() FROM held WHERE s.id = held.id AND EXISTS (SELECT 1 FROM used) RETURNING s.id) \
             SELECT (SELECT count(*) - 1 FROM auth.mfa_recovery_codes c, held WHERE c.mfa_recovery_code_set_id = held.id \
               AND c.consumed_at IS NULL)::text FROM used",
            &[Some(of.id().to_owned()), Some(found)],
        )
        .await
        .map_err(|error| AuthError::database("Database error consuming recovery code", &error))?;
    // One which another request used meanwhile is a wrong one.
    let Some(left) = used.rows.first().and_then(|row| row.first().cloned().flatten()) else {
        return Err(tried(context, of).await?);
    };
    let raised = mfa::raise(context, settings, of, factor, None, METHOD, token).await?;
    let about = json!({ "factor_id": factor, "remaining": left.parse::<u64>().unwrap_or_default() });
    mfa::raising(context, settings, asked, of, audit::RECOVERY_CODES_VERIFIED, about).await;
    Ok(raised)
}

/// Counts a wrong code : what it is answered.
async fn tried(context: &Context, of: Of<'_>) -> Result<AuthError> {
    let sql = format!(
        "UPDATE auth.mfa_recovery_code_sets s SET failed_verification_count = tries.count, updated_at = now(), \
         verification_locked_until = CASE WHEN tries.count >= {MOST_WRONG} THEN now() + interval '{LOCKED_MINUTES} minutes' END \
         FROM (SELECT id, CASE WHEN verification_locked_until <= now() THEN 1 ELSE failed_verification_count + 1 END AS count \
               FROM auth.mfa_recovery_code_sets WHERE user_id = $1::uuid \
               AND (verification_locked_until IS NULL OR verification_locked_until <= now()) FOR UPDATE) AS tries \
         WHERE s.id = tries.id RETURNING s.id::text"
    );
    let counted = context
        .sql(&sql, &[Some(of.id().to_owned())])
        .await
        .map_err(|error| AuthError::database("Database error recording failed verification", &error))?;
    Ok(if counted.rows.is_empty() { locked() } else { wrong() })
}

/// `DELETE` : the codes go.
async fn delete(context: &Context, settings: &Settings, asked: &Asked, of: Of<'_>) -> Result<Reply> {
    if !of.session.raised {
        return Err(low("delete"));
    }
    let set = set_of(context, of).await?.ok_or_else(not_enrolled)?;
    let factor = field(&set, "factor").unwrap_or_default();
    // Who came in with one of them has lost the other factor : without the codes they would be shut out.
    if of.session.factor.as_deref() == Some(factor) {
        let said = "Recovery codes cannot be deleted from a session that was verified with a recovery code. Verify with another \
                    factor first, or unenroll the factor you have lost access to.";
        return Err(AuthError::new(422, "mfa_recovery_codes_in_use", said));
    }
    let removed = json!({ "id": factor, "factor_type": "recovery_code", "status": "verified" });
    mfa::remove(context, of.id(), &removed).await?;
    mfa::note(context, settings, asked, of, audit::RECOVERY_CODES_DELETED, json!({ "factor_id": factor })).await;
    mail::notify(context, settings, mail::Kind::FactorUnenrolled, of.id(), CHANGE).await;
    Ok(ok(&json!({ "id": factor })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_made_and_read_as_gotrue_does() {
        let code = code();
        assert_eq!(code.len(), LENGTH);
        assert!(code.bytes().all(|letter| LETTERS.contains(&letter)), "{code}");
        assert_eq!(plain(" ABCD-efgh 2345\t"), "abcdefgh2345");
    }

    #[test]
    fn a_hash_is_the_one_gotrue_writes() {
        let hash = hash_of("abcdefghijklmnop").unwrap();
        assert!(hash.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"), "{hash}");
        assert!(is_of(&hash, "abcdefghijklmnop"));
        assert!(!is_of(&hash, "abcdefghijklmnoq"));
        for broken in ["", "$argon2id$", "$argon2i$v=19$m=19456,t=2,p=1$AAAA$AAAA", &hash[..hash.len() - 30]] {
            assert!(!is_of(broken, "abcdefghijklmnop"), "{broken}");
        }
        // More memory than a server gives for it.
        let heavy = hash.replace("m=19456", "m=4194304");
        assert!(!is_of(&heavy, "abcdefghijklmnop"));
    }
}
