//! The users of Auth : GoTrue's JSON of a user, sign-up (email, phone, anonymous), `/user`, `/otp`, `/recover`,
//! `/resend`, `/reauthenticate`.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde_json::{Map, Value, json};
use sha2::Digest as _;

use super::audit::{self, Actor, Entry};
use super::mail::{self, Kind as MailKind, Letter};
use super::{AuthError, Result, Settings, hooks, ok, params, passwords, redirect_of, sms};
use crate::supabase::keys::Caller;
use crate::supabase::{Asked, Context, Reply};

/// The id of the one instance GoTrue writes in every row.
pub const INSTANCE: &str = "00000000-0000-0000-0000-000000000000";

/// A time of the database as GoTrue writes it : UTC, its fraction without trailing zeros.
pub(super) fn ts(column: &str) -> String {
    format!("to_char(({column}) AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"')")
}

/// The JSON of the user of the row `u` (with its identities and factors), and what GoTrue keeps to itself under keys
/// which start with `_`.
#[must_use]
pub fn user_json_sql() -> String {
    format!(
        "json_build_object(\
         'id', u.id, 'aud', coalesce(u.aud, ''), 'role', coalesce(u.role, ''), 'email', coalesce(u.email, ''), \
         'email_confirmed_at', {email_confirmed_at}, 'invited_at', {invited_at}, 'phone', coalesce(u.phone, ''), \
         'phone_confirmed_at', {phone_confirmed_at}, 'confirmation_sent_at', {confirmation_sent_at}, \
         'confirmed_at', {confirmed_at}, 'recovery_sent_at', {recovery_sent_at}, 'new_email', nullif(u.email_change, ''), \
         'email_change_sent_at', {email_change_sent_at}, 'new_phone', nullif(u.phone_change, ''), \
         'phone_change_sent_at', {phone_change_sent_at}, 'reauthentication_sent_at', {reauthentication_sent_at}, \
         'last_sign_in_at', {last_sign_in_at}, \
         'app_metadata', coalesce(u.raw_app_meta_data, '{{}}'::jsonb), 'user_metadata', coalesce(u.raw_user_meta_data, '{{}}'::jsonb), \
         'factors', (SELECT json_agg(json_build_object('id', f.id, 'created_at', {f_created}, 'updated_at', {f_updated}, \
             'status', f.status, 'factor_type', f.factor_type, \
             'phone', coalesce(f.phone, ''), 'last_challenged_at', {f_challenged})::jsonb \
             || CASE WHEN coalesce(f.friendly_name, '') <> '' THEN jsonb_build_object('friendly_name', f.friendly_name) \
                ELSE '{{}}'::jsonb END \
             || CASE WHEN f.factor_type = 'webauthn' THEN (SELECT coalesce(jsonb_object_agg(more.key, more.value), '{{}}'::jsonb) \
                FROM jsonb_each(to_jsonb(f)) more WHERE more.key IN ('web_authn_aaguid', 'last_webauthn_challenge_data') \
                AND more.value <> 'null'::jsonb) ELSE '{{}}'::jsonb END ORDER BY f.created_at) \
             FROM auth.mfa_factors f WHERE f.user_id = u.id), \
         'identities', (SELECT coalesce(json_agg(json_build_object('identity_id', i.id, 'id', i.provider_id, \
             'user_id', i.user_id, 'identity_data', i.identity_data, 'provider', i.provider, \
             'last_sign_in_at', {i_signed}, 'created_at', {i_created}, 'updated_at', {i_updated}, 'email', i.email) \
             ORDER BY i.created_at), '[]') FROM auth.identities i WHERE i.user_id = u.id), \
         'created_at', {created_at}, 'updated_at', {updated_at}, 'banned_until', {banned_until}, \
         'deleted_at', {deleted_at}, 'is_anonymous', u.is_anonymous, \
         '_password', u.encrypted_password, '_confirmation_token', u.confirmation_token, \
         '_recovery_token', u.recovery_token, '_email_change_token_new', u.email_change_token_new, \
         '_email_change_token_current', u.email_change_token_current, '_phone_change_token', u.phone_change_token, \
         '_reauthentication_token', u.reauthentication_token, '_email_change_confirm_status', u.email_change_confirm_status, \
         '_confirmation_sent_at_epoch', extract(epoch from u.confirmation_sent_at), \
         '_recovery_sent_at_epoch', extract(epoch from u.recovery_sent_at), \
         '_reauthentication_sent_at_epoch', extract(epoch from u.reauthentication_sent_at), \
         '_phone_change_sent_at_epoch', extract(epoch from u.phone_change_sent_at), \
         '_email_change_sent_at_epoch', extract(epoch from u.email_change_sent_at), \
         '_sso', coalesce(u.is_sso_user, false), '_banned', coalesce(u.banned_until > now(), false))",
        email_confirmed_at = ts("u.email_confirmed_at"),
        invited_at = ts("u.invited_at"),
        phone_confirmed_at = ts("u.phone_confirmed_at"),
        confirmation_sent_at = ts("u.confirmation_sent_at"),
        confirmed_at = ts("u.confirmed_at"),
        recovery_sent_at = ts("u.recovery_sent_at"),
        email_change_sent_at = ts("u.email_change_sent_at"),
        phone_change_sent_at = ts("u.phone_change_sent_at"),
        reauthentication_sent_at = ts("u.reauthentication_sent_at"),
        last_sign_in_at = ts("u.last_sign_in_at"),
        f_created = ts("f.created_at"),
        f_updated = ts("f.updated_at"),
        f_challenged = ts("f.last_challenged_at"),
        i_signed = ts("i.last_sign_in_at"),
        i_created = ts("i.created_at"),
        i_updated = ts("i.updated_at"),
        created_at = ts("u.created_at"),
        updated_at = ts("u.updated_at"),
        banned_until = ts("u.banned_until"),
        deleted_at = ts("u.deleted_at"),
    )
}

/// [`user_json_sql`] of the user of a condition (`u` : the row of `auth.users`), as a statement which gives one text.
fn user_where(condition: &str) -> String {
    format!("SELECT {}::text FROM auth.users u WHERE {condition}", user_json_sql())
}

static USER_OF_ID: LazyLock<String> = LazyLock::new(|| user_where("u.id = $1::uuid"));
static USER_OF_EMAIL: LazyLock<String> = LazyLock::new(|| {
    user_where("lower(u.email) = lower($1::text) AND u.is_sso_user = false ORDER BY u.created_at LIMIT 1")
});
static USER_OF_PHONE: LazyLock<String> =
    LazyLock::new(|| user_where("u.phone = $1::text ORDER BY u.created_at LIMIT 1"));
static USER_OF_PHONE_CHANGE: LazyLock<String> =
    LazyLock::new(|| user_where("u.phone_change = $1::text ORDER BY u.phone_change_sent_at DESC LIMIT 1"));

/// The user of a token (`$1`) and what its session (`$2`) is for, in one statement : an app which renders on its server asks it
/// before each page, and before each one it fetches ahead.
static SIGNED_IN: LazyLock<String> = LazyLock::new(|| {
    format!(
        "SELECT {}::text, (SELECT json_build_array(held.client, held.scopes, held.aal, held.factor, held.made)::text \
           FROM {NO_PROGRAM}, LATERAL (SELECT oauth_client_id::text AS client, scopes::text AS scopes, s.aal::text AS aal, \
           s.factor_id::text AS factor, extract(epoch from s.created_at) AS made FROM auth.sessions s \
           WHERE s.id = $2::uuid AND s.user_id = u.id) AS held) \
         FROM auth.users u WHERE u.id = $1::uuid",
        user_json_sql()
    )
});

/// The keys of a user GoTrue leaves out when they have no value.
const OMITTED_EMPTY: [&str; 15] = [
    "email_confirmed_at",
    "invited_at",
    "phone_confirmed_at",
    "confirmation_sent_at",
    "confirmed_at",
    "recovery_sent_at",
    "new_email",
    "email_change_sent_at",
    "new_phone",
    "phone_change_sent_at",
    "reauthentication_sent_at",
    "last_sign_in_at",
    "factors",
    "banned_until",
    "deleted_at",
];

/// A time as Go writes it : `2026-12-14T12:57:41.2272Z`, `2026-12-14T12:57:41Z`.
fn go_time(text: &str) -> String {
    let Some(stem) = text.strip_suffix('Z') else { return text.to_owned() };
    match stem.split_once('.') {
        Some((whole, fraction)) => {
            let fraction = fraction.trim_end_matches('0');
            if fraction.is_empty() { format!("{whole}Z") } else { format!("{whole}.{fraction}Z") }
        }
        None => text.to_owned(),
    }
}

/// Every time of a value written as Go writes it.
pub(super) fn go_times(value: &mut Value) {
    match value {
        Value::String(text) => {
            let bytes = text.as_bytes();
            if text.len() == 27 && bytes.get(10) == Some(&b'T') && text.ends_with('Z') {
                *text = go_time(text);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(go_times),
        Value::Object(map) => {
            for (key, inner) in map.iter_mut() {
                // What the people wrote is theirs : only the times of GoTrue are written again.
                if key != "user_metadata" && key != "app_metadata" && key != "identity_data" {
                    go_times(inner);
                }
            }
        }
        _ => {}
    }
}

/// The fields of an object in the order of these names (those of GoTrue's own fields) ; any other one stays behind them.
pub(super) fn in_order(value: &mut Value, names: &[&str]) {
    let Some(map) = value.as_object_mut() else { return };
    let mut ordered = Map::with_capacity(map.len());
    for name in names {
        ordered.extend(map.shift_remove_entry(*name));
    }
    ordered.append(map);
    *map = ordered;
}

/// The fields of a factor, as GoTrue has them.
const FACTOR: [&str; 10] = [
    "id",
    "created_at",
    "updated_at",
    "status",
    "friendly_name",
    "factor_type",
    "phone",
    "last_challenged_at",
    "web_authn_aaguid",
    "last_webauthn_challenge_data",
];

/// A factor in GoTrue's order, and what it keeps of the last challenge of a key.
fn factor_in_order(factor: &mut Value) {
    in_order(factor, &FACTOR);
    let Some(last) = factor.get_mut("last_webauthn_challenge_data") else { return };
    in_order(last, &["challenge", "type", "credential_response"]);
    let Some(challenge) = last.get_mut("challenge") else { return };
    in_order(challenge, &["challenge_id", "factor_id", "created_at", "verified_at", "ip_address"]);
    let Some(session) = challenge.get_mut("web_authn_session_data") else { return };
    in_order(
        session,
        &[
            "challenge",
            "rpId",
            "user_id",
            "allowed_credentials",
            "expires",
            "userVerification",
            "extensions",
            "credParams",
        ],
    );
    let parameters = session.get_mut("credParams").and_then(Value::as_array_mut);
    parameters.into_iter().flatten().for_each(|parameter| in_order(parameter, &["type", "alg"]));
}

/// A user as GoTrue answers it, from what [`user_json_sql`] read. `fresh` : the user was just made (GoTrue answers the
/// row it wrote, which has no `confirmed_at`, a column the database makes).
#[must_use]
pub fn present(raw: &Value, fresh: bool) -> Value {
    let mut user = raw.clone();
    if let Value::Object(map) = &mut user {
        map.retain(|key, value| !key.starts_with('_') && !(OMITTED_EMPTY.contains(&key.as_str()) && value.is_null()));
        if fresh {
            map.shift_remove("confirmed_at");
        }
        // (Maps of Go : their names come in order, at every depth. The rest is in the order of GoTrue's own fields.)
        for name in ["app_metadata", "user_metadata"] {
            map.get_mut(name).into_iter().for_each(Value::sort_all_objects);
        }
        if let Some(Value::Array(factors)) = map.get_mut("factors") {
            factors.iter_mut().for_each(factor_in_order);
        }
        if let Some(Value::Array(identities)) = map.get_mut("identities") {
            for identity in identities.iter_mut() {
                identity.get_mut("identity_data").into_iter().for_each(Value::sort_all_objects);
                if let Value::Object(identity) = identity {
                    identity.retain(|key, value| match key.as_str() {
                        "email" | "last_sign_in_at" => !value.is_null(),
                        "identity_data" => value.as_object().is_none_or(|data| !data.is_empty()),
                        _ => true,
                    });
                }
            }
        }
    }
    go_times(&mut user);
    user
}

/// A user who was just changed, as GoTrue answers them : the row it wrote. `confirmed_at`, a column the database makes, is
/// what it was before.
#[must_use]
pub fn present_changed(raw: &Value, before: &Value) -> Value {
    let Some(confirmed) = field(before, "confirmed_at") else { return present(raw, true) };
    let mut user = raw.clone();
    user["confirmed_at"] = json!(confirmed);
    present(&user, false)
}

/// The user of an id, with what GoTrue keeps to itself (keys `_…`).
///
/// # Errors
///
/// When the database does not answer.
pub async fn raw_user(context: &Context, id: &str) -> Result<Option<Value>> {
    if uuid::Uuid::parse_str(id).is_err() {
        return Ok(None);
    }
    found(context, &USER_OF_ID, id).await
}

/// The user a statement finds by its one value.
async fn found(context: &Context, sql: &str, value: &str) -> Result<Option<Value>> {
    context
        .read_json(sql, &[Some(value.to_owned())])
        .await
        .map_err(|error| AuthError::database("Database error finding user", &error))
}

/// The user of an email (in small letters), not one of single sign-on.
///
/// # Errors
///
/// When the database does not answer.
pub async fn raw_user_by_email(context: &Context, email: &str) -> Result<Option<Value>> {
    found(context, &USER_OF_EMAIL, email).await
}

/// The user of a phone number (digits only).
///
/// # Errors
///
/// When the database does not answer.
pub async fn raw_user_by_phone(context: &Context, phone: &str) -> Result<Option<Value>> {
    found(context, &USER_OF_PHONE, phone).await
}

/// A field of a raw user.
#[must_use]
pub fn field<'a>(user: &'a Value, name: &str) -> Option<&'a str> {
    user.get(name).and_then(Value::as_str).filter(|value| !value.is_empty())
}

/// An email written as GoTrue keeps it : in small letters. `None` when it is none, as `checkmail.ValidateFormat` says it
/// (the rule of `<input type="email">` : `a@b` is one, letters outside ASCII and spaces are not).
#[must_use]
pub fn email_of(text: &str) -> Option<String> {
    let (local, domain) = text.split_once('@')?;
    let label = |label: &str| {
        let ends = |byte: Option<&u8>| byte.is_some_and(u8::is_ascii_alphanumeric);
        let bytes = label.as_bytes();
        bytes.len() <= 63
            && ends(bytes.first())
            && ends(bytes.last())
            && bytes.iter().all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
    };
    let named = !local.is_empty()
        && local.bytes().all(|byte| byte.is_ascii_alphanumeric() || b".!#$%&'*+/=?^_`{|}~-".contains(&byte));
    (named && domain.split('.').all(label)).then(|| text.to_lowercase())
}

/// An email somebody gave.
///
/// # Errors
///
/// In GoTrue's words, when there is none, or it is none.
pub(super) fn valid_email(text: &str) -> Result<String> {
    match text.len() {
        0 => Err(AuthError::validation("An email address is required")),
        1..=255 => {
            email_of(text).ok_or_else(|| AuthError::validation("Unable to validate email address: invalid format"))
        }
        _ => Err(AuthError::validation("An email address is too long")),
    }
}

/// A phone number somebody gave.
///
/// # Errors
///
/// When it is none.
pub(super) fn valid_phone(text: &str) -> Result<String> {
    phone_of(text).ok_or_else(|| AuthError::validation("Invalid phone number format (E.164 required)"))
}

/// The user who changes to a phone number (`phone_change`).
///
/// # Errors
///
/// When the database does not answer.
pub async fn raw_user_by_phone_change(context: &Context, phone: &str) -> Result<Option<Value>> {
    found(context, &USER_OF_PHONE_CHANGE, phone).await
}

/// A phone number as GoTrue keeps it : its `+` and its spaces gone, then 2 to 15 digits which do not start with 0 (E.164).
#[must_use]
pub fn phone_of(text: &str) -> Option<String> {
    let digits = text.strip_prefix('+').unwrap_or(text).replace(' ', "");
    ((2..=15).contains(&digits.len()) && digits.bytes().all(|byte| byte.is_ascii_digit()) && !digits.starts_with('0'))
        .then_some(digits)
}

/// A code of `length` digits.
#[must_use]
pub fn code(length: usize) -> String {
    let mut bytes = vec![0_u8; length];
    let _ = getrandom::fill(&mut bytes);
    bytes.iter().map(|byte| char::from(b'0' + byte % 10)).collect()
}

/// The hash a code is kept as : `sha224(email or phone ‖ code)` in hexadecimal, as GoTrue keeps it.
#[must_use]
pub fn token_hash(of: &str, code: &str) -> String {
    hex::encode(sha2::Sha224::digest(format!("{of}{code}").as_bytes()))
}

/// Whether a password is the one of a hash ([`passwords`]).
#[must_use]
pub fn password_matches(password: &str, hashed: Option<&str>) -> bool {
    hashed.is_some_and(|hashed| passwords::matches(password, hashed))
}

/// A new password, as GoTrue's `UpdatePassword` keeps it : every code waiting for the user and the times they were
/// sent go (a new password says the old one may not be trusted), and the user's other sessions end (all of them when
/// `session` is none : a change by the admin API).
///
/// # Errors
///
/// When the hash could not be made, or the database refused it.
pub async fn set_password(context: &Context, id: &str, password: &str, session: Option<&str>) -> Result<()> {
    let hashed = passwords::hash(password)?;
    let sql = "WITH done AS (UPDATE auth.users SET encrypted_password = $2, confirmation_token = '', confirmation_sent_at = NULL, \
               recovery_token = '', recovery_sent_at = NULL, email_change_token_current = '', email_change_token_new = '', \
               email_change_sent_at = NULL, phone_change_token = '', phone_change_sent_at = NULL, reauthentication_token = '', \
               reauthentication_sent_at = NULL, updated_at = now() WHERE id = $1::uuid RETURNING id), \
               tokens AS (DELETE FROM auth.one_time_tokens WHERE user_id = $1::uuid RETURNING id) \
               DELETE FROM auth.sessions WHERE user_id = $1::uuid AND ($3::uuid IS NULL OR id <> $3::uuid)";
    context
        .sql(sql, &[Some(id.to_owned()), Some(hashed), session.map(str::to_owned)])
        .await
        .map(|_| ())
        .map_err(|error| AuthError::database("Error updating user", &error))
}

/// The most bytes of a password bcrypt looks at. A longer one would open the account with another end : it is refused.
const LONGEST_PASSWORD: usize = 72;

/// Checks a new password against the settings, as GoTrue's `checkPasswordStrength`.
///
/// # Errors
///
/// `validation_failed` when it is longer than bcrypt reads, `weak_password` with its reasons when it is too short or
/// lacks a kind of character.
pub fn check_password(settings: &Settings, password: &str) -> Result<()> {
    if password.len() > LONGEST_PASSWORD {
        return Err(AuthError::validation(format!("Password cannot be longer than {LONGEST_PASSWORD} characters")));
    }
    let mut messages = Vec::new();
    let mut reasons = Vec::new();
    if password.chars().count() < settings.password_length {
        reasons.push("length".to_owned());
        messages.push(format!("Password should be at least {} characters.", settings.password_length));
    }
    let sets = &settings.password_characters;
    if sets.iter().any(|set| !password.chars().any(|character| set.contains(character))) {
        reasons.push("characters".to_owned());
        messages.push(format!("Password should contain at least one character of each: {}.", sets.join(", ")));
    }
    if reasons.is_empty() {
        return Ok(());
    }
    Err(AuthError { reasons, ..AuthError::new(422, "weak_password", messages.join(" ")) })
}

/// A new user, as the flows of GoTrue make it.
#[derive(Debug, Clone, Default)]
pub struct NewUser {
    /// The email, in small letters.
    pub email: Option<String>,
    /// The phone, digits only.
    pub phone: Option<String>,
    /// The password, plain.
    pub password: Option<String>,
    /// The hash of the password, when the server gives one instead (`password_hash`).
    pub hashed: Option<String>,
    /// `raw_app_meta_data`.
    pub app_metadata: Map<String, Value>,
    /// `raw_user_meta_data`.
    pub user_metadata: Map<String, Value>,
    /// What the person gave of it (`data`), when Auth adds to it : what the hook `before_user_created` is told.
    pub given: Option<Map<String, Value>>,
    /// The provider of its identity (`email`, `phone`) ; none for an anonymous user.
    pub provider: Option<String>,
    /// `identity_data`.
    pub identity_data: Map<String, Value>,
    /// Confirmed now (email or phone, as its provider).
    pub confirmed: bool,
    /// Anonymous.
    pub anonymous: bool,
    /// The role (`authenticated`).
    pub role: String,
    /// Its id, when the caller gives one (the admin API).
    pub id: Option<String>,
    /// Banned until then (seconds from now).
    pub banned_for: Option<i64>,
    /// The id of its identity at its provider (`sub`) ; none : the user's own id (email, phone).
    pub provider_id: Option<String>,
    /// A user of an SSO provider (`is_sso_user`) : its email may be another user's.
    pub sso: bool,
}

/// Writes a new user and its identity : one statement.
///
/// # Errors
///
/// `email_exists` or `phone_exists` for one which is taken, `refused` when the database refused it.
pub async fn insert(context: &Context, user: &NewUser, refused: &str) -> Result<String> {
    let id = user.id.clone().unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let password = match &user.password {
        Some(password) => Some(passwords::hash(password)?),
        None => user.hashed.clone(),
    };
    let email_confirmed = user.confirmed && user.provider.as_deref() == Some("email");
    let phone_confirmed = user.confirmed && user.provider.as_deref() == Some("phone");
    let sql = "WITH made AS (\
        INSERT INTO auth.users (instance_id, id, aud, role, email, encrypted_password, email_confirmed_at, \
            confirmation_token, recovery_token, email_change_token_new, email_change, email_change_token_current, \
            phone, phone_confirmed_at, phone_change, phone_change_token, reauthentication_token, \
            raw_app_meta_data, raw_user_meta_data, created_at, updated_at, is_anonymous, banned_until, is_sso_user) \
        VALUES ($1::uuid, $2::uuid, 'authenticated', $3::text, $4::text, $5::text, CASE WHEN $6::boolean THEN now() END, \
            '', '', '', '', '', $7::text, CASE WHEN $8::boolean THEN now() END, '', '', '', \
            $9::jsonb, $10::jsonb, now(), now(), $11::boolean, \
            CASE WHEN $12::bigint IS NULL THEN NULL ELSE now() + make_interval(secs => $12::bigint) END, $13::boolean) \
        RETURNING id), \
      identity AS (\
        INSERT INTO auth.identities (id, provider_id, user_id, identity_data, provider, last_sign_in_at, created_at, updated_at) \
        SELECT gen_random_uuid(), coalesce($14::text, made.id::text), made.id, $15::jsonb, $16::text, now(), now(), now() FROM made WHERE $16::text IS NOT NULL \
        RETURNING id) \
      SELECT made.id::text FROM made";
    let flag = |value: bool| Some(if value { "true" } else { "false" }.to_owned());
    let values = [
        Some(INSTANCE.to_owned()),
        Some(id.clone()),
        Some(if user.role.is_empty() { "authenticated".to_owned() } else { user.role.clone() }),
        user.email.clone(),
        password,
        flag(email_confirmed),
        user.phone.clone(),
        flag(phone_confirmed),
        Some(Value::Object(user.app_metadata.clone()).to_string()),
        Some(Value::Object(user.user_metadata.clone()).to_string()),
        flag(user.anonymous),
        user.banned_for.map(|seconds| seconds.to_string()),
        flag(user.sso),
        user.provider_id.clone(),
        Some(Value::Object(user.identity_data.clone()).to_string()),
        user.provider.clone(),
    ];
    match context.sql_kept(sql, &values).await {
        Ok(_) => Ok(id),
        Err(error) => {
            // Somebody else took the address meanwhile. A trigger may raise the same code for reasons of its own.
            if error.code() == Some("23505") {
                if let Some(email) = user.email.as_deref()
                    && raw_user_by_email(context, email).await?.is_some()
                {
                    let said = "A user with this email address has already been registered";
                    return Err(AuthError::new(422, "email_exists", said));
                }
                if let Some(phone) = user.phone.as_deref()
                    && raw_user_by_phone(context, phone).await?.is_some()
                {
                    let said = "A user with this phone number has already been registered";
                    return Err(AuthError::new(422, "phone_exists", said));
                }
            }
            Err(AuthError::database(refused, &error))
        }
    }
}

/// Keeps a code of a user in `auth.one_time_tokens`, as GoTrue does beside the column of the user.
///
/// # Errors
///
/// When the database refused it.
pub async fn keep_one_time_token(
    context: &Context,
    user_id: &str,
    kind: &str,
    hash: &str,
    relates_to: &str,
) -> Result<()> {
    let sql = "INSERT INTO auth.one_time_tokens (id, user_id, token_type, token_hash, relates_to, created_at, updated_at) \
               VALUES (gen_random_uuid(), $1::uuid, $2::auth.one_time_token_type, $3::text, $4::text, now(), now()) \
               ON CONFLICT (user_id, token_type) DO UPDATE SET token_hash = EXCLUDED.token_hash, \
               relates_to = EXCLUDED.relates_to, updated_at = now()";
    context
        .sql(
            sql,
            &[Some(user_id.to_owned()), Some(kind.to_owned()), Some(hash.to_owned()), Some(relates_to.to_owned())],
        )
        .await
        .map(|_| ())
        .map_err(|error| AuthError::database("Database error saving one time token", &error))
}

/// The whole seconds until a code may be sent to a user again, when the last one is not older than the frequency the
/// settings allow (`0` : less than one). The clock of the database may be a little ahead : a code of the future was sent
/// now.
pub(super) fn too_soon(sent_epoch: Option<f64>, frequency: i64, now: f64) -> Option<i64> {
    let left = (sent_epoch? + frequency as f64 - now).min(frequency as f64);
    (left > 0.0).then(|| left.floor() as i64)
}

/// The time of a request with its fraction, of which `now` is the whole seconds : a frequency of one second is not two.
pub(super) fn exact(now: i64) -> f64 {
    (chrono::Utc::now().timestamp_micros() as f64 / 1e6).max(now as f64)
}

/// The error of a code asked for again too soon : a mail, or an SMS.
pub(super) fn rate_limited(code: &str, wait: i64) -> AuthError {
    AuthError::new(429, code, format!("For security purposes, you can only request this after {wait} seconds."))
}

/// Whether a mail may be sent to a user again ; `sent` : the key of the time the last one of its kind was sent.
fn mail_allowed(settings: &Settings, user: &Value, sent: &str, now: i64) -> Result<()> {
    match too_soon(user.get(sent).and_then(Value::as_f64), settings.email_frequency, exact(now)) {
        Some(wait) => Err(rate_limited("over_email_send_rate_limit", wait)),
        None => Ok(()),
    }
}

/// Somebody who signs up with an email or a phone (`provider`), nothing confirmed : their identity holds what they gave
/// (`data`) with the claims of the address, and their metadata the same.
#[must_use]
pub fn signing_up(provider: &str, address: &str, data: Map<String, Value>) -> NewUser {
    let id = uuid::Uuid::new_v4().to_string();
    let by_email = provider == "email";
    let mut identity_data = data.clone();
    if by_email {
        identity_data.insert("email".to_owned(), json!(address));
    }
    identity_data.insert("email_verified".to_owned(), json!(false));
    identity_data.insert("phone_verified".to_owned(), json!(false));
    identity_data.insert("sub".to_owned(), json!(id));
    let mut app_metadata = Map::new();
    app_metadata.insert("provider".to_owned(), json!(provider));
    app_metadata.insert("providers".to_owned(), json!([provider]));
    NewUser {
        id: Some(id),
        email: by_email.then(|| address.to_owned()),
        phone: (!by_email).then(|| address.to_owned()),
        app_metadata,
        user_metadata: identity_data.clone(),
        given: Some(data),
        provider: Some(provider.to_owned()),
        identity_data,
        ..NewUser::default()
    }
}

/// Makes a new user, unless the hook `before_user_created` refuses them.
///
/// # Errors
///
/// What the hook said, or the database refused.
pub async fn create(context: &Context, settings: &Settings, new: NewUser) -> Result<String> {
    let new = NewUser { id: Some(new.id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string())), ..new };
    hooks::before_user(context, settings, &new).await?;
    insert(context, &new, "Database error saving new user").await
}

