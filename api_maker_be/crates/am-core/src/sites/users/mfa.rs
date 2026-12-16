//! The second step of a sign in (`MfaMUtils`) : codes of an authenticator app, and recovery codes which are spent
//! once.
//!
//! The root user turns factors on for the whole installation. The factors are alternatives : a person proves one
//! of them, so a phone which is lost does not lock everybody out.
//!
//! A challenge lives in the Redis of the installation under an opaque token (`mfa-challenge`), in the JSON the
//! Node.js backend writes, so a sign in started on one backend can end on the other.

use std::sync::Arc;

use bson::{Bson, Document, doc};
use serde_json::{Map, Value, json};
use sha2::Digest as _;

use am_value::js::value::{is_truthy, to_number, to_text};

use super::{totp, user_by_id_from_database, write_user};
use crate::app::{App, collection};
use crate::consts::status;
use crate::error::Thrown;
use crate::request::ApiRequest;
use crate::throttle::Limit;

const DEFAULT_CHALLENGE_EXPIRES_SECONDS: f64 = 600.0;
const DEFAULT_MAX_ATTEMPTS: f64 = 5.0;
const DEFAULT_RECOVERY_CODES: f64 = 10.0;
const DEFAULT_ISSUER: &str = "Admin Panel";

/// The codes of one person which are looked at in a quarter of an hour, over all of its challenges : a new sign in
/// does not give a new set of tries. A try is counted before its code is looked at ([`Limit`]), so no more than
/// these are ever looked at, however many come at the same moment; a code which is right forgets them.
const CODES_OF_PERSON: Limit = Limit { name: "mfa-login-throttle", most: 10, window_seconds: 900 };
const TOO_MANY_CODES: &str = "Too many failed verification attempts. Please wait a few minutes and try again.";

pub(crate) const TOTP: &str = "TOTP";
pub(crate) const RECOVERY_CODE: &str = "RECOVERY_CODE";
const VERIFY: &str = "VERIFY";
const ENROLL_TOTP: &str = "ENROLL_TOTP";

const EXPIRED: &str = "Your verification session has expired. Please sign in again.";

/// What the root user decided about second factors (`getPolicy`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Policy {
    pub(crate) totp_enabled: bool,
    pub(crate) recovery_codes_enabled: bool,
    pub(crate) challenge_expires_seconds: i64,
    pub(crate) max_attempts: i64,
    pub(crate) recovery_codes_count: usize,
    pub(crate) issuer: String,
}

/// The active settings of the root user.
pub(crate) async fn root_settings(app: &App) -> Result<Option<Arc<Document>>, Thrown> {
    app.find_one(collection::ROOT_USER_SETTINGS, doc! { "active": true }).await
}

/// A setting as a number in a range : what is no positive number is the fallback, the rest is floored and kept
/// in the range.
fn clamp(value: Option<&Bson>, min: f64, max: f64, fallback: f64) -> f64 {
    let number = value.map_or(f64::NAN, to_number);
    if !number.is_finite() || number <= 0.0 { fallback } else { number.floor().clamp(min, max) }
}

#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "small numbers in a range")]
pub(crate) fn policy(settings: Option<&Document>) -> Policy {
    let truthy = |key: &str| settings.and_then(|settings| settings.get(key)).is_some_and(is_truthy);
    let value = |key: &str| settings.and_then(|settings| settings.get(key));
    Policy {
        totp_enabled: truthy("totpLoginEnabled"),
        recovery_codes_enabled: !matches!(value("recoveryCodesEnabled"), Some(Bson::Boolean(false))),
        challenge_expires_seconds: clamp(
            value("mfaChallengeExpiresInSeconds"),
            120.0,
            3600.0,
            DEFAULT_CHALLENGE_EXPIRES_SECONDS,
        ) as i64,
        max_attempts: clamp(value("mfaMaxAttempts"), 1.0, 20.0, DEFAULT_MAX_ATTEMPTS) as i64,
        recovery_codes_count: clamp(value("mfaRecoveryCodesCount"), 5.0, 20.0, DEFAULT_RECOVERY_CODES) as usize,
        issuer: value("mfaIssuerName")
            .filter(|issuer| is_truthy(issuer))
            .map_or_else(|| DEFAULT_ISSUER.to_owned(), to_text),
    }
}

