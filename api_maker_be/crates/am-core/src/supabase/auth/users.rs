//! The users of Auth : GoTrue's JSON of a user, sign-up (email, phone, anonymous), `/user`, `/otp`, `/recover`,
//! `/resend`, `/reauthenticate`.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde_json::{Map, Value, json};
use sha2::Digest as _;

use super::mail::{self, Kind as MailKind, Letter};
use super::{AuthError, Result, Settings, hooks, ok, redirect_of, sms, text};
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
                ELSE '{{}}'::jsonb END ORDER BY f.created_at) \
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
         '_banned', coalesce(u.banned_until > now(), false))",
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
        "SELECT {}::text, (SELECT json_build_array(held.client, held.scopes)::text FROM {NO_PROGRAM}, LATERAL (\
           SELECT oauth_client_id::text AS client, scopes::text AS scopes FROM auth.sessions s \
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

/// A user as GoTrue answers it, from what [`user_json_sql`] read. `fresh` : the user was just made (GoTrue answers the
/// row it wrote, which has no `confirmed_at`, a column the database makes).
#[must_use]
pub fn present(raw: &Value, fresh: bool) -> Value {
    let mut user = raw.clone();
    if let Value::Object(map) = &mut user {
        map.retain(|key, value| !key.starts_with('_') && !(OMITTED_EMPTY.contains(&key.as_str()) && value.is_null()));
        if fresh {
            map.remove("confirmed_at");
        }
        if let Some(Value::Array(identities)) = map.get_mut("identities") {
            for identity in identities.iter_mut() {
                if let Value::Object(identity) = identity {
                    identity
                        .retain(|key, value| !(matches!(key.as_str(), "email" | "last_sign_in_at") && value.is_null()));
                }
            }
        }
    }
    go_times(&mut user);
    user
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

/// An email written as GoTrue keeps it : trimmed, in small letters. `None` when it is no email.
#[must_use]
pub fn email_of(text: &str) -> Option<String> {
    let email = text.trim().to_lowercase();
    let (local, domain) = email.split_once('@')?;
    (!local.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !email.contains(' '))
    .then_some(email)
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
    let text = text.trim();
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

/// A password hashed as GoTrue hashes it (bcrypt, cost 10, `$2a$`).
///
/// # Errors
///
/// When the hash could not be made.
pub fn hash_password(password: &str) -> Result<String> {
    bcrypt::hash_with_result(password, 10)
        .map(|hashed| hashed.format_for_version(bcrypt::Version::TwoA))
        .map_err(|error| AuthError::unexpected(format!("Error hashing password: {error}")))
}

/// Whether a password is the one of a hash.
#[must_use]
pub fn password_matches(password: &str, hashed: Option<&str>) -> bool {
    hashed.filter(|hashed| !hashed.is_empty()).is_some_and(|hashed| bcrypt::verify(password, hashed).unwrap_or(false))
}

/// A new password, as GoTrue's `UpdatePassword` keeps it : every code waiting for the user and the times they were
/// sent go (a new password says the old one may not be trusted), and the user's other sessions end (all of them when
/// `session` is none : a change by the admin API).
///
/// # Errors
///
/// When the hash could not be made, or the database refused it.
pub async fn set_password(context: &Context, id: &str, password: &str, session: Option<&str>) -> Result<()> {
    let hashed = hash_password(password)?;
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

/// Checks a new password against the settings.
///
/// # Errors
///
/// `weak_password` when it is too short.
pub fn check_password(settings: &Settings, password: &str) -> Result<()> {
    if password.chars().count() < settings.password_length {
        return Err(AuthError::new(
            422,
            "weak_password",
            format!("Password should be at least {} characters.", settings.password_length),
        ));
    }
    Ok(())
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
        Some(password) => Some(hash_password(password)?),
        None => None,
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
fn too_soon(sent_epoch: Option<f64>, frequency: i64, now: f64) -> Option<i64> {
    let left = (sent_epoch? + frequency as f64 - now).min(frequency as f64);
    (left > 0.0).then(|| left.floor() as i64)
}

/// The time of a request with its fraction, of which `now` is the whole seconds : a frequency of one second is not two.
fn exact(now: i64) -> f64 {
    (chrono::Utc::now().timestamp_micros() as f64 / 1e6).max(now as f64)
}

/// The error of a code asked for again too soon : a mail, or an SMS.
fn rate_limited(code: &str, wait: i64) -> AuthError {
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

/// `POST /signup` : a user with an email or a phone and a password, or an anonymous one.
pub(super) async fn signup(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    body: &Map<String, Value>,
    query: &BTreeMap<String, String>,
    now: i64,
) -> Result<Reply> {
    let data = match body.get("data") {
        Some(Value::Object(data)) => data.clone(),
        _ => Map::new(),
    };
    let email = text(body, "email");
    let phone = text(body, "phone");
    let password = body.get("password").and_then(Value::as_str);
    if email.is_none() && phone.is_none() {
        // An anonymous sign-in.
        if !settings.anonymous {
            return Err(AuthError::new(422, "anonymous_provider_disabled", "Anonymous sign-ins are disabled"));
        }
        let user = NewUser { user_metadata: data, anonymous: true, ..NewUser::default() };
        let id = create(context, settings, user).await?;
        created(context, settings, &id).await?;
        return super::sessions::issue(context, settings, asked, &id, "anonymous", None, now).await;
    }
    if !settings.signup {
        return Err(AuthError::new(422, "signup_disabled", "Signups not allowed for this instance"));
    }
    let Some(password) = password.filter(|password| !password.is_empty()) else {
        return Err(AuthError::validation("Signup requires a valid password"));
    };
    check_password(settings, password)?;
    let redirect = redirect_of(settings, query, body);
    if let Some(email) = email {
        if !settings.email {
            return Err(AuthError::new(422, "email_provider_disabled", "Email signups are disabled"));
        }
        let flow = EmailFlow::of(body)?;
        let email =
            email_of(email).ok_or_else(|| AuthError::validation("Unable to validate email address: invalid format"))?;
        if let Some(existing) = raw_user_by_email(context, &email).await? {
            if field(&existing, "email_confirmed_at").is_some() {
                return already_registered(settings, "email", &email, &data);
            }
            if !settings.email_confirmations {
                // Nobody has to confirm : they are now. What this sign-up says of them is not kept, its password neither :
                // whoever asks may not be who made the user.
                let id = field(&existing, "id").unwrap_or_default();
                confirm(context, id).await?;
                return super::sessions::issue_to_new(context, settings, asked, id, false, now).await;
            }
            // Not confirmed yet : the confirmation is sent again.
            send_confirmation(context, settings, &existing, MailKind::Confirmation, &redirect, now, flow.as_ref())
                .await?;
            let user = read_back(context, field(&existing, "id").unwrap_or_default()).await?;
            return Ok(ok(&present(&user, false)));
        }
        let autoconfirm = !settings.email_confirmations;
        let mut new = signing_up("email", &email, data);
        if autoconfirm {
            // GoTrue notes it in the metadata of the user alone ; their identity says it once a mail proved it.
            new.user_metadata.insert("email_verified".to_owned(), json!(true));
        }
        let new = NewUser { password: Some(password.to_owned()), confirmed: autoconfirm, ..new };
        let id = create(context, settings, new).await?;
        if autoconfirm {
            created(context, settings, &id).await?;
            return super::sessions::issue_to_new(context, settings, asked, &id, true, now).await;
        }
        let made = read_back(context, &id).await?;
        if let Err(error) =
            send_confirmation(context, settings, &made, MailKind::Confirmation, &redirect, now, flow.as_ref()).await
        {
            forget(context, &id).await;
            return Err(error);
        }
        created(context, settings, &id).await?;
        return Ok(ok(&present(&read_back(context, &id).await?, true)));
    }
    // A phone and a password.
    let phone = phone
        .and_then(phone_of)
        .ok_or_else(|| AuthError::validation("Invalid phone number format (E.164 required)"))?;
    if !settings.phone() {
        return Err(AuthError::new(400, "phone_provider_disabled", "Unsupported phone provider"));
    }
    if let Some(existing) = raw_user_by_phone(context, &phone).await? {
        if field(&existing, "phone_confirmed_at").is_some() {
            return already_registered(settings, "phone", &phone, &data);
        }
        if settings.sms_autoconfirm {
            let id = field(&existing, "id").unwrap_or_default();
            confirm_phone(context, id).await?;
            return super::sessions::issue_to_new(context, settings, asked, id, false, now).await;
        }
        // Not confirmed yet : the code is sent again.
        send_phone_code(context, settings, &existing, &phone, PhoneCode::Confirmation, now).await?;
        let user = read_back(context, field(&existing, "id").unwrap_or_default()).await?;
        return Ok(ok(&present(&user, false)));
    }
    // `enable_confirmations` off : a number is taken as it is given.
    let confirmed = settings.sms_autoconfirm;
    let new = NewUser { password: Some(password.to_owned()), confirmed, ..signing_up("phone", &phone, data) };
    let id = create(context, settings, new).await?;
    if confirmed {
        created(context, settings, &id).await?;
        return super::sessions::issue_to_new(context, settings, asked, &id, true, now).await;
    }
    let made = read_back(context, &id).await?;
    if let Err(error) = send_phone_code(context, settings, &made, &phone, PhoneCode::Confirmation, now).await {
        forget(context, &id).await;
        return Err(error);
    }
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
    let now = go_time(&chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Micros, true));
    Ok(ok(&json!({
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
    })))
}

/// A user who has to be there : one just made or changed.
async fn read_back(context: &Context, id: &str) -> Result<Value> {
    raw_user(context, id).await?.ok_or_else(|| AuthError::unexpected("the user went away"))
}

/// Confirms the email of a user, as `user.Confirm` does : `email_confirmed_at`, `email_verified` in its metadata and
/// its email identity, its confirmation code gone.
///
/// # Errors
///
/// When the database refused it.
pub async fn confirm_email(context: &Context, id: &str) -> Result<()> {
    let sql = "WITH done AS (UPDATE auth.users SET email_confirmed_at = coalesce(email_confirmed_at, now()), confirmation_token = '', \
               raw_user_meta_data = coalesce(raw_user_meta_data, '{}'::jsonb) || '{\"email_verified\": true}'::jsonb, \
               updated_at = now() WHERE id = $1::uuid RETURNING id), \
               identity AS (UPDATE auth.identities SET identity_data = identity_data || '{\"email_verified\": true}'::jsonb, \
               updated_at = now() WHERE user_id = $1::uuid AND provider = 'email' AND (SELECT count(*) FROM done) > 0 RETURNING id), \
               tokens AS (DELETE FROM auth.one_time_tokens WHERE user_id = $1::uuid AND token_type = 'confirmation_token' RETURNING id) \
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

/// The same for their phone.
async fn confirm_phone(context: &Context, id: &str) -> Result<()> {
    confirm_by(context, id, "phone_confirmed_at = coalesce(phone_confirmed_at, now())").await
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
/// owner signs in by a mail, else that password would open the account they just confirmed.
///
/// # Errors
///
/// When the database refused it.
pub(super) async fn forget_unconfirmed_password(context: &Context, id: &str) -> Result<()> {
    let sql = "UPDATE auth.users SET encrypted_password = NULL, updated_at = now() \
               WHERE id = $1::uuid AND email_confirmed_at IS NULL AND coalesce(encrypted_password, '') <> ''";
    context
        .sql(sql, &[Some(id.to_owned())])
        .await
        .map(|_| ())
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

/// A flow of PKCE an email starts : `code_challenge` and `code_challenge_method` of `/otp`, `/signup` or `/recover`, as
/// supabase-js sends them with `flowType: 'pkce'` (the default of `@supabase/ssr`).
pub(super) struct EmailFlow {
    challenge: String,
    method: String,
}

impl EmailFlow {
    /// The flow a body asks for, if any : the challenge and its method come together, as GoTrue's `validatePKCEParams`
    /// wants them. The method is read when the flow is kept (`keep`), as GoTrue reads it.
    ///
    /// # Errors
    ///
    /// A challenge without its method, or a method without a challenge.
    pub(super) fn of(body: &Map<String, Value>) -> Result<Option<Self>> {
        let challenge = text(body, "code_challenge").filter(|challenge| !challenge.is_empty());
        let method = text(body, "code_challenge_method").filter(|method| !method.is_empty());
        match (challenge, method) {
            (None, None) => Ok(None),
            (Some(challenge), Some(method)) => {
                Ok(Some(Self { challenge: challenge.to_owned(), method: method.to_lowercase() }))
            }
            _ => Err(AuthError::validation("PKCE flow requires code_challenge_method and code_challenge")),
        }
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
                "INSERT INTO auth.flow_state (id, user_id, code_challenge, code_challenge_method, provider_type, \
                 authentication_method, created_at, updated_at) \
                 VALUES ($1::uuid, $2::uuid, $3::text, $4::auth.code_challenge_method, $5::text, $6::text, now(), now())",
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
    let letter = Letter { kind, user: &shown, code: (&otp, &hash), current: None, redirect };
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
) -> Result<()> {
    mail_allowed(settings, user, "_email_change_sent_at_epoch", now)?;
    let id = field(user, "id").unwrap_or_default();
    let otp = code(settings.otp_length);
    let hash = token_hash(email, &otp);
    let current = field(user, "email").filter(|_| settings.double_confirm).map(|old| {
        let otp = code(settings.otp_length);
        let hash = token_hash(old, &otp);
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
            let otp = code(6);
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
/// made ; `app_metadata.providers` lists it.
pub(super) async fn prove_identity(context: &Context, id: &str, provider: &str, value: &str) -> Result<()> {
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
             WHERE NOT EXISTS (SELECT 1 FROM there)",
            &[Some(id.to_owned()), Some(provider.to_owned()), Some(proved.to_string()), Some(whole.to_string())],
        )
        .await
        .map_err(|error| AuthError::database("Database error updating identity", &error))?;
    super::external::update_providers(context, id).await
}

/// A phone number a user proved to be theirs (or which needs no proof) takes the place of the one they had.
pub(super) async fn take_phone(context: &Context, id: &str, phone: &str) -> Result<()> {
    prove_identity(context, id, "phone", phone).await?;
    context
        .sql(
            "WITH done AS (UPDATE auth.users SET phone = $2, phone_change = '', phone_change_token = '', phone_confirmed_at = now(), \
             is_anonymous = false, updated_at = now() WHERE id = $1::uuid RETURNING id) \
             DELETE FROM auth.one_time_tokens WHERE user_id = $1::uuid AND token_type = 'phone_change_token'",
            &[Some(id.to_owned()), Some(phone.to_owned())],
        )
        .await
        .map(|_| ())
        .map_err(|error| AuthError::database("Database error updating user", &error))
}

/// `GET /user` : the user of the token, while its session lives. A program the user signed in to reads it too.
pub(super) async fn get_user(context: &Context, caller: &Caller) -> Result<Reply> {
    let (user, _) = signed_in(context, caller).await?;
    Ok(ok(&present(&user, false)))
}

/// The session of a token : the program it was given to, when it was, and what the user let it do.
#[derive(Debug, Clone, Default)]
pub(super) struct Session {
    /// The program (`oauth_client_id`).
    pub client: Option<String>,
    /// Its scopes, a space between two.
    pub scopes: String,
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
    let (user, session) = signed_in(context, caller).await?;
    if session.is_some_and(|session| session.client.is_some()) {
        return Err(super::oauth_server::not_for_programs());
    }
    Ok(user)
}

/// The id of the user of the caller's token.
///
/// # Errors
///
/// `bad_jwt` for a key of the project, which is nobody's token.
pub(super) fn user_id_of(caller: &Caller) -> Result<String> {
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
        Session { client: text(0), scopes: text(1).unwrap_or_default() }
    });
    // Somebody banned meanwhile still holds an access token.
    if user.get("_banned").and_then(Value::as_bool).unwrap_or(false) {
        return Err(AuthError::new(403, "user_banned", "User is banned"));
    }
    Ok((user, session))
}

/// `PUT /user` : the metadata, the password, the email or the phone of the caller.
pub(super) async fn update_user(
    context: &Context,
    settings: &Settings,
    caller: &Caller,
    body: &Map<String, Value>,
    query: &BTreeMap<String, String>,
    now: i64,
) -> Result<Reply> {
    let user = signed_in_user(context, caller).await?;
    let id = field(&user, "id").unwrap_or_default().to_owned();
    if let Some(Value::Object(data)) = body.get("data") {
        // Keys of `data` replace the ones of the metadata ; a key set to null goes.
        context
            .sql(
                "UPDATE auth.users SET raw_user_meta_data = jsonb_strip_nulls(coalesce(raw_user_meta_data, '{}'::jsonb) || $2::jsonb), \
                 updated_at = now() WHERE id = $1::uuid",
                &[Some(id.clone()), Some(Value::Object(data.clone()).to_string())],
            )
            .await
            .map_err(|error| AuthError::database("Error updating user", &error))?;
    }
    if let Some(password) = body.get("password").and_then(Value::as_str) {
        check_password(settings, password)?;
        if password_matches(password, field(&user, "_password")) {
            return Err(AuthError::new(
                422,
                "same_password",
                "New password should be different from the old password.",
            ));
        }
        let session = caller.claims.get("session_id").and_then(Value::as_str);
        set_password(context, &id, password, session).await?;
    }
    if let Some(email) = text(body, "email") {
        let email =
            email_of(email).ok_or_else(|| AuthError::validation("Unable to validate email address: invalid format"))?;
        if Some(email.as_str()) != field(&user, "email") {
            if raw_user_by_email(context, &email).await?.is_some() {
                return Err(AuthError::new(
                    422,
                    "email_exists",
                    "A user with this email address has already been registered",
                ));
            }
            send_email_change(context, settings, &user, &email, &redirect_of(settings, query, body), now).await?;
        }
    }
    if let Some(phone) = text(body, "phone") {
        let phone =
            phone_of(phone).ok_or_else(|| AuthError::validation("Invalid phone number format (E.164 required)"))?;
        if Some(phone.as_str()) != field(&user, "phone") {
            if raw_user_by_phone(context, &phone).await?.is_some() {
                return Err(AuthError::new(
                    422,
                    "phone_exists",
                    "A user with this phone number has already been registered",
                ));
            }
            if settings.sms_autoconfirm {
                take_phone(context, &id, &phone).await?;
            } else {
                send_phone_code(context, settings, &user, &phone, PhoneCode::Change, now).await?;
            }
        }
    }
    let updated =
        raw_user(context, &id).await?.ok_or_else(|| AuthError::new(404, "user_not_found", "User not found"))?;
    Ok(ok(&present(&updated, false)))
}

/// `GET /reauthenticate` : a code to the caller, which a change of password then needs.
pub(super) async fn reauthenticate(context: &Context, settings: &Settings, caller: &Caller, now: i64) -> Result<Reply> {
    let user = signed_in_user(context, caller).await?;
    if field(&user, "email").is_some() {
        mail_allowed(settings, &user, "_reauthentication_sent_at_epoch", now)?;
        send_code(context, settings, &user, MailKind::Reauthentication, &settings.site_url, REAUTHENTICATION, false)
            .await?;
    } else if let Some(phone) = field(&user, "phone") {
        let message_id = send_phone_code(context, settings, &user, phone, PhoneCode::Reauthentication, now).await?;
        return Ok(sent_reply(message_id));
    }
    Ok(ok(&json!({})))
}

/// Whether a code may go to somebody : who never confirmed their address signs up with it.
fn may_sign_up(settings: &Settings, may_create: bool, is_new: bool, confirmed: bool) -> Result<()> {
    if is_new && !may_create {
        return Err(AuthError::new(422, "otp_disabled", "Signups not allowed for otp"));
    }
    if !confirmed && !settings.signup {
        return Err(AuthError::new(422, "signup_disabled", "Signups not allowed for this instance"));
    }
    Ok(())
}

/// `POST /otp` : a code (and a link) by email, or a code by SMS ; a user is made when it is missing and `create_user`
/// says so.
pub(super) async fn otp(
    context: &Context,
    settings: &Settings,
    body: &Map<String, Value>,
    query: &BTreeMap<String, String>,
    now: i64,
) -> Result<Reply> {
    let may_create = body.get("create_user").and_then(Value::as_bool).unwrap_or(true);
    let data = match body.get("data") {
        Some(Value::Object(data)) => data.clone(),
        _ => Map::new(),
    };
    let redirect = settings.redirect(query.get("redirect_to").map(String::as_str));
    if let Some(email) = text(body, "email") {
        let email =
            email_of(email).ok_or_else(|| AuthError::validation("Unable to validate email address: invalid format"))?;
        let flow = EmailFlow::of(body)?;
        let existing = raw_user_by_email(context, &email).await?;
        let is_new = existing.is_none();
        let confirmed = |user: &Value| field(user, "email_confirmed_at").is_some();
        if let Some(user) = existing.as_ref().filter(|user| !confirmed(user)) {
            forget_unconfirmed_password(context, field(user, "id").unwrap_or_default()).await?;
        }
        // Somebody new, and somebody who never confirmed, sign up first. Where nobody has to confirm
        // (`enable_confirmations` off) they are confirmed at once, and get the magic link of everybody else.
        may_sign_up(settings, may_create, is_new, existing.as_ref().is_some_and(confirmed))?;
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
                read_back(context, &id).await?
            }
        };
        let sent = if !confirmed(&user) {
            // A user who never confirmed gets the confirmation : its code signs in too.
            send_confirmation(context, settings, &user, MailKind::Confirmation, &redirect, now, flow.as_ref()).await
        } else {
            send_recovery(context, settings, &user, MailKind::MagicLink, &redirect, now, flow.as_ref()).await
        };
        made_or_forgotten(context, settings, &user, is_new, sent).await?;
        return Ok(ok(&json!({})));
    }
    if let Some(phone) = text(body, "phone") {
        let phone =
            phone_of(phone).ok_or_else(|| AuthError::validation("Invalid phone number format (E.164 required)"))?;
        if !settings.phone() {
            return Err(AuthError::new(400, "phone_provider_disabled", "Unsupported phone provider"));
        }
        let existing = raw_user_by_phone(context, &phone).await?;
        let is_new = existing.is_none();
        let confirmed = |user: &Value| field(user, "phone_confirmed_at").is_some();
        may_sign_up(settings, may_create, is_new, existing.as_ref().is_some_and(confirmed))?;
        let user = match existing {
            Some(user) if confirmed(&user) || !settings.sms_autoconfirm => user,
            unconfirmed => {
                let id = match unconfirmed {
                    Some(user) => field(&user, "id").unwrap_or_default().to_owned(),
                    None => create(context, settings, signing_up("phone", &phone, data)).await?,
                };
                if settings.sms_autoconfirm {
                    confirm_phone(context, &id).await?;
                }
                read_back(context, &id).await?
            }
        };
        let sent = send_phone_code(context, settings, &user, &phone, PhoneCode::Confirmation, now).await;
        return Ok(sent_reply(made_or_forgotten(context, settings, &user, is_new, sent).await?));
    }
    Err(AuthError::validation("Only an email address or phone number should be provided"))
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
        return Err(AuthError::new(422, "validation_failed", why));
    }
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
    body: &Map<String, Value>,
    query: &BTreeMap<String, String>,
    now: i64,
) -> Result<Reply> {
    let email = text(body, "email")
        .and_then(email_of)
        .ok_or_else(|| AuthError::validation("Password recovery requires an email"))?;
    let redirect = settings.redirect(query.get("redirect_to").map(String::as_str));
    let flow = EmailFlow::of(body)?;
    if let Some(user) = raw_user_by_email(context, &email).await? {
        send_recovery(context, settings, &user, MailKind::Recovery, &redirect, now, flow.as_ref()).await?;
    }
    Ok(ok(&json!({})))
}

/// `POST /resend` : the confirmation of a sign-up, or of a change of email or phone, sent again.
pub(super) async fn resend(
    context: &Context,
    settings: &Settings,
    body: &Map<String, Value>,
    query: &BTreeMap<String, String>,
    now: i64,
) -> Result<Reply> {
    let kind = text(body, "type").unwrap_or_default();
    match kind {
        "signup" | "email_change" => {
            let email = text(body, "email")
                .and_then(email_of)
                .ok_or_else(|| AuthError::validation("Resend requires an email"))?;
            let redirect = settings.redirect(query.get("redirect_to").map(String::as_str));
            if let Some(user) = raw_user_by_email(context, &email).await? {
                // What is confirmed, or not being changed, gets nothing : the answer does not say so.
                if kind == "signup" && field(&user, "email_confirmed_at").is_none() {
                    send_confirmation(context, settings, &user, MailKind::Confirmation, &redirect, now, None).await?;
                } else if kind == "email_change"
                    && let Some(next) = field(&user, "new_email")
                {
                    send_email_change(context, settings, &user, next, &redirect, now).await?;
                }
            }
            Ok(ok(&json!({})))
        }
        "sms" | "phone_change" => {
            let phone = text(body, "phone")
                .and_then(phone_of)
                .ok_or_else(|| AuthError::validation("Resend requires a phone"))?;
            let Some(user) = raw_user_by_phone(context, &phone).await? else { return Ok(ok(&json!({}))) };
            let again = match (kind, field(&user, "new_phone")) {
                ("sms", _) if field(&user, "phone_confirmed_at").is_none() => {
                    Some((phone.as_str(), PhoneCode::Confirmation))
                }
                ("phone_change", Some(next)) => Some((next, PhoneCode::Change)),
                _ => None,
            };
            match again {
                Some((to, what)) => Ok(sent_reply(send_phone_code(context, settings, &user, to, what, now).await?)),
                None => Ok(ok(&json!({}))),
            }
        }
        _ => Err(AuthError::validation("Missing one of these types: signup, email_change, sms, phone_change")),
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
        assert_eq!(email_of("  Alice@Example.COM "), Some("alice@example.com".to_owned()));
        assert_eq!(email_of("nope"), None);
        assert_eq!(email_of("a@b"), None);
        assert_eq!(phone_of("+1 555 000 1111"), Some("15550001111".to_owned()));
        assert_eq!(phone_of(" 15550001111 "), Some("15550001111".to_owned()));
        assert_eq!(phone_of("12"), Some("12".to_owned()), "the shortest of E.164");
        for wrong in ["", "+", "1", "0155500011", "+1 (555) 000-1111", "abc", "1234567890123456"] {
            assert_eq!(phone_of(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn passwords_are_hashed_with_bcrypt_as_gotrue_hashes_them() {
        let hashed = hash_password("Sample-Passw0rd!").expect("hashed");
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