/// Tells the hook `after_user_created` of a user who signed up.
pub(super) async fn created(context: &Context, settings: &Settings, id: &str) -> Result<()> {
    hooks::after_user(context, settings, id).await.map_err(|_| AuthError::unexpected("Error invoking hook"))
}

/// A user who was just made, and whose code could not be sent : they are not there, as in GoTrue's transaction. Else
/// the next try would find a user it can not change.
pub(super) async fn forget(context: &Context, id: &str) {
    if let Err(error) = context.sql("DELETE FROM auth.users WHERE id = $1::uuid", &[Some(id.to_owned())]).await {
        tracing::warn!(%error, "a user whose code could not be sent could not be taken away");
    }
}

/// `data` of a body : what the person says of themselves.
fn data_of(body: &Map<String, Value>) -> Map<String, Value> {
    body.get("data").and_then(Value::as_object).cloned().unwrap_or_default()
}

fn signup_disabled() -> AuthError {
    AuthError::new(422, "signup_disabled", "Signups not allowed for this instance")
}

/// `POST /signup` : a user with an email or a phone and a password, or an anonymous one.
pub(super) async fn signup(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    query: &BTreeMap<String, String>,
    now: i64,
) -> Result<Reply> {
    let body = params::of(asked, &params::SIGNUP)?;
    let data = data_of(&body);
    let (email, phone) = (given(&body, "email"), given(&body, "phone"));
    if email.is_none() && phone.is_none() {
        // An anonymous sign-in.
        if !settings.anonymous {
            return Err(AuthError::new(422, "anonymous_provider_disabled", "Anonymous sign-ins are disabled"));
        }
        if !settings.signup {
            return Err(signup_disabled());
        }
        let user = NewUser { user_metadata: data, anonymous: true, ..NewUser::default() };
        let id = create(context, settings, user).await?;
        created(context, settings, &id).await?;
        return super::sessions::issue(context, settings, asked, &id, "anonymous", None, now).await;
    }
    if !settings.signup {
        return Err(signup_disabled());
    }
    let password = given(&body, "password").ok_or_else(|| AuthError::validation("Signup requires a valid password"))?;
    check_password(settings, password)?;
    if email.is_some() && phone.is_some() {
        let said = "Only an email address or phone number should be provided on signup.";
        return Err(AuthError::validation(said));
    }
    if phone.is_some() {
        check_channel(settings, &body)?;
        if given(&body, "code_challenge").is_some() {
            return Err(AuthError::validation("PKCE not supported for phone signups"));
        }
    }
    let flow = EmailFlow::of(&body)?;
    match email {
        Some(email) => sign_up_by_email(context, settings, asked, (email, password), data, flow, query, now).await,
        None => {
            let phone = (phone.unwrap_or_default(), channel_of(&body));
            sign_up_by_phone(context, settings, asked, phone, password, data, now).await
        }
    }
}