/// The error of a step, as the routes of second factors answer it (`MfaMUtils.error`).
pub(crate) fn error(message: &str, code: i32) -> Thrown {
    Thrown::Errors(vec![doc! { "message": message, "code": code }])
}

fn now_millis() -> i64 {
    bson::DateTime::now().timestamp_millis()
}

/// The second factors of a person, also when it has none yet.
fn mfa_of(user: &Document) -> Document {
    user.get_document("mfa").cloned().unwrap_or_default()
}

fn unused_recovery_codes(mfa: &Document) -> usize {
    match mfa.get("recoveryCodes") {
        Some(Bson::Array(codes)) => codes
            .iter()
            .filter(|code| !code.as_document().and_then(|code| code.get("used")).is_some_and(is_truthy))
            .count(),
        _ => 0,
    }
}

fn ip_address(request: &ApiRequest) -> String {
    match request.header("x-forwarded-for") {
        Some(forwarded) if !forwarded.is_empty() => forwarded.split(',').next().unwrap_or_default().trim().to_owned(),
        _ => request.remote_ip.clone(),
    }
}

fn user_agent(request: &ApiRequest) -> String {
    request.header("user-agent").unwrap_or_default().to_owned()
}

fn challenge_key(token: &str) -> String {
    format!("{}:mfa-challenge:{token}", crate::kv::TEMP_INTERNAL)
}

/// The key the tries at the codes of a challenge are counted under. The count of the tries is not removed with its challenge : it ends by itself when the challenge
/// would have, so nothing which is written late gives a challenge its tries again.
fn tries_key(token: &str) -> String {
    format!("{}:mfa-challenge-tries:{token}", crate::kv::TEMP_INTERNAL)
}

/// The seconds a challenge still has.
fn seconds_left(state: &State) -> i64 {
    ((state_number(state, "expiresAt") - now_millis() + 999) / 1000).max(1)
}

fn random_hex(length: usize) -> String {
    let mut bytes = vec![0_u8; length];
    if getrandom::fill(&mut bytes).is_err() {
        for chunk in bytes.chunks_mut(16) {
            let random = uuid::Uuid::new_v4().into_bytes();
            chunk.copy_from_slice(&random[..chunk.len()]);
        }
    }
    hex::encode(bytes)
}

/// Random bytes, many at a time.
fn random_bytes(count: usize) -> Vec<u8> {
    let mut bytes = vec![0_u8; count];
    if getrandom::fill(&mut bytes).is_err() {
        for chunk in bytes.chunks_mut(16) {
            let random = uuid::Uuid::new_v4().into_bytes();
            chunk.copy_from_slice(&random[..chunk.len()]);
        }
    }
    bytes
}

fn sha512_hex(text: &str) -> String {
    hex::encode(sha2::Sha512::digest(text.as_bytes()))
}

fn hash_recovery_code(app: &App, code: &str) -> String {
    sha512_hex(&format!("{code}:{}", app.settings.am.pass_db_encrypt_decrypt))
}

/// A recovery code : `xxxx-xxxx-xxxx` of characters people do not misread.
fn recovery_code() -> String {
    const ALPHABET: &[u8] = b"23456789ABCDEFGHJKMNPQRSTVWXYZ";
    let mut groups = Vec::with_capacity(3);
    for _ in 0..3 {
        let mut chunk = String::with_capacity(4);
        while chunk.len() < 4 {
            for byte in random_bytes(8) {
                if byte >= 240 {
                    continue;
                }
                chunk.push(char::from(ALPHABET[usize::from(byte) % ALPHABET.len()]));
                if chunk.len() == 4 {
                    break;
                }
            }
        }
        groups.push(chunk);
    }
    groups.join("-")
}

/// A recovery code as people paste it : any case, spaces, without its dashes.
fn normalised_recovery_code(code: &str) -> String {
    let cleaned: Vec<char> = code.to_uppercase().chars().filter(char::is_ascii_alphanumeric).collect();
    cleaned.chunks(4).map(|group| group.iter().collect::<String>()).collect::<Vec<_>>().join("-")
}