/// A sign-up with an email and a password.
#[expect(clippy::too_many_arguments, reason = "the parts of a sign-up")]
async fn sign_up_by_email(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    (email, password): (&str, &str),
    data: Map<String, Value>,
    flow: Option<EmailFlow>,
    query: &BTreeMap<String, String>,
    now: i64,
) -> Result<Reply> {
    if !settings.email {
        return Err(AuthError::new(400, "email_provider_disabled", "Email signups are disabled"));
    }
    let email = valid_email(email)?;
    let redirect = redirect_of(settings, asked, query);
    let autoconfirm = !settings.email_confirmations;
    let about = || json!({ "provider": "email" });
    if let Some(existing) = raw_user_by_email(context, &email).await? {
        let actor = Actor::user(&existing);
        if field(&existing, "email_confirmed_at").is_some() {
            audit::note(context, settings, &[Entry::of(&actor, audit::REPEATED_SIGN_UP, about())]).await;
            return already_registered(settings, "email", &email, &data);
        }
        let id = field(&existing, "id").unwrap_or_default();
        // Somebody whose phone is confirmed is not signed in by an address nobody proved.
        let elsewhere = field(&existing, "phone_confirmed_at").is_some();
        if autoconfirm {
            // Nobody has to confirm : they are now. What this sign-up says of them is not kept, its password neither :
            // whoever asks may not be who made the user.
            confirm(context, id).await?;
            audit::note(context, settings, &[Entry::of(&actor, audit::SIGNED_UP, about())]).await;
            if elsewhere {
                return Ok(nobody_new("email", &email, &data));
            }
            let noted = Entry::of(&actor, audit::LOGIN, about());
            return super::sessions::issue_to_new(context, settings, asked, id, false, noted, now).await;
        }
        // Not confirmed yet : the confirmation is sent again.
        send_confirmation(context, settings, &existing, MailKind::Confirmation, &redirect, now, flow.as_ref()).await?;
        audit::note(context, settings, &[Entry::of(&actor, audit::CONFIRMATION_REQUESTED, about())]).await;
        if elsewhere {
            return Ok(nobody_new("email", &email, &data));
        }
        return Ok(ok(&present(&read_back(context, id).await?, false)));
    }
    let mut new = signing_up("email", &email, data);
    if autoconfirm {
        // GoTrue notes it in the metadata of the user alone ; their identity says it once a mail proved it.
        new.user_metadata.insert("email_verified".to_owned(), json!(true));
    }
    let new = NewUser { password: Some(password.to_owned()), confirmed: autoconfirm, ..new };
    let said = new.user_metadata.clone();
    let id = create(context, settings, new).await?;
    let actor = Actor::made(&id, &email, &said);
    if autoconfirm {
        audit::note(context, settings, &[Entry::of(&actor, audit::SIGNED_UP, about())]).await;
        created(context, settings, &id).await?;
        let noted = Entry::of(&actor, audit::LOGIN, about());
        return super::sessions::issue_to_new(context, settings, asked, &id, true, noted, now).await;
    }
    let made = read_back(context, &id).await?;
    if let Err(error) =
        send_confirmation(context, settings, &made, MailKind::Confirmation, &redirect, now, flow.as_ref()).await
    {
        forget(context, &id).await;
        return Err(error);
    }
    audit::note(context, settings, &[Entry::of(&actor, audit::CONFIRMATION_REQUESTED, about())]).await;
    created(context, settings, &id).await?;
    Ok(ok(&present(&read_back(context, &id).await?, true)))
}

/// How a code goes to a phone (`channel`) : by SMS, unless something else is said.
fn channel_of(body: &Map<String, Value>) -> &str {
    given(body, "channel").unwrap_or("sms")
}

/// A sign-up with a phone and a password.
async fn sign_up_by_phone(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    (phone, channel): (&str, &str),
    password: &str,
    data: Map<String, Value>,
    now: i64,
) -> Result<Reply> {
    if !settings.phone() {
        return Err(AuthError::new(400, "phone_provider_disabled", "Phone signups are disabled"));
    }
    let phone = valid_phone(phone)?;
    // `enable_confirmations` off : a number is taken as it is given.
    let confirmed = settings.sms_autoconfirm;
    let about = || json!({ "provider": "phone" });
    let signed_up =
        |actor: &Actor| Entry::of(actor, audit::SIGNED_UP, json!({ "channel": channel, "provider": "phone" }));
    if let Some(existing) = raw_user_by_phone(context, &phone).await? {
        let actor = Actor::user(&existing);
        if field(&existing, "phone_confirmed_at").is_some() {
            audit::note(context, settings, &[Entry::of(&actor, audit::REPEATED_SIGN_UP, about())]).await;
            return already_registered(settings, "phone", &phone, &data);
        }
        let id = field(&existing, "id").unwrap_or_default();
        let elsewhere = field(&existing, "email_confirmed_at").is_some();
        if confirmed {
            confirm_phone(context, id).await?;
            audit::note(context, settings, &[signed_up(&actor)]).await;
            if elsewhere {
                return Ok(nobody_new("phone", &phone, &data));
            }
            let noted = Entry::of(&actor, audit::LOGIN, about());
            return super::sessions::issue_to_new(context, settings, asked, id, false, noted, now).await;
        }
        // Not confirmed yet : the code is sent again.
        send_phone_code(context, settings, &existing, &phone, PhoneCode::Confirmation, now).await?;
        audit::note(context, settings, &[Entry::of(&actor, audit::CONFIRMATION_REQUESTED, about())]).await;
        if elsewhere {
            return Ok(nobody_new("phone", &phone, &data));
        }
        return Ok(ok(&present(&read_back(context, id).await?, false)));
    }
    let new = NewUser { password: Some(password.to_owned()), confirmed, ..signing_up("phone", &phone, data) };
    let said = new.user_metadata.clone();
    let id = create(context, settings, new).await?;
    let actor = Actor::made(&id, &phone, &said);
    if confirmed {
        audit::note(context, settings, &[signed_up(&actor)]).await;
        created(context, settings, &id).await?;
        let noted = Entry::of(&actor, audit::LOGIN, about());
        return super::sessions::issue_to_new(context, settings, asked, &id, true, noted, now).await;
    }
    let made = read_back(context, &id).await?;
    if let Err(error) = send_phone_code(context, settings, &made, &phone, PhoneCode::Confirmation, now).await {
        forget(context, &id).await;
        return Err(error);
    }
    audit::note(context, settings, &[Entry::of(&actor, audit::CONFIRMATION_REQUESTED, about())]).await;
    created(context, settings, &id).await?;
    Ok(ok(&present(&read_back(context, &id).await?, true)))
}