/// The state of a challenge, as JSON (`IMfaChallengeState`).
type State = Map<String, Value>;

fn state_text(state: &State, key: &str) -> String {
    state.get(key).and_then(Value::as_str).unwrap_or_default().to_owned()
}

fn state_number(state: &State, key: &str) -> i64 {
    state.get(key).and_then(Value::as_f64).map_or(0, |number| {
        #[expect(clippy::cast_possible_truncation, reason = "milliseconds and counts")]
        let whole = number as i64;
        whole
    })
}

fn state_methods(state: &State) -> Vec<String> {
    match state.get("methods") {
        Some(Value::Array(methods)) => methods.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        _ => Vec::new(),
    }
}

async fn save_challenge(app: &App, token: &str, state: &State, ttl_seconds: i64) {
    let ttl = u64::try_from(ttl_seconds.max(1)).unwrap_or(1);
    crate::kv::set(app, &challenge_key(token), &Value::Object(state.clone()).to_string(), ttl).await;
}

/// Writes what changed of a challenge which is still open ([`crate::kv::replace`]) : one which ended meanwhile (it
/// signed its person in, or had its last try) is not opened again by a request which read it before.
async fn keep_challenge(app: &App, token: &str, state: &State, ttl_seconds: i64) {
    let ttl = u64::try_from(ttl_seconds.max(1)).unwrap_or(1);
    crate::kv::replace(app, &challenge_key(token), &Value::Object(state.clone()).to_string(), ttl).await;
}