/// The answer of a sign-up with the address of somebody who is registered. Where a new user has to confirm first, it is
/// the one of a new user without an identity : it does not tell a stranger who has an account (and a client which looks
/// for it sees that `identities` is empty). Else the caller is told.
fn already_registered(settings: &Settings, provider: &str, address: &str, data: &Map<String, Value>) -> Result<Reply> {
    if !settings.email_confirmations || settings.sms_autoconfirm {
        return Err(AuthError::new(422, "user_already_exists", "User already registered"));
    }
    Ok(nobody_new(provider, address, data))
}

/// The answer of a sign-up which made nobody : it says no more than what was sent.
fn nobody_new(provider: &str, address: &str, data: &Map<String, Value>) -> Reply {
    let now = go_time(&chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Micros, true));
    ok(&json!({
        "id": uuid::Uuid::new_v4().to_string(),
        "aud": "authenticated",
        "role": "",
        "email": if provider == "email" { address } else { "" },
        "phone": if provider == "phone" { address } else { "" },
        "confirmation_sent_at": now,
        "app_metadata": { "provider": provider, "providers": [provider] },
        "user_metadata": data,
        "identities": [],
        "created_at": now,
        "updated_at": now,
        "is_anonymous": false,
    }))
}

/// A user who has to be there : one just made or changed.
async fn read_back(context: &Context, id: &str) -> Result<Value> {
    raw_user(context, id).await?.ok_or_else(|| AuthError::unexpected("the user went away"))
}

/// Confirms the email of a user, as `signupVerify` of GoTrue does : `email_confirmed_at`, `email_verified` in its metadata
/// and in each of its identities with this address, its confirmation code gone, and every link which waits for it.
///
/// # Errors
///
/// When the database refused it.
pub async fn confirm_email(context: &Context, id: &str) -> Result<()> {
    let sql = "WITH done AS (UPDATE auth.users SET email_confirmed_at = now(), confirmation_token = '', \
               raw_user_meta_data = coalesce(raw_user_meta_data, '{}'::jsonb) || '{\"email_verified\": true}'::jsonb, \
               updated_at = now() WHERE id = $1::uuid RETURNING id, email), \
               identity AS (UPDATE auth.identities i SET identity_data = i.identity_data || '{\"email_verified\": true}'::jsonb, \
               updated_at = now() FROM done WHERE i.user_id = done.id AND i.identity_data->>'email' <> '' \
               AND lower(i.identity_data->>'email') = lower(done.email) RETURNING i.id), \
               tokens AS (DELETE FROM auth.one_time_tokens WHERE user_id = $1::uuid RETURNING id) \
               SELECT (SELECT count(*) FROM done)";
    context
        .sql(sql, &[Some(id.to_owned())])
        .await
        .map(|_| ())
        .map_err(|error| AuthError::database("Database error confirming user", &error))
}

/// Confirms the email of a user no code of a confirmation proved, as `user.Confirm` alone does : their identity does not say
/// `email_verified`. Every code which waits for them goes, and it is a sign-in of theirs.
///
/// # Errors
///
/// When the database refused it.
pub(super) async fn confirm(context: &Context, id: &str) -> Result<()> {
    let email = "email_confirmed_at = coalesce(email_confirmed_at, now()), \
                 raw_user_meta_data = coalesce(raw_user_meta_data, '{}'::jsonb) || '{\"email_verified\": true}'::jsonb";
    confirm_by(context, id, email).await
}

/// Confirms the email of a user which a provider they linked verified (`user.Confirm`) : a guest is one no more.
pub(super) async fn confirmed_by_provider(context: &Context, id: &str) -> Result<()> {
    let sql = "WITH done AS (UPDATE auth.users SET email_confirmed_at = now(), confirmation_token = '', is_anonymous = false, \
               raw_user_meta_data = coalesce(raw_user_meta_data, '{}'::jsonb) || '{\"email_verified\": true}'::jsonb, \
               updated_at = now() WHERE id = $1::uuid RETURNING id) DELETE FROM auth.one_time_tokens WHERE user_id = $1::uuid";
    context
        .sql(sql, &[Some(id.to_owned())])
        .await
        .map(|_| ())
        .map_err(|error| AuthError::database("Database error confirming user", &error))
}

/// The same for their phone.
async fn confirm_phone(context: &Context, id: &str) -> Result<()> {
    confirm_by(context, id, "phone_confirmed_at = coalesce(phone_confirmed_at, now())").await
}

/// Confirms the phone of a user with the code which was sent to it, as `smsVerify` of GoTrue : a guest is one no more.
pub(super) async fn confirm_phone_by_code(context: &Context, id: &str) -> Result<()> {
    let sql = "WITH done AS (UPDATE auth.users SET phone_confirmed_at = now(), confirmation_token = '', is_anonymous = false, \
               updated_at = now() WHERE id = $1::uuid RETURNING id) DELETE FROM auth.one_time_tokens WHERE user_id = $1::uuid";
    context
        .sql(sql, &[Some(id.to_owned())])
        .await
        .map(|_| ())
        .map_err(|error| AuthError::database("Error confirming user", &error))
}

async fn confirm_by(context: &Context, id: &str, columns: &str) -> Result<()> {
    let sql = format!(
        "WITH done AS (UPDATE auth.users SET {columns}, confirmation_token = '', recovery_token = '', last_sign_in_at = now(), \
         updated_at = now() WHERE id = $1::uuid RETURNING id) DELETE FROM auth.one_time_tokens WHERE user_id = $1::uuid"
    );
    context
        .sql(&sql, &[Some(id.to_owned())])
        .await
        .map(|_| ())
        .map_err(|error| AuthError::database("Database error confirming user", &error))
}

/// Takes the password of a user who never confirmed their email : whoever set it may not own the address. Asked when its
/// owner signs in by a mail, else that password would open the account they just confirmed. Whether there was one.
///
/// # Errors
///
/// When the database refused it.
pub(super) async fn forget_unconfirmed_password(context: &Context, id: &str) -> Result<bool> {
    let sql = "UPDATE auth.users SET encrypted_password = NULL, updated_at = now() \
               WHERE id = $1::uuid AND email_confirmed_at IS NULL AND coalesce(encrypted_password, '') <> '' RETURNING id";
    context
        .sql(sql, &[Some(id.to_owned())])
        .await
        .map(|forgotten| !forgotten.rows.is_empty())
        .map_err(|error| AuthError::database("Database error updating user", &error))
}

/// Notes a code which was sent to a user : its hash and when, in the columns of the user and in `auth.one_time_tokens`.
async fn keep_code(
    context: &Context,
    id: &str,
    columns: (&str, &str, &str),
    hash: &str,
    relates_to: &str,
) -> Result<()> {
    let (column, sent, kind) = columns;
    let sql = format!("UPDATE auth.users SET {column} = $2, {sent} = now(), updated_at = now() WHERE id = $1::uuid");
    context
        .sql(&sql, &[Some(id.to_owned()), Some(hash.to_owned())])
        .await
        .map_err(|error| AuthError::database("Database error updating user", &error))?;
    keep_one_time_token(context, id, kind, hash, relates_to).await
}

/// The columns of a confirmation : the hash of its code, when it was sent, its kind of token.
const CONFIRMATION: (&str, &str, &str) = ("confirmation_token", "confirmation_sent_at", "confirmation_token");
/// The ones of a magic link and of a recovery.
const RECOVERY: (&str, &str, &str) = ("recovery_token", "recovery_sent_at", "recovery_token");
/// The ones of a code to sign in again.
const REAUTHENTICATION: (&str, &str, &str) =
    ("reauthentication_token", "reauthentication_sent_at", "reauthentication_token");

/// GoTrue's mark of a link which ends a flow of PKCE : the hash of its token starts with it, and the link leads to a
/// code for `POST /token?grant_type=pkce` instead of a session. The code of the mail stays the code.
pub const PKCE_PREFIX: &str = "pkce_";

/// What a request says of its flow of PKCE, checked as GoTrue's `validatePKCEParams` does : the challenge and its method come
/// together. The method is given in small letters, and not checked.
///
/// # Errors
///
/// A challenge without its method, a method without a challenge, a challenge which is none.
pub(super) fn pkce_of(challenge: Option<&str>, method: Option<&str>) -> Result<Option<(String, String)>> {
    let there = |text: &&str| !text.is_empty();
    let (challenge, method) = match (challenge.filter(there), method.filter(there)) {
        (None, None) => return Ok(None),
        (Some(challenge), Some(method)) => (challenge, method),
        _ => return Err(AuthError::validation("PKCE flow requires code_challenge_method and code_challenge")),
    };
    if !(43..=128).contains(&challenge.len()) {
        return Err(AuthError::validation("code challenge has to be between 43 and 128 characters"));
    }
    if !challenge.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"._~-".contains(&byte)) {
        return Err(AuthError::validation(
            "code challenge can only contain alphanumeric characters, hyphens, periods, underscores and tildes",
        ));
    }
    Ok(Some((challenge.to_owned(), method.to_lowercase())))
}

/// A method of PKCE there is none of.
pub(super) fn known_method(method: &str) -> Result<()> {
    let known = matches!(method, "s256" | "plain");
    if known { Ok(()) } else { Err(AuthError::validation("Invalid code_challenge_method")) }
}

/// A flow of PKCE an email starts : `code_challenge` and `code_challenge_method` of `/otp`, `/signup` or `/recover`, as
/// supabase-js sends them with `flowType: 'pkce'` (the default of `@supabase/ssr`).
pub(super) struct EmailFlow {
    challenge: String,
    method: String,
}

impl EmailFlow {
    /// The flow a body asks for, if any, checked as GoTrue's `validatePKCEParams` does : the challenge and its method come
    /// together. The method is read when the flow is kept (`keep`), as GoTrue reads it.
    ///
    /// # Errors
    ///
    /// A challenge without its method, a method without a challenge, a challenge which is none.
    pub(super) fn of(body: &Map<String, Value>) -> Result<Option<Self>> {
        let flow = pkce_of(given(body, "code_challenge"), given(body, "code_challenge_method"))?;
        Ok(flow.map(|(challenge, method)| Self { challenge, method }))
    }

    /// Keeps the flow of a user, as GoTrue's `generateFlowState` : the link of the mail which is sent next gives a code
    /// of it. `provider` and `method` are GoTrue's (`email` and `email/signup`, `magiclink`, `recovery`).
    ///
    /// # Errors
    ///
    /// A method of no known kind : GoTrue fails there with no word of its own (500, no `x-sb-error-code`).
    async fn keep(&self, context: &Context, user_id: &str, provider: &str, method: &str) -> Result<String> {
        if self.method != "s256" && self.method != "plain" {
            return Err(AuthError {
                unnamed: true,
                ..AuthError::unexpected("Unexpected failure, please check server logs for more information")
            });
        }
        let id = uuid::Uuid::new_v4().to_string();
        context
            .sql(
                &format!(
                    "{} INSERT INTO auth.flow_state (id, user_id, code_challenge, code_challenge_method, provider_type, \
                     authentication_method, created_at, updated_at) \
                     VALUES ($1::uuid, $2::uuid, $3::text, $4::auth.code_challenge_method, $5::text, $6::text, now(), now())",
                    super::without_old("flow_state", super::A_DAY_OLD)
                ),
                &[
                    Some(id.clone()),
                    Some(user_id.to_owned()),
                    Some(self.challenge.clone()),
                    Some(self.method.clone()),
                    Some(provider.to_owned()),
                    Some(method.to_owned()),
                ],
            )
            .await
            .map_err(|error| AuthError::database("Database error saving flow state", &error))?;
        Ok(id)
    }
}