/// Whether a text can be the token of a challenge : what this backend and the Node.js backend make, and nothing
/// long. What a caller names goes into a key of Redis.
fn is_token(token: &str) -> bool {
    (1..=128).contains(&token.len())
        && token.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

async fn read_challenge(app: &App, token: &str) -> Option<State> {
    if !is_token(token) {
        return None;
    }
    let raw = crate::kv::get(app, &challenge_key(token)).await?;
    match serde_json::from_str::<Value>(&raw) {
        Ok(Value::Object(state)) => Some(state),
        _ => None,
    }
}

/// Called by the sign in once the password is right. `None` when no second factor is owed : the tokens are
/// given at once, without a read more.
pub(crate) async fn begin_challenge(
    app: &App,
    cached_user: &Document,
    request: &ApiRequest,
) -> Result<Option<Document>, Thrown> {
    let settings = root_settings(app).await?;
    let policy = policy(settings.as_deref());
    if !policy.totp_enabled {
        return Ok(None);
    }
    let id = cached_user.get("_id").cloned().unwrap_or(Bson::Null);
    // The cached person can be older than its second factors : what is offered is read from the database.
    let fresh = user_by_id_from_database(app, &id, true).await?;
    let user = fresh.as_ref().unwrap_or(cached_user);
    let mfa = mfa_of(user);
    let needs_enrolment = policy.totp_enabled && !mfa.get("totpEnabled").is_some_and(is_truthy);
    let mut methods: Vec<&str> = Vec::new();
    if policy.totp_enabled && mfa.get("totpEnabled").is_some_and(is_truthy) {
        methods.push(TOTP);
    }
    let remaining = unused_recovery_codes(&mfa);
    if policy.recovery_codes_enabled && remaining > 0 {
        methods.push(RECOVERY_CODE);
    }
    let now = now_millis();
    let stage = if needs_enrolment { ENROLL_TOTP } else { VERIFY };
    let email = user.get_str("email").unwrap_or_default().to_owned();
    let mut state: State = Map::new();
    state.insert("userId".to_owned(), json!(user.get("_id").map(to_text).unwrap_or_default()));
    state.insert("email".to_owned(), json!(email));
    state.insert("userName".to_owned(), json!(user.get_str("name").unwrap_or_default()));
    state.insert("stage".to_owned(), json!(stage));
    state.insert("methods".to_owned(), json!(methods));
    state.insert("createdAt".to_owned(), json!(now));
    state.insert("expiresAt".to_owned(), json!(now + policy.challenge_expires_seconds * 1000));
    state.insert("attempts".to_owned(), json!(0));
    state.insert("maxAttempts".to_owned(), json!(policy.max_attempts));
    state.insert("pendingTotpSecret".to_owned(), json!(""));
    state.insert("ipAddress".to_owned(), json!(ip_address(request)));
    state.insert("userAgent".to_owned(), json!(user_agent(request)));

    let token = random_hex(32);
    let mut response = doc! {
        "mfaRequired": true,
        "stage": stage,
        "mfaToken": &token,
        "expiresInSeconds": policy.challenge_expires_seconds,
        "availableMethods": methods.clone(),
        "recoveryCodesRemaining": i64::try_from(remaining).unwrap_or(0),
    };
    if stage == ENROLL_TOTP {
        // The secret stays in the challenge until a code of it is proven : an enrolment which is given up leaves
        // nothing behind.
        let secret = totp::new_secret();
        let uri = totp::otp_auth_uri(&policy.issuer, &email, &secret);
        response.insert("totpSecret", totp::for_display(&secret));
        response.insert("totpUri", &uri);
        response.insert("totpQrSvg", super::qr::to_svg(&uri, 5, 3).unwrap_or_default());
        response.insert("availableMethods", vec![TOTP]);
        state.insert("pendingTotpSecret".to_owned(), json!(secret));
        state.insert("methods".to_owned(), json!([TOTP]));
    }
    save_challenge(app, &token, &state, policy.challenge_expires_seconds).await;
    Ok(Some(response))
}

/// The second step : a token and one proof. Gives the person, and recovery codes when a first set was just made.
pub(crate) async fn verify_challenge(
    app: &App,
    token: &str,
    method: &str,
    code: &str,
) -> Result<(Document, Option<Vec<String>>), Thrown> {
    let key = challenge_key(token);
    let Some(mut state) = read_challenge(app, token).await else { return Err(error(EXPIRED, status::UNAUTHORIZED)) };
    if now_millis() > state_number(&state, "expiresAt") {
        crate::kv::remove(app, &[&key]).await;
        return Err(error(EXPIRED, status::UNAUTHORIZED));
    }
    let user_id = state_text(&state, "userId");
    if CODES_OF_PERSON.is_full(app, &user_id).await {
        return Err(error(TOO_MANY_CODES, status::UNAUTHORIZED));
    }
    let settings = root_settings(app).await?;
    let policy = policy(settings.as_deref());
    let Some(user) = user_by_id_from_database(app, &Bson::String(user_id.clone()), true).await? else {
        crate::kv::remove(app, &[&key]).await;
        return Err(error("This account is no longer available.", status::UNAUTHORIZED));
    };
    if !state_methods(&state).iter().any(|offered| offered == method) {
        return Err(error("That verification method is not available for this sign in.", status::BAD_REQUEST));
    }
    let cleaned = code.trim();
    if cleaned.is_empty() {
        return Err(error("Please enter your verification code.", status::BAD_REQUEST));
    }
    // The try is counted before its code is looked at, by Redis : of the tries which come at the same moment each
    // has a number of its own. A count which was read, then written one higher, gave them all the same number, and
    // as many tries as were sent together for the price of one.
    let attempts = count_try(app, token, &state).await;
    if attempts > state_number(&state, "maxAttempts") {
        crate::kv::remove(app, &[&key]).await;
        return Err(error("Too many incorrect codes. Please sign in again.", status::UNAUTHORIZED));
    }
    if CODES_OF_PERSON.is_over_with(app, &user_id).await {
        return Err(error(TOO_MANY_CODES, status::UNAUTHORIZED));
    }
    let mfa = mfa_of(&user);
    let verified = match method {
        TOTP => {
            let enrolling = state_text(&state, "stage") == ENROLL_TOTP;
            let secret =
                if enrolling { state_text(&state, "pendingTotpSecret") } else { decrypted_totp_secret(app, &mfa) };
            let verified = totp::verify(&secret, cleaned, now_millis());
            if verified && enrolling {
                persist_totp_secret(app, &user, &secret).await?;
            }
            verified
        }
        RECOVERY_CODE => consume_recovery_code(app, &user, cleaned).await?,
        _ => false,
    };
    if !verified {
        state.insert("attempts".to_owned(), json!(attempts));
        let left = state_number(&state, "maxAttempts") - attempts;
        if left <= 0 {
            crate::kv::remove(app, &[&key]).await;
            return Err(error("Too many incorrect codes. Please sign in again.", status::UNAUTHORIZED));
        }
        keep_challenge(app, token, &state, seconds_left(&state)).await;
        let plural = if left == 1 { "" } else { "s" };
        return Err(error(
            &format!("That code is not correct. {left} attempt{plural} remaining."),
            status::UNAUTHORIZED,
        ));
    }
    // Spent at once : the same token can not give a second session. The challenge is taken out of what is kept
    // by the one request which signs in with it : a right code sent twice at the same moment signs in once.
    if crate::kv::take(app, &key).await.is_none() {
        return Err(error(EXPIRED, status::UNAUTHORIZED));
    }
    CODES_OF_PERSON.forget(app, &user_id).await;
    let fresh = user_by_id_from_database(app, &Bson::String(user_id.clone()), true).await?.unwrap_or(user);
    write_user(app, &fresh, doc! { "mfa.lastVerifiedAt": bson::DateTime::now(), "mfa.lastVerifiedMethod": method })
        .await?;
    // The first time through, a set of recovery codes, so nobody depends on one factor alone.
    let mut recovery_codes = None;
    if policy.recovery_codes_enabled && method != RECOVERY_CODE && unused_recovery_codes(&mfa_of(&fresh)) == 0 {
        recovery_codes = Some(generate_recovery_codes(app, &fresh, policy.recovery_codes_count).await?);
    }
    Ok((fresh, recovery_codes))
}

/// A secret and its QR code for a person who is signed in and links an app : nothing is kept until a code of it
/// is proven (`confirm-totp`).
pub(crate) async fn totp_setup(app: &App, user: &Document) -> Result<Document, Thrown> {
    let settings = root_settings(app).await?;
    let policy = policy(settings.as_deref());
    let secret = totp::new_secret();
    let uri = totp::otp_auth_uri(&policy.issuer, user.get_str("email").unwrap_or_default(), &secret);
    let qr = super::qr::to_svg(&uri, 5, 3).unwrap_or_default();
    Ok(doc! { "secret": secret, "uri": uri, "qrSvg": qr })
}

/// Links an app once a code of its secret is proven. Gives a first set of recovery codes when there are none.
pub(crate) async fn confirm_totp(
    app: &App,
    user: &Document,
    secret: &str,
    code: &str,
) -> Result<Option<Vec<String>>, Thrown> {
    if secret.is_empty() {
        return Err(error("The authenticator setup has expired. Please start again.", status::BAD_REQUEST));
    }
    if !totp::verify(secret, code, now_millis()) {
        return Err(error(
            "That code is not correct. Check your authenticator app and try again.",
            status::BAD_REQUEST,
        ));
    }
    persist_totp_secret(app, user, secret).await?;
    let settings = root_settings(app).await?;
    let policy = policy(settings.as_deref());
    let id = user.get("_id").cloned().unwrap_or(Bson::Null);
    let fresh = user_by_id_from_database(app, &id, false).await?.unwrap_or_else(|| user.clone());
    if policy.recovery_codes_enabled && unused_recovery_codes(&mfa_of(&fresh)) == 0 {
        return Ok(Some(generate_recovery_codes(app, &fresh, policy.recovery_codes_count).await?));
    }
    Ok(None)
}

/// Unlinks the app : only while the root user does not require one, and with a code of it.
pub(crate) async fn disable_totp(app: &App, user: &Document, code: &str) -> Result<(), Thrown> {
    let settings = root_settings(app).await?;
    if policy(settings.as_deref()).totp_enabled {
        return Err(error(
            "Your administrator requires an authenticator app, so it cannot be removed.",
            status::FORBIDDEN,
        ));
    }
    let mfa = mfa_of(user);
    if !mfa.get("totpEnabled").is_some_and(is_truthy) {
        return Err(error("No authenticator app is linked to this account.", status::BAD_REQUEST));
    }
    // The codes tried here count with the ones of the sign in : who holds the token of a person does not get to
    // try every code there is to take its second factor away.
    let user_id = user.get("_id").map(to_text).unwrap_or_default();
    if CODES_OF_PERSON.is_over_with(app, &user_id).await {
        return Err(error(TOO_MANY_CODES, status::UNAUTHORIZED));
    }
    if !totp::verify(&decrypted_totp_secret(app, &mfa), code, now_millis()) {
        return Err(error("That code is not correct. Enter a current code to confirm.", status::BAD_REQUEST));
    }
    CODES_OF_PERSON.forget(app, &user_id).await;
    write_user(app, user, doc! { "mfa.totpEnabled": false, "mfa.totpSecret": "", "mfa.totpConfirmedAt": Bson::Null })
        .await
}

async fn persist_totp_secret(app: &App, user: &Document, secret: &str) -> Result<(), Thrown> {
    let encrypted = app.encrypt_for_database(secret).map_err(|error| Thrown::exception(error.to_string()))?;
    write_user(
        app,
        user,
        doc! { "mfa.totpEnabled": true, "mfa.totpSecret": encrypted, "mfa.totpConfirmedAt": bson::DateTime::now() },
    )
    .await
}

fn decrypted_totp_secret(app: &App, mfa: &Document) -> String {
    let stored = mfa.get_str("totpSecret").unwrap_or_default();
    if stored.is_empty() {
        return String::new();
    }
    am_crypto::fixed_iv::decrypt(stored, &app.settings.am.pass_db_encrypt_decrypt).unwrap_or_default()
}

/// Makes a new set of recovery codes in place of the old one. Only their hashes are kept : the codes are given
/// this once.
pub(crate) async fn generate_recovery_codes(app: &App, user: &Document, count: usize) -> Result<Vec<String>, Thrown> {
    let mut plain = Vec::with_capacity(count);
    let mut stored = Vec::with_capacity(count);
    for _ in 0..count {
        let code = recovery_code();
        stored.push(Bson::Document(
            doc! { "codeHash": hash_recovery_code(app, &code), "used": false, "usedAt": Bson::Null },
        ));
        plain.push(code);
    }
    let generated_at = bson::DateTime::now();
    write_user(app, user, doc! { "mfa.recoveryCodes": stored, "mfa.recoveryCodesGeneratedAt": generated_at }).await?;
    Ok(plain)
}

/// Marks a recovery code as spent. Every stored hash is compared, whichever matches.
///
/// The database marks the code, and only one which is not spent yet (`$elemMatch` on its hash and `used`) : of two
/// sign ins which bring the same code at the same moment, one spends it and the other finds it spent. Read, then
/// written back as a whole list, the code was good for both.
async fn consume_recovery_code(app: &App, user: &Document, code: &str) -> Result<bool, Thrown> {
    let mfa = mfa_of(user);
    let codes: Vec<Bson> = mfa.get_array("recoveryCodes").cloned().unwrap_or_default();
    let candidate = hash_recovery_code(app, &normalised_recovery_code(code));
    let mut matched = None;
    for entry in &codes {
        let entry = entry.as_document();
        let hash = entry.and_then(|entry| entry.get_str("codeHash").ok()).unwrap_or_default();
        let equal = totp::constant_time_equals(hash, &candidate);
        let used = entry.and_then(|entry| entry.get("used")).is_some_and(is_truthy);
        if equal && !used && matched.is_none() {
            matched = Some(hash.to_owned());
        }
    }
    let (Some(hash), Some(id)) = (matched, user.get("_id").cloned()) else { return Ok(false) };
    let now = bson::DateTime::now();
    let users = app.meta.database().collection::<Document>(collection::USERS);
    let spent = users
        .update_one(
            doc! { "_id": id, "mfa.recoveryCodes": { "$elemMatch": { "codeHash": hash, "used": { "$ne": true } } } },
            doc! { "$set": { "mfa.recoveryCodes.$.used": true, "mfa.recoveryCodes.$.usedAt": now, "updatedAt": now } },
        )
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    if spent.modified_count == 0 {
        return Ok(false);
    }
    crate::sites::written(app, collection::USERS).await;
    Ok(true)
}

/// What a signed in person sees of its second factors : counts and dates, never secrets.
pub(crate) async fn status_of(app: &App, user: &Document) -> Result<Document, Thrown> {
    let settings = root_settings(app).await?;
    let policy = policy(settings.as_deref());
    let mfa = mfa_of(user);
    let or_null = |key: &str| mfa.get(key).filter(|value| is_truthy(value)).cloned().unwrap_or(Bson::Null);
    Ok(doc! {
        "totpEnforced": policy.totp_enabled,
        "recoveryCodesEnabled": policy.recovery_codes_enabled,
        "totpEnabled": mfa.get("totpEnabled").is_some_and(is_truthy),
        "totpConfirmedAt": or_null("totpConfirmedAt"),
        "recoveryCodesRemaining": i64::try_from(unused_recovery_codes(&mfa)).unwrap_or(0),
        "recoveryCodesGeneratedAt": or_null("recoveryCodesGeneratedAt"),
        "email": user.get("email").cloned().unwrap_or(Bson::Null),
    })
}

/// Counts a try at the codes of a challenge, and gives how many it had with this one. Redis counts them, for the
/// time the challenge still has; what the challenge itself says (`attempts`, which the Node.js backend counts in)
/// is where the count begins.
async fn count_try(app: &App, token: &str, state: &State) -> i64 {
    let written = state_number(state, "attempts") + 1;
    let left = u64::try_from(seconds_left(state)).unwrap_or(1);
    crate::kv::incr(app, &tries_key(token), left).await.map_or(written, |counted| counted.max(written))
}

/// The second factors as the generic routes may show them : no secret, no hash (`stripMfaSecrets`).
pub(crate) fn strip_secrets(user: &mut Document) {
    let Ok(mfa) = user.get_document("mfa") else { return };
    let mut kept = doc! { "totpEnabled": mfa.get("totpEnabled").is_some_and(is_truthy) };
    for key in ["totpConfirmedAt", "recoveryCodesGeneratedAt", "lastVerifiedAt", "lastVerifiedMethod"] {
        if let Some(value) = mfa.get(key).filter(|value| !matches!(value, Bson::Undefined)) {
            kept.insert(key, value.clone());
        }
    }
    user.insert("mfa", kept);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_policy_follows_the_settings_of_the_root_user() {
        let settings = doc! { "totpLoginEnabled": true, "mfaMaxAttempts": "3", "mfaChallengeExpiresInSeconds": 1 };
        let policy = policy(Some(&settings));
        assert!(policy.totp_enabled);
        assert!(policy.recovery_codes_enabled);
        assert_eq!((policy.challenge_expires_seconds, policy.max_attempts, policy.recovery_codes_count), (120, 3, 10));
        assert_eq!(policy.issuer, "Admin Panel");
        assert_eq!(clamp(Some(&Bson::Double(-1.0)), 1.0, 5.0, 4.0), 4.0);
        assert_eq!(clamp(Some(&Bson::Double(2.7)), 1.0, 5.0, 4.0), 2.0);
    }

    #[test]
    fn recovery_codes_are_three_groups_and_are_read_as_people_paste_them() {
        let code = recovery_code();
        assert_eq!(code.len(), 14);
        assert_eq!(code.matches('-').count(), 2);
        assert_eq!(normalised_recovery_code(" abcd efgh-ijkl "), "ABCD-EFGH-IJKL");
    }

    #[test]
    fn secrets_are_never_shown() {
        let mut user = doc! { "mfa": { "totpEnabled": true, "totpSecret": "x", "recoveryCodes": [{ "codeHash": "h" }], "lastVerifiedMethod": "TOTP" } };
        strip_secrets(&mut user);
        assert_eq!(user, doc! { "mfa": { "totpEnabled": true, "lastVerifiedMethod": "TOTP" } });
    }
}