/// A mail on its way : boxed, so that the futures of the callers which wait for it stay small.
type Sending<'a> = std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>>;

/// The flow of a mail is kept before it goes, and taken back when it could not go.
async fn in_flow(
    context: &Context,
    user: &Value,
    flow: Option<&EmailFlow>,
    (provider, method): (&str, &str),
    send: Sending<'_>,
) -> Result<()> {
    let Some(flow) = flow else { return send.await };
    let id = crate::boxed(flow.keep(context, field(user, "id").unwrap_or_default(), provider, method)).await?;
    let sent = send.await;
    if sent.is_err()
        && let Err(error) = context.sql("DELETE FROM auth.flow_state WHERE id = $1::uuid", &[Some(id.clone())]).await
    {
        tracing::warn!(%error, "the flow of a mail which could not go stays");
    }
    sent
}

/// A code and a link to the email of a user, then their hash kept : what could not be sent is not kept, so it may be
/// asked for again at once. In a flow of PKCE the hash carries GoTrue's prefix (`pkce_`).
async fn send_code(
    context: &Context,
    settings: &Settings,
    user: &Value,
    kind: MailKind,
    redirect: &str,
    columns: (&str, &str, &str),
    pkce: bool,
) -> Result<()> {
    let email = field(user, "email").unwrap_or_default();
    let otp = code(settings.otp_length);
    let hash = token_hash(email, &otp);
    let hash = if pkce { format!("{PKCE_PREFIX}{hash}") } else { hash };
    let shown = present(user, false);
    let letter =
        Letter { kind, user: &shown, code: (&otp, &hash), current: None, redirect, change: mail::Change::default() };
    mail::send(context, settings, &letter).await?;
    keep_code(context, field(user, "id").unwrap_or_default(), columns, &hash, email).await
}

/// Sends the mail which confirms an email (a sign-up, an invite) : a code, and a link with its hash. With a flow of
/// PKCE (a sign-up, or a code asked by somebody new), its link gives a code of the flow (GoTrue's `email/signup`).
pub(super) async fn send_confirmation(
    context: &Context,
    settings: &Settings,
    user: &Value,
    kind: MailKind,
    redirect: &str,
    now: i64,
    flow: Option<&EmailFlow>,
) -> Result<()> {
    mail_allowed(settings, user, "_confirmation_sent_at_epoch", now)?;
    let send = Box::pin(send_code(context, settings, user, kind, redirect, CONFIRMATION, flow.is_some()));
    crate::boxed(in_flow(context, user, flow, ("email", "email/signup"), send)).await
}

/// Sends the codes of a change of email : one to the new address and, when the settings ask for both
/// (`double_confirm_changes`) and the user has one, one to the old address.
async fn send_email_change(
    context: &Context,
    settings: &Settings,
    user: &Value,
    email: &str,
    redirect: &str,
    now: i64,
    pkce: bool,
) -> Result<()> {
    mail_allowed(settings, user, "_email_change_sent_at_epoch", now)?;
    let id = field(user, "id").unwrap_or_default();
    let hash_of = |address: &str, otp: &str| {
        let hash = token_hash(address, otp);
        if pkce { format!("{PKCE_PREFIX}{hash}") } else { hash }
    };
    let otp = code(settings.otp_length);
    let hash = hash_of(email, &otp);
    let current = field(user, "email").filter(|_| settings.double_confirm).map(|old| {
        let otp = code(settings.otp_length);
        let hash = hash_of(old, &otp);
        (old, otp, hash)
    });
    let mut shown = present(user, false);
    shown["new_email"] = json!(email);
    let letter = Letter {
        kind: MailKind::EmailChange,
        user: &shown,
        code: (&otp, &hash),
        current: current.as_ref().map(|(_, otp, hash)| (otp.as_str(), hash.as_str())),
        redirect,
        change: mail::Change::default(),
    };
    mail::send(context, settings, &letter).await?;
    let current_hash = current.as_ref().map(|(_, _, hash)| hash.clone()).unwrap_or_default();
    context
        .sql(
            "UPDATE auth.users SET email_change = $2, email_change_token_new = $3, email_change_token_current = $4, \
             email_change_sent_at = now(), email_change_confirm_status = 0, updated_at = now() WHERE id = $1::uuid",
            &[Some(id.to_owned()), Some(email.to_owned()), Some(hash.clone()), Some(current_hash)],
        )
        .await
        .map_err(|error| AuthError::database("Database error updating user", &error))?;
    keep_one_time_token(context, id, "email_change_token_new", &hash, email).await?;
    if let Some((old, _, hash)) = &current {
        keep_one_time_token(context, id, "email_change_token_current", hash, old).await?;
    }
    Ok(())
}

/// What a code sent by SMS is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PhoneCode {
    /// A sign-up, a sign-in.
    Confirmation,
    /// A change of phone.
    Change,
    /// To sign in again.
    Reauthentication,
}

impl PhoneCode {
    /// Where the hash of the code is kept, when it was sent, and the key of that time in a raw user.
    const fn kept(self) -> ((&'static str, &'static str, &'static str), &'static str) {
        match self {
            Self::Confirmation => (CONFIRMATION, "_confirmation_sent_at_epoch"),
            Self::Change => {
                (("phone_change_token", "phone_change_sent_at", "phone_change_token"), "_phone_change_sent_at_epoch")
            }
            Self::Reauthentication => (REAUTHENTICATION, "_reauthentication_sent_at_epoch"),
        }
    }
}

/// Sends a code by SMS, then keeps its hash : a test number gets nothing, its code is fixed. Gives the id of the message,
/// when it has one.
async fn send_phone_code(
    context: &Context,
    settings: &Settings,
    user: &Value,
    phone: &str,
    what: PhoneCode,
    now: i64,
) -> Result<Option<String>> {
    let (columns, sent) = what.kept();
    if let Some(wait) = too_soon(user.get(sent).and_then(Value::as_f64), settings.sms_frequency, exact(now)) {
        return Err(rate_limited("over_sms_send_rate_limit", wait));
    }
    let (otp, message_id) = match settings.test_otp.get(phone) {
        Some(fixed) => (fixed.clone(), Some("test-otp".to_owned())),
        None => {
            let otp = code(settings.sms_otp_length);
            let mut shown = present(user, false);
            if what == PhoneCode::Change {
                shown["new_phone"] = json!(phone);
            }
            let message_id = sms::send(context, settings, &shown, phone, &otp).await?;
            (otp, message_id)
        }
    };
    let id = field(user, "id").unwrap_or_default();
    if what == PhoneCode::Change {
        context
            .sql(
                "UPDATE auth.users SET phone_change = $2, updated_at = now() WHERE id = $1::uuid",
                &[Some(id.to_owned()), Some(phone.to_owned())],
            )
            .await
            .map_err(|error| AuthError::database("Database error updating user", &error))?;
    }
    keep_code(context, id, columns, &token_hash(phone, &otp), phone).await?;
    Ok(message_id)
}

/// The answer of a code sent by SMS : the id of its message, when it has one.
fn sent_reply(message_id: Option<String>) -> Reply {
    let mut answer = Map::new();
    answer.extend(message_id.map(|id| ("message_id".to_owned(), Value::String(id))));
    ok(&Value::Object(answer))
}

/// Gives a user the identity of an email or a phone they proved to be theirs : the one they have is changed, else one is
/// made. Whether it is new.
pub(super) async fn prove_identity(context: &Context, id: &str, provider: &str, value: &str) -> Result<bool> {
    let verified = format!("{provider}_verified");
    let proved = json!({ provider: value, &verified: true });
    let mut whole = json!({ "sub": id, "email_verified": false, "phone_verified": false });
    whole[provider] = json!(value);
    whole[&verified] = json!(true);
    context
        .sql(
            "WITH there AS (UPDATE auth.identities SET identity_data = identity_data || $3::jsonb, updated_at = now() \
               WHERE user_id = $1::uuid AND provider = $2::text RETURNING id) \
             INSERT INTO auth.identities (id, provider_id, user_id, identity_data, provider, last_sign_in_at, created_at, updated_at) \
             SELECT gen_random_uuid(), $1::text, $1::uuid, $4::jsonb, $2::text, now(), now(), now() \
             WHERE NOT EXISTS (SELECT 1 FROM there) RETURNING id",
            &[Some(id.to_owned()), Some(provider.to_owned()), Some(proved.to_string()), Some(whole.to_string())],
        )
        .await
        .map(|made| !made.rows.is_empty())
        .map_err(|error| AuthError::database("Database error updating identity", &error))
}

/// A phone number a user proved to be theirs (or which needs no proof) takes the place of the one they had. They are told by
/// mail, where they have one.
pub(super) async fn take_phone(context: &Context, settings: &Settings, user: &Value, phone: &str) -> Result<()> {
    let id = field(user, "id").unwrap_or_default();
    let is_new = prove_identity(context, id, "phone", phone).await?;
    context
        .sql(
            "WITH done AS (UPDATE auth.users SET phone = $2, phone_change = '', phone_change_token = '', phone_confirmed_at = now(), \
             is_anonymous = false, updated_at = now() WHERE id = $1::uuid RETURNING id) \
             DELETE FROM auth.one_time_tokens WHERE user_id = $1::uuid",
            &[Some(id.to_owned()), Some(phone.to_owned())],
        )
        .await
        .map_err(|error| AuthError::database("Database error updating user", &error))?;
    audit::note(context, settings, &[Entry::of(&Actor::user(user), audit::MODIFIED, Value::Null)]).await;
    if let Some(old_phone) = field(user, "phone").filter(|old| *old != phone && !phone.is_empty()) {
        let change = mail::Change { old_phone, ..mail::Change::default() };
        mail::notify(context, settings, MailKind::PhoneChanged, id, change).await;
    }
    if is_new {
        let change = mail::Change { provider: "phone", ..mail::Change::default() };
        mail::notify(context, settings, MailKind::IdentityLinked, id, change).await;
    }
    Ok(())
}

/// `GET /user` : the user of the token, while its session lives. A program the user signed in to reads it too.
pub(super) async fn get_user(context: &Context, caller: &Caller) -> Result<Reply> {
    let (user, _) = signed_in(context, caller).await?;
    Ok(ok(&present(&user, false)))
}

/// The session of a token : the program it was given to, when it was, and what the user let it do.
#[derive(Debug, Clone, Default)]
pub(super) struct Session {
    /// Its id.
    pub id: String,
    /// The program (`oauth_client_id`).
    pub client: Option<String>,
    /// Its scopes, a space between two.
    pub scopes: String,
    /// Whether a second factor raised it (`aal2`).
    pub raised: bool,
    /// The factor which did.
    pub factor: Option<String>,
    /// When it was made, in seconds.
    pub made: f64,
}

/// What stands before the `LATERAL` part of a statement which reads the program of a session (`oauth_client_id`, `scopes`). A
/// database whose `auth` is older than programs has none of these columns : a name no table of a part has is looked for in what
/// stands before it, so it is NULL there. (`to_jsonb(s) ->> 'scopes'` says the same, and makes a JSON of the whole session for
/// it, for every request of somebody who is signed in.)
pub(super) const NO_PROGRAM: &str = "(SELECT NULL::text AS oauth_client_id, NULL::text AS scopes) AS no_program";

/// The user of the caller's token, on the paths which are the user's own : the token of a program is refused there.
///
/// # Errors
///
/// As [`signed_in`], and `no_authorization` for the token of a program.
pub async fn signed_in_user(context: &Context, caller: &Caller) -> Result<Value> {
    signed_in_self(context, caller).await.map(|(user, _)| user)
}

/// [`signed_in_user`], and the session of the token.
///
/// # Errors
///
/// As [`signed_in_user`].
pub(super) async fn signed_in_self(context: &Context, caller: &Caller) -> Result<(Value, Session)> {
    let (user, session) = signed_in(context, caller).await?;
    let session = session.unwrap_or_default();
    if session.client.is_some() {
        return Err(super::oauth_server::not_for_programs());
    }
    Ok((user, session))
}

/// Whether a user has a second factor which was verified (`HasMFAEnabled`) : what changes the account then needs a session
/// which was raised with it.
#[must_use]
pub(super) fn has_second_factor(user: &Value) -> bool {
    user["factors"].as_array().is_some_and(|factors| factors.iter().any(|factor| factor["status"] == "verified"))
}

/// The id of the user of the caller's token.
///
/// # Errors
///
/// `bad_jwt` for a key of the project, which is nobody's token, `no_authorization` for no token at all.
pub(super) fn user_id_of(caller: &Caller) -> Result<String> {
    if !caller.has_token {
        return Err(super::no_token());
    }
    caller
        .user_id()
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| AuthError::new(403, "bad_jwt", "invalid claim: missing sub claim"))
}

/// A token whose user is not there any more.
fn no_user() -> AuthError {
    AuthError::new(403, "user_not_found", "User from sub claim in JWT does not exist")
}

/// The user of the caller's token, and its session, which must still be there.
///
/// # Errors
///
/// `bad_jwt` for a key of the project, which is nobody's token, and for ids which are none, `user_not_found`,
/// `session_not_found` when its session went, `user_banned`.
pub(super) async fn signed_in(context: &Context, caller: &Caller) -> Result<(Value, Option<Session>)> {
    let user_id = uuid::Uuid::parse_str(&user_id_of(caller)?)
        .map_err(|_| AuthError::new(400, "bad_jwt", "invalid claim: sub claim must be a UUID"))?;
    let session_id = match caller.claims.get("session_id").and_then(Value::as_str).filter(|id| !id.is_empty()) {
        Some(id) => uuid::Uuid::parse_str(id)
            .map(|id| (!id.is_nil()).then_some(id))
            .map_err(|_| AuthError::new(403, "bad_jwt", "invalid claim: session_id claim must be a UUID"))?,
        None => None,
    };
    let rows = context
        .read(&SIGNED_IN, &[Some(user_id.to_string()), session_id.map(|id| id.to_string())])
        .await
        .map_err(|error| AuthError::database("Database error finding user", &error))?;
    // (The sessions of a user go with them : Auth looks for the user first.)
    let mut row = rows.rows.into_iter().next().ok_or_else(no_user)?.into_iter();
    let user = row.next().flatten().unwrap_or_default();
    let user: Value =
        serde_json::from_str(&user).map_err(|error| AuthError::unexpected(format!("the user is no JSON : {error}")))?;
    let held = row.next().flatten().and_then(|held| serde_json::from_str::<Value>(&held).ok());
    if session_id.is_some() && held.is_none() {
        return Err(AuthError::new(403, "session_not_found", "Session from session_id claim in JWT does not exist"));
    }
    let session = held.map(|held| {
        let text = |at: usize| held[at].as_str().filter(|text| !text.is_empty()).map(str::to_owned);
        Session {
            id: session_id.map(|id| id.to_string()).unwrap_or_default(),
            client: text(0),
            scopes: text(1).unwrap_or_default(),
            raised: held[2].as_str() == Some("aal2"),
            factor: text(3),
            made: held[4].as_f64().unwrap_or_default(),
        }
    });
    // Somebody banned meanwhile still holds an access token.
    if user.get("_banned").and_then(Value::as_bool).unwrap_or(false) {
        return Err(AuthError::new(403, "user_banned", "User is banned"));
    }
    Ok((user, session))
}

/// What an app gave of a body, and it is not empty.
fn given<'a>(body: &'a Map<String, Value>, name: &str) -> Option<&'a str> {
    body.get(name).and_then(Value::as_str).filter(|value| !value.is_empty())
}

/// GoTrue's words for a channel of SMS nobody has.
const CHANNEL: &str = "Invalid channel, supported values are 'sms' or 'whatsapp'. 'whatsapp' is only supported if Twilio or \
     Twilio Verify is used as the provider.";

/// The way a code goes to a phone (`channel`) : any, where the hook of the project sends it, which is told.
///
/// # Errors
///
/// Another one than SMS, or than WhatsApp with Twilio.
pub(super) fn check_channel(settings: &Settings, body: &Map<String, Value>) -> Result<()> {
    let hooked = !matches!(settings.hooks.get(hooks::Name::SendSms), Ok(None));
    let twilio = settings.sms_provider.as_deref().is_some_and(|provider| provider.starts_with("twilio"));
    match given(body, "channel") {
        None | Some("sms") => Ok(()),
        Some("whatsapp") if hooked || twilio => Ok(()),
        Some(_) if hooked => Ok(()),
        Some(_) => Err(AuthError::validation(CHANNEL)),
    }
}

/// `data` merged into a column of metadata of a user : its keys take the place of the ones there, one which is null goes.
pub(super) async fn merge_metadata(context: &Context, id: &str, column: &str, data: &Value) -> Result<()> {
    let sql = format!(
        "UPDATE auth.users SET {column} = CASE WHEN {column} IS NULL THEN $2::jsonb ELSE ({column} || $2::jsonb) - \
         ARRAY(SELECT key FROM jsonb_each($2::jsonb) WHERE value = 'null'::jsonb) END, updated_at = now() WHERE id = $1::uuid"
    );
    context
        .sql(&sql, &[Some(id.to_owned()), Some(data.to_string())])
        .await
        .map(|_| ())
        .map_err(|error| AuthError::database("Error updating user", &error))
}

/// Whether the caller may give their account another password : who signed in more than a day ago proves again who they are
/// (`secure_password_change`), with the code of `GET /reauthenticate` ; the old password is asked for where the settings want
/// it (`require_current_password`), but of somebody who came by a code or a link to recover the account.
async fn may_change_password(
    context: &Context,
    settings: &Settings,
    (user, session): (&Value, &Session),
    body: &Map<String, Value>,
    password: &str,
    now: i64,
) -> Result<()> {
    let id = field(user, "id").unwrap_or_default();
    if settings.secure_password_change && (session.id.is_empty() || now as f64 > session.made + 86_400.0) {
        let nonce = given(body, "nonce").ok_or_else(|| {
            AuthError::new(400, "reauthentication_needed", "Password update requires reauthentication")
        })?;
        let refused = || AuthError::new(422, "reauthentication_not_valid", "Nonce has expired or is invalid");
        let (address, expiry) = match (field(user, "email"), field(user, "phone")) {
            (Some(email), _) => (email, settings.otp_expiry),
            (None, Some(phone)) => (phone, settings.sms_otp_expiry),
            (None, None) => {
                let said = "Reauthentication requires an email or a phone number";
                return Err(AuthError::new(422, "reauthentication_not_valid", said));
            }
        };
        let kept = field(user, "_reauthentication_token").ok_or_else(refused)?;
        let sent = user["_reauthentication_sent_at_epoch"].as_f64().ok_or_else(refused)?;
        let same = am_crypto::hash::same_secret(kept.as_bytes(), token_hash(address, nonce).as_bytes());
        if !same || now as f64 > sent + expiry as f64 {
            return Err(refused());
        }
        let sql = "WITH done AS (UPDATE auth.users SET reauthentication_token = '', updated_at = now() WHERE id = $1::uuid \
                   RETURNING id) DELETE FROM auth.one_time_tokens WHERE user_id = $1::uuid";
        context
            .sql(sql, &[Some(id.to_owned())])
            .await
            .map_err(|error| AuthError::database("Error during reauthentication", &error))?;
    }
    let old = field(user, "_password");
    if password.is_empty() || old.is_none() {
        return Ok(());
    }
    if settings.require_current_password && !super::sessions::is_recovery(context, &session.id).await? {
        let said = "Current password required when setting new password.";
        let current =
            given(body, "current_password").ok_or_else(|| AuthError::new(400, "current_password_required", said))?;
        if !password_matches(current, old) {
            return Err(AuthError::new(400, "current_password_invalid", said));
        }
    }
    if password_matches(password, old) {
        return Err(AuthError::new(422, "same_password", "New password should be different from the old password."));
    }
    Ok(())
}

/// `PUT /user` : the metadata, the password, the email or the phone of the caller. Everything is checked before anything is
/// written, as in GoTrue's transaction.
pub(super) async fn update_user(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    caller: &Caller,
    query: &BTreeMap<String, String>,
    now: i64,
) -> Result<Reply> {
    let (user, session) = signed_in_self(context, caller).await?;
    let id = field(&user, "id").unwrap_or_default().to_owned();
    let body = params::of(asked, &params::USER_UPDATE)?;
    let email = given(&body, "email").map(valid_email).transpose()?;
    let phone = given(&body, "phone").map(valid_phone).transpose()?;
    if phone.is_some() {
        check_channel(settings, &body)?;
    }
    let password = body.get("password").and_then(Value::as_str);
    if let Some(password) = password {
        check_password(settings, password)?;
    }
    if body.contains_key("app_metadata") {
        return Err(AuthError::new(403, "not_admin", "Updating app_metadata requires admin privileges"));
    }
    let new_password = password.filter(|password| !password.is_empty());
    let new_email = email.filter(|email| Some(email.as_str()) != field(&user, "email"));
    let new_phone = phone.filter(|phone| Some(phone.as_str()) != field(&user, "phone"));
    // Who only knows the password of an account with a second factor does not take the account over.
    if has_second_factor(&user)
        && !session.raised
        && (new_password.is_some() || new_email.is_some() || new_phone.is_some())
    {
        let said = "AAL2 session is required to update email or password when MFA is enabled.";
        return Err(AuthError::new(401, "insufficient_aal", said));
    }
    let anonymous = user["is_anonymous"].as_bool().unwrap_or(false);
    if anonymous && new_password.is_some() && !body.contains_key("email") && !body.contains_key("phone") {
        let said = "Updating password of an anonymous user without an email or phone is not allowed";
        return Err(AuthError::new(422, "validation_failed", said));
    }
    if user["_sso"].as_bool().unwrap_or(false)
        && (new_password.is_some() || new_email.is_some() || new_phone.is_some() || given(&body, "nonce").is_some())
    {
        let said = "Updating email, phone, password of a SSO account only possible via SSO";
        return Err(AuthError::new(422, "user_sso_managed", said));
    }
    if let Some(email) = &new_email
        && raw_user_by_email(context, email).await?.is_some()
    {
        let said = "A user with this email address has already been registered";
        return Err(AuthError::new(422, "email_exists", said));
    }
    if let Some(phone) = &new_phone
        && raw_user_by_phone(context, phone).await?.is_some()
    {
        let said = "A user with this phone number has already been registered";
        return Err(AuthError::new(422, "phone_exists", said));
    }
    let flow = EmailFlow::of(&body)?;
    if let Some(password) = password {
        may_change_password(context, settings, (&user, &session), &body, password, now).await?;
        set_password(context, &id, password, Some(&session.id).filter(|id| !id.is_empty()).map(String::as_str)).await?;
        audit::note(context, settings, &[Entry::of(&Actor::user(&user), audit::UPDATED_PASSWORD, Value::Null)]).await;
        mail::notify(context, settings, MailKind::PasswordChanged, &id, mail::Change::default()).await;
    }
    if let Some(data) = body.get("data") {
        merge_metadata(context, &id, "raw_user_meta_data", data).await?;
    }
    if let Some(email) = &new_email {
        if anonymous && !settings.email_confirmations {
            // A guest who gives an address becomes somebody, as with a sign-up ; the ones who have an account prove theirs.
            super::sessions::take_email(context, settings, &user, email).await?;
        } else {
            let redirect = redirect_of(settings, asked, query);
            let send = Box::pin(send_email_change(context, settings, &user, email, &redirect, now, flow.is_some()));
            crate::boxed(in_flow(context, &user, flow.as_ref(), ("email_change", "email_change"), send)).await?;
        }
    }
    if let Some(phone) = &new_phone {
        if settings.sms_autoconfirm {
            take_phone(context, settings, &user, phone).await?;
        } else {
            send_phone_code(context, settings, &user, phone, PhoneCode::Change, now).await?;
        }
    }
    let updated =
        raw_user(context, &id).await?.ok_or_else(|| AuthError::new(404, "user_not_found", "User not found"))?;
    audit::note(context, settings, &[Entry::of(&Actor::user(&updated), audit::MODIFIED, Value::Null)]).await;
    Ok(ok(&present_changed(&updated, &user)))
}

/// `GET /reauthenticate` : a code to the caller, which a change of password then needs.
pub(super) async fn reauthenticate(context: &Context, settings: &Settings, caller: &Caller, now: i64) -> Result<Reply> {
    let user = signed_in_user(context, caller).await?;
    let noted = [Entry::of(&Actor::user(&user), audit::REAUTHENTICATE_REQUESTED, Value::Null)];
    match (field(&user, "email"), field(&user, "phone")) {
        (Some(_), _) => {
            if field(&user, "email_confirmed_at").is_none() {
                return Err(AuthError::new(422, "email_not_confirmed", "Please verify your email first."));
            }
            mail_allowed(settings, &user, "_reauthentication_sent_at_epoch", now)?;
            let (kind, site) = (MailKind::Reauthentication, settings.site_url.as_str());
            send_code(context, settings, &user, kind, site, REAUTHENTICATION, false).await?;
            audit::note(context, settings, &noted).await;
            Ok(ok(&json!({})))
        }
        (None, Some(phone)) => {
            if field(&user, "phone_confirmed_at").is_none() {
                return Err(AuthError::new(422, "phone_not_confirmed", "Please verify your phone first."));
            }
            let what = PhoneCode::Reauthentication;
            let sent = send_phone_code(context, settings, &user, phone, what, now).await?;
            audit::note(context, settings, &noted).await;
            Ok(sent_reply(sent))
        }
        (None, None) => {
            let said = "Reauthentication requires the user to have an email or a phone number";
            Err(AuthError::validation(said))
        }
    }
}

/// `POST /otp` : a code (and a link) by email, or a code by SMS ; a user is made when it is missing and `create_user`
/// says so.
pub(super) async fn otp(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    query: &BTreeMap<String, String>,
    now: i64,
) -> Result<Reply> {
    let body = params::of(asked, &params::OTP)?;
    let (email, phone) = (given(&body, "email"), given(&body, "phone"));
    if email.is_some() && phone.is_some() {
        return Err(AuthError::validation("Only an email address or phone number should be provided"));
    }
    if email.is_some() && given(&body, "channel").is_some() {
        return Err(AuthError::validation("Channel should only be specified with Phone OTP"));
    }
    let flow = EmailFlow::of(&body)?;
    if body.get("create_user").and_then(Value::as_bool) == Some(false) {
        // (What is no address is nobody's.)
        let found = match (email.and_then(email_of), phone.and_then(phone_of)) {
            (Some(email), _) => raw_user_by_email(context, &email).await?,
            (None, Some(phone)) => raw_user_by_phone(context, &phone).await?,
            (None, None) => None,
        };
        if found.is_none() && (email.is_some() || phone.is_some()) {
            return Err(AuthError::new(422, "otp_disabled", "Signups not allowed for otp"));
        }
    }
    match (email, phone) {
        (Some(email), _) => {
            let redirect = redirect_of(settings, asked, query);
            code_by_email(context, settings, email, data_of(&body), flow, &redirect, now).await
        }
        (None, Some(phone)) => code_by_phone(context, settings, phone, &body, now).await,
        (None, None) => Err(AuthError::validation("One of email or phone must be set")),
    }
}

/// `POST /magiclink` : `/otp` of older clients, for an email.
pub(super) async fn magic_link(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    query: &BTreeMap<String, String>,
    now: i64,
) -> Result<Reply> {
    if !settings.email {
        return Err(AuthError::new(422, "email_provider_disabled", "Email logins are disabled"));
    }
    let body = params::of(asked, &params::MAGIC_LINK)?;
    let email = given(&body, "email")
        .ok_or_else(|| AuthError::new(422, "validation_failed", "Password recovery requires an email"))?;
    let email = valid_email(email)?;
    let flow = EmailFlow::of(&body)?;
    code_by_email(context, settings, &email, data_of(&body), flow, &redirect_of(settings, asked, query), now).await
}

/// A code and a link which sign in, to an email.
async fn code_by_email(
    context: &Context,
    settings: &Settings,
    email: &str,
    data: Map<String, Value>,
    flow: Option<EmailFlow>,
    redirect: &str,
    now: i64,
) -> Result<Reply> {
    if !settings.email {
        return Err(AuthError::new(422, "email_provider_disabled", "Email logins are disabled"));
    }
    let email = valid_email(email)?;
    let existing = raw_user_by_email(context, &email).await?;
    let is_new = existing.is_none();
    let confirmed = |user: &Value| field(user, "email_confirmed_at").is_some();
    if let Some(user) = existing.as_ref().filter(|user| !confirmed(user))
        && forget_unconfirmed_password(context, field(user, "id").unwrap_or_default()).await?
    {
        let about = json!({ "reason": "unconfirmed_password_cleared" });
        audit::note(context, settings, &[Entry::of(&Actor::user(user), audit::MODIFIED, about)]).await;
    }
    // Somebody new, and somebody who never confirmed, sign up first. Where nobody has to confirm
    // (`enable_confirmations` off) they are confirmed at once, and get the magic link of everybody else.
    if !existing.as_ref().is_some_and(confirmed) && !settings.signup {
        return Err(signup_disabled());
    }
    let autoconfirm = !settings.email_confirmations;
    let user = match existing {
        Some(user) if confirmed(&user) || !autoconfirm => user,
        unconfirmed => {
            let id = match unconfirmed {
                Some(user) => field(&user, "id").unwrap_or_default().to_owned(),
                None => create(context, settings, signing_up("email", &email, data)).await?,
            };
            if autoconfirm {
                confirm(context, &id).await?;
            }
            let user = read_back(context, &id).await?;
            if autoconfirm {
                signed_up_by_code(context, settings, &user, "phone_confirmed_at", json!({ "provider": "email" })).await;
            }
            user
        }
    };
    let (sent, noted) = if !confirmed(&user) {
        // A user who never confirmed gets the confirmation : its code signs in too.
        let kind = MailKind::Confirmation;
        let sent = send_confirmation(context, settings, &user, kind, redirect, now, flow.as_ref()).await;
        (sent, (audit::CONFIRMATION_REQUESTED, json!({ "provider": "email" })))
    } else {
        let sent = send_recovery(context, settings, &user, MailKind::MagicLink, redirect, now, flow.as_ref()).await;
        (sent, (audit::RECOVERY_REQUESTED, Value::Null))
    };
    made_or_forgotten(context, settings, &user, is_new, sent).await?;
    audit::note(context, settings, &[Entry::of(&Actor::user(&user), noted.0, noted.1)]).await;
    Ok(ok(&json!({})))
}

/// Notes that somebody signed up who asked for a code where nobody has to confirm : they are signed up, and in, before the
/// code goes. `elsewhere` : the column which tells that they were known by another address, which signs nobody in.
async fn signed_up_by_code(context: &Context, settings: &Settings, user: &Value, elsewhere: &str, about: Value) {
    let actor = Actor::user(user);
    let signed_in = json!({ "provider": about["provider"] });
    let noted = [Entry::of(&actor, audit::SIGNED_UP, about), Entry::of(&actor, audit::LOGIN, signed_in)];
    audit::note(context, settings, if field(user, elsewhere).is_some() { &noted[..1] } else { &noted }).await;
}

/// A code which signs in, to a phone.
async fn code_by_phone(
    context: &Context,
    settings: &Settings,
    phone: &str,
    body: &Map<String, Value>,
    now: i64,
) -> Result<Reply> {
    if !settings.phone() {
        return Err(AuthError::new(400, "phone_provider_disabled", "Unsupported phone provider"));
    }
    let phone = valid_phone(phone)?;
    check_channel(settings, body)?;
    let existing = raw_user_by_phone(context, &phone).await?;
    let is_new = existing.is_none();
    let confirmed = |user: &Value| field(user, "phone_confirmed_at").is_some();
    if !existing.as_ref().is_some_and(confirmed) && !settings.signup {
        return Err(signup_disabled());
    }
    let user = match existing {
        Some(user) if confirmed(&user) || !settings.sms_autoconfirm => user,
        unconfirmed => {
            let id = match unconfirmed {
                Some(user) => field(&user, "id").unwrap_or_default().to_owned(),
                None => create(context, settings, signing_up("phone", &phone, data_of(body))).await?,
            };
            if settings.sms_autoconfirm {
                confirm_phone(context, &id).await?;
            }
            let user = read_back(context, &id).await?;
            if settings.sms_autoconfirm {
                let about = json!({ "channel": channel_of(body), "provider": "phone" });
                signed_up_by_code(context, settings, &user, "email_confirmed_at", about).await;
            }
            user
        }
    };
    let sent = send_phone_code(context, settings, &user, &phone, PhoneCode::Confirmation, now).await;
    // (Supabase leaves the id of the message out of the answer to a sign-up. The mail catcher is asked by it.)
    let sent = made_or_forgotten(context, settings, &user, is_new, sent).await?;
    let (action, about) = if confirmed(&user) {
        (audit::RECOVERY_REQUESTED, json!({ "channel": channel_of(body) }))
    } else {
        (audit::CONFIRMATION_REQUESTED, json!({ "provider": "phone" }))
    };
    audit::note(context, settings, &[Entry::of(&Actor::user(&user), action, about)]).await;
    Ok(sent_reply(sent))
}

/// What came of the code of a user who was made for it : told to the hook `after_user_created`, or the user goes again
/// when it could not be sent.
async fn made_or_forgotten<T>(
    context: &Context,
    settings: &Settings,
    user: &Value,
    is_new: bool,
    sent: Result<T>,
) -> Result<T> {
    let id = field(user, "id").unwrap_or_default();
    match &sent {
        Ok(_) if is_new => created(context, settings, id).await?,
        Err(_) if is_new => forget(context, id).await,
        _ => {}
    }
    sent
}

/// Sends a code and a link which sign in (a magic link) or let the password be reset : the recovery code of the user.
/// With a flow of PKCE, its link gives a code of the flow (GoTrue's `magiclink` or `recovery`).
async fn send_recovery(
    context: &Context,
    settings: &Settings,
    user: &Value,
    kind: MailKind,
    redirect: &str,
    now: i64,
    flow: Option<&EmailFlow>,
) -> Result<()> {
    mail_allowed(settings, user, "_recovery_sent_at_epoch", now)?;
    let method = if matches!(kind, MailKind::MagicLink) { "magiclink" } else { "recovery" };
    let send = Box::pin(send_code(context, settings, user, kind, redirect, RECOVERY, flow.is_some()));
    crate::boxed(in_flow(context, user, flow, (method, method), send)).await
}

/// The code and link of a magic link or of a recovery, without sending them (`/admin/generate_link`).
///
/// # Errors
///
/// When the database refused it.
pub async fn make_recovery(
    context: &Context,
    settings: &Settings,
    user_id: &str,
    email: &str,
) -> Result<(String, String)> {
    let otp = code(settings.otp_length);
    let hash = token_hash(email, &otp);
    context
        .sql(
            "UPDATE auth.users SET recovery_token = $2, recovery_sent_at = now(), updated_at = now() WHERE id = $1::uuid",
            &[Some(user_id.to_owned()), Some(hash.clone())],
        )
        .await
        .map_err(|error| AuthError::database("Database error updating user for recovery", &error))?;
    keep_one_time_token(context, user_id, "recovery_token", &hash, email).await?;
    Ok((otp, hash))
}

/// The code and link of a confirmation, without sending them (`/admin/generate_link` of a sign-up or an invite).
///
/// # Errors
///
/// When the database refused it.
pub async fn make_confirmation(
    context: &Context,
    settings: &Settings,
    user_id: &str,
    email: &str,
) -> Result<(String, String)> {
    let otp = code(settings.otp_length);
    let hash = token_hash(email, &otp);
    context
        .sql(
            "UPDATE auth.users SET confirmation_token = $2, confirmation_sent_at = now(), updated_at = now() WHERE id = $1::uuid",
            &[Some(user_id.to_owned()), Some(hash.clone())],
        )
        .await
        .map_err(|error| AuthError::database("Database error updating user for confirmation", &error))?;
    keep_one_time_token(context, user_id, "confirmation_token", &hash, email).await?;
    Ok((otp, hash))
}

/// The code and link with which one address agrees to a change of email, without sending them (`/admin/generate_link`) :
/// the new address, or the current one.
///
/// # Errors
///
/// When the address is another user's, or the database refused it.
pub async fn make_email_change(
    context: &Context,
    settings: &Settings,
    user: &Value,
    new: &str,
    of_new: bool,
) -> Result<(String, String)> {
    if !of_new && !settings.double_confirm {
        let why = "Enable secure email change to generate link for current email";
        return Err(AuthError::validation(why));
    }
    let new = &*valid_email(new)?;
    // (The address the user has already is taken too, as GoTrue's `IsDuplicatedEmail` looks last at the users themselves.)
    if raw_user_by_email(context, new).await?.is_some() {
        let why = "A user with this email address has already been registered";
        return Err(AuthError::new(422, "email_exists", why));
    }
    let id = field(user, "id").unwrap_or_default();
    let (address, column) = if of_new {
        (new, "email_change_token_new")
    } else {
        (field(user, "email").unwrap_or_default(), "email_change_token_current")
    };
    let otp = code(settings.otp_length);
    let hash = token_hash(address, &otp);
    let sql = format!(
        "UPDATE auth.users SET email_change = $2, {column} = $3, email_change_sent_at = now(), \
         email_change_confirm_status = 0, updated_at = now() WHERE id = $1::uuid"
    );
    context
        .sql(&sql, &[Some(id.to_owned()), Some(new.to_owned()), Some(hash.clone())])
        .await
        .map_err(|error| AuthError::database("Database error updating user", &error))?;
    keep_one_time_token(context, id, column, &hash, address).await?;
    Ok((otp, hash))
}

/// `POST /recover` : a code and a link which let the password be reset. A user who is not there gets the same answer.
pub(super) async fn recover(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    query: &BTreeMap<String, String>,
    now: i64,
) -> Result<Reply> {
    if !settings.email {
        return Err(AuthError::new(400, "email_provider_disabled", "Email logins are disabled"));
    }
    let body = params::of(asked, &params::RECOVER)?;
    let email = given(&body, "email").ok_or_else(|| AuthError::validation("Password recovery requires an email"))?;
    let email = valid_email(email)?;
    let flow = EmailFlow::of(&body)?;
    let redirect = redirect_of(settings, asked, query);
    if let Some(user) = raw_user_by_email(context, &email).await? {
        send_recovery(context, settings, &user, MailKind::Recovery, &redirect, now, flow.as_ref()).await?;
        audit::note(context, settings, &[Entry::of(&Actor::user(&user), audit::RECOVERY_REQUESTED, Value::Null)]).await;
    }
    Ok(ok(&json!({})))
}

/// `POST /resend` : the confirmation of a sign-up, or of a change of email or phone, sent again. What is confirmed, or not
/// being changed, gets nothing, and the answer does not say so.
pub(super) async fn resend(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    query: &BTreeMap<String, String>,
    now: i64,
) -> Result<Reply> {
    let body = params::of(asked, &params::RESEND)?;
    let kind = given(&body, "type").unwrap_or_default();
    let flow = match kind {
        "signup" | "email_change" => EmailFlow::of(&body)?,
        "sms" | "phone_change" => None,
        _ => {
            let said = "Missing one of these types: signup, email_change, sms, phone_change";
            return Err(AuthError::validation(said));
        }
    };
    let (email, phone) = (given(&body, "email"), given(&body, "phone"));
    if email.is_none() && kind == "signup" {
        return Err(AuthError::validation("Type provided requires an email address"));
    }
    if phone.is_none() && kind == "sms" {
        return Err(AuthError::validation("Type provided requires a phone number"));
    }
    let user = match (email, phone) {
        (Some(_), Some(_)) => {
            return Err(AuthError::validation("Only an email address or phone number should be provided."));
        }
        (Some(email), None) => {
            if !settings.email {
                return Err(AuthError::new(400, "email_provider_disabled", "Email logins are disabled"));
            }
            raw_user_by_email(context, &valid_email(email)?).await?
        }
        (None, Some(phone)) => {
            if !settings.phone() {
                return Err(AuthError::new(400, "phone_provider_disabled", "Phone logins are disabled"));
            }
            raw_user_by_phone(context, &valid_phone(phone)?).await?
        }
        (None, None) => return Err(AuthError::validation("Missing email address or phone number")),
    };
    let nothing = || Ok(ok(&json!({})));
    let Some(user) = user else { return nothing() };
    let redirect = redirect_of(settings, asked, query);
    let to_phone = match kind {
        "signup" => {
            if field(&user, "email_confirmed_at").is_none() {
                let kind = MailKind::Confirmation;
                send_confirmation(context, settings, &user, kind, &redirect, now, flow.as_ref()).await?;
                let noted = Entry::of(&Actor::user(&user), audit::CONFIRMATION_REQUESTED, Value::Null);
                audit::note(context, settings, &[noted]).await;
            }
            return nothing();
        }
        "email_change" => {
            if let Some(next) = field(&user, "new_email") {
                let send = send_email_change(context, settings, &user, next, &redirect, now, flow.is_some());
                let of = ("email_change", "email_change");
                crate::boxed(in_flow(context, &user, flow.as_ref(), of, Box::pin(send))).await?;
            }
            return nothing();
        }
        "sms" if field(&user, "phone_confirmed_at").is_none() => {
            field(&user, "phone").map(|phone| (phone, PhoneCode::Confirmation))
        }
        "phone_change" => field(&user, "new_phone").map(|phone| (phone, PhoneCode::Change)),
        _ => None,
    };
    match to_phone {
        Some((phone, what)) => {
            let sent = send_phone_code(context, settings, &user, phone, what, now).await?;
            if what == PhoneCode::Confirmation {
                let noted = Entry::of(&Actor::user(&user), audit::RECOVERY_REQUESTED, Value::Null);
                audit::note(context, settings, &[noted]).await;
            }
            Ok(sent_reply(sent))
        }
        None => nothing(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_written_as_go_writes_them() {
        assert_eq!(go_time("2026-12-14T12:57:41.227200Z"), "2026-12-14T12:57:41.2272Z");
        assert_eq!(go_time("2026-12-14T12:57:41.000000Z"), "2026-12-14T12:57:41Z");
        assert_eq!(go_time("2026-12-14T12:57:41.123456Z"), "2026-12-14T12:57:41.123456Z");
    }

    #[test]
    fn a_user_says_only_what_it_has() {
        let raw = json!({
            "id": "u1", "email": "a@b.co", "email_confirmed_at": "2026-12-14T12:57:41.227200Z", "invited_at": null,
            "confirmed_at": "2026-12-14T12:57:41.227200Z", "factors": null, "identities": [
                { "identity_id": "i1", "email": null, "last_sign_in_at": "2026-12-14T12:57:41.000000Z" }
            ],
            "user_metadata": { "when": "2026-12-14T12:57:41.227200Z" }, "_password": "secret"
        });
        let shown = present(&raw, false);
        assert_eq!(shown["email_confirmed_at"], "2026-12-14T12:57:41.2272Z");
        assert!(shown.get("invited_at").is_none());
        assert!(shown.get("factors").is_none());
        assert!(shown.get("_password").is_none());
        assert!(shown["identities"][0].get("email").is_none());
        assert_eq!(shown["identities"][0]["last_sign_in_at"], "2026-12-14T12:57:41Z");
        // What the people wrote is theirs.
        assert_eq!(shown["user_metadata"]["when"], "2026-12-14T12:57:41.227200Z");
        // A user just made has no `confirmed_at`.
        assert!(present(&raw, true).get("confirmed_at").is_none());
    }

    /// GoTrue writes its own fields in one order, and the maps of a user in the order of their names, at every depth.
    #[test]
    fn a_user_is_written_in_the_order_of_gotrue() {
        let raw = json!({
            "id": "u1", "aud": "authenticated", "phone": "", "confirmed_at": "2026-12-14T12:57:41.000000Z",
            "last_sign_in_at": "2026-12-14T12:57:41.000000Z", "app_metadata": { "providers": ["email"], "provider": "email" },
            "user_metadata": { "sub": "u1", "address": { "zip": "1", "city": "2" }, "email": "a@b.co" },
            "factors": [{ "id": "f1", "phone": null, "status": "verified", "created_at": "c", "updated_at": "u",
                "factor_type": "totp", "friendly_name": "app", "last_challenged_at": null }],
            "identities": [{ "identity_id": "i1", "identity_data": { "sub": "u1", "email": "a@b.co" } }],
            "created_at": "c", "is_anonymous": false, "_password": "x"
        });
        let names = |value: &Value| value.as_object().unwrap().keys().cloned().collect::<Vec<_>>().join(" ");
        let shown = present(&raw, false);
        let all = "id aud phone confirmed_at last_sign_in_at app_metadata user_metadata factors identities created_at is_anonymous";
        assert_eq!(names(&shown), all);
        assert_eq!(names(&shown["app_metadata"]), "provider providers");
        assert_eq!(
            shown["user_metadata"].to_string(),
            r#"{"address":{"city":"2","zip":"1"},"email":"a@b.co","sub":"u1"}"#
        );
        assert_eq!(names(&shown["identities"][0]["identity_data"]), "email sub");
        let factor = "id created_at updated_at status friendly_name factor_type phone last_challenged_at";
        assert_eq!(names(&shown["factors"][0]), factor);
        // Without `confirmed_at` the others stay where they are, and one who was changed has what stood there before.
        assert_eq!(names(&present(&raw, true)), all.replace("confirmed_at ", ""));
        let changed = present_changed(&raw, &json!({ "confirmed_at": "2020-01-01T00:00:00.500000Z" }));
        assert_eq!((names(&changed).as_str(), &changed["confirmed_at"]), (all, &json!("2020-01-01T00:00:00.5Z")));
        assert_eq!(names(&present_changed(&raw, &json!({}))), all.replace("confirmed_at ", ""));
    }

    #[test]
    fn codes_and_their_hashes_are_gotrue_s() {
        let made = code(6);
        assert_eq!(made.len(), 6);
        assert!(made.chars().all(|c| c.is_ascii_digit()));
        // sha224 of the email and the code, as GoTrue's GenerateTokenHash.
        assert_eq!(token_hash("alice@example.com", "123456").len(), 56);
        assert_eq!(token_hash("a", "b"), hex::encode(sha2::Sha224::digest(b"ab")));
    }

    #[test]
    fn emails_and_phones_are_kept_as_gotrue_keeps_them() {
        // As GoTrue 2.200.0 took and refused them.
        for (given, kept) in [
            ("Alice@Example.COM", Some("alice@example.com")),
            ("a@b", Some("a@b")),
            ("a+x@b.co", Some("a+x@b.co")),
            ("a..b@c.de", Some("a..b@c.de")),
            ("a@1.2.3.4", Some("a@1.2.3.4")),
            (" a@b.co", None),
            ("a@b.co ", None),
            ("a b@c.de", None),
            ("ü@b.co", None),
            ("a@bü.co", None),
            ("a@b..c", None),
            ("a@b.co.", None),
            ("a@-b.co", None),
            ("a@b_c.de", None),
            ("a@b@c.de", None),
            ("@b.co", None),
            ("a@", None),
            ("nope", None),
        ] {
            assert_eq!(email_of(given).as_deref(), kept, "{given}");
        }
        assert_eq!(phone_of("+1 555 000 1111"), Some("15550001111".to_owned()));
        assert_eq!(phone_of(" 15550001111 "), Some("15550001111".to_owned()));
        assert_eq!(phone_of("12"), Some("12".to_owned()), "the shortest of E.164");
        for wrong in ["", "+", "1", "0155500011", "+1 (555) 000-1111", "abc", "1234567890123456"] {
            assert_eq!(phone_of(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn passwords_are_hashed_with_bcrypt_as_gotrue_hashes_them() {
        let hashed = passwords::hash("Sample-Passw0rd!").expect("hashed");
        assert!(hashed.starts_with("$2a$10$"), "{hashed}");
        assert!(password_matches("Sample-Passw0rd!", Some(&hashed)));
        assert!(!password_matches("wrong", Some(&hashed)));
        assert!(!password_matches("x", None));
        // A hash GoTrue wrote is read.
        let gotrue = bcrypt::hash("other", 4).expect("hashed");
        assert!(password_matches("other", Some(&gotrue)));
    }

    #[test]
    fn a_code_is_sent_again_only_after_the_frequency() {
        assert_eq!(too_soon(Some(100.0), 60, 130.0), Some(30));
        assert_eq!(too_soon(Some(100.0), 60, 160.0), None);
        assert_eq!(too_soon(None, 60, 160.0), None);
        assert_eq!(too_soon(Some(100.9), 0, 100.0), None, "no wait at all");
        assert_eq!(too_soon(Some(103.0), 60, 100.0), Some(60), "the clock of the database is ahead");
        // One second is one second, whatever the second it began in.
        assert_eq!(too_soon(Some(100.9), 1, 101.8), Some(0));
        assert_eq!(too_soon(Some(100.9), 1, 101.95), None);
    }
}
