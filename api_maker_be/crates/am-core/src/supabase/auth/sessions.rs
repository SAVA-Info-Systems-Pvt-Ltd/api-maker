//! Sessions : a sign-in makes a session (`auth.sessions`), the way it was made (`auth.mfa_amr_claims`) and a refresh
//! token (`auth.refresh_tokens`, rotated with reuse detection) ; its access token carries GoTrue's claims, passed
//! through the custom access token hook. `/token`, `/verify`, `/logout`, `/authorize`.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use super::audit::{self, Actor, Entry};
use super::hooks::{self, Name};
use super::mail::{self, Change};
use super::users::{self, NO_PROGRAM, field, present};
use super::{AuthError, Result, Settings, ok, params, with_headers};
use crate::supabase::keys::Caller;
use crate::supabase::{Asked, Context, Reply};

/// A refresh token as GoTrue makes them : 12 letters and digits in small letters.
pub(super) fn refresh_token() -> String {
    const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let mut bytes = [0_u8; 12];
    let _ = getrandom::fill(&mut bytes);
    bytes.iter().map(|byte| char::from(LETTERS[usize::from(*byte) % LETTERS.len()])).collect()
}

/// What a session is : its level, how it was made, and the program it was given to (`[auth.oauth_server]`).
#[derive(Debug, Clone)]
struct SessionState {
    aal: String,
    /// How it was made, the last one first : the method, when, and the provider of a single sign-on.
    amr: Vec<(String, i64, Option<String>)>,
    client: Option<String>,
    scopes: Option<String>,
}

/// A sign-in : whose, and how it was made.
#[derive(Debug, Clone)]
struct SignIn<'a> {
    user_id: &'a str,
    /// GoTrue's name of the method.
    method: &'a str,
    /// The factor it was made with.
    factor: Option<&'a str>,
    /// Of a sign-in with a password : what is weak in it, when something is.
    weak_password: Option<Value>,
    /// The hash the password was checked against : a password which was changed meanwhile signs nobody in.
    verified: Option<&'a str>,
    /// The program it is for, and the scopes the user gave it.
    program: Option<(&'a str, &'a str)>,
    /// Whether the user signed up with it.
    signed_up: SignedUp,
    /// When its session ends whatever happens (`not_after`), in seconds : a provider of SSO says so.
    ends: Option<i64>,
    /// What is noted of it, once there is a session.
    noted: Option<Entry>,
}

impl<'a> SignIn<'a> {
    /// The one of a user by a method, nothing else said of it.
    const fn by(user_id: &'a str, method: &'a str) -> Self {
        Self {
            user_id,
            method,
            factor: None,
            weak_password: None,
            verified: None,
            program: None,
            signed_up: SignedUp::Before,
            ends: None,
            noted: None,
        }
    }
}

/// Whether a sign-in is the end of a sign-up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SignedUp {
    /// The user was there and confirmed.
    Before,
    /// This request made the user.
    Made,
    /// The user was there, and nobody had confirmed them.
    Found,
}

/// The level and the methods of a session.
async fn state_of(context: &Context, session_id: &str) -> Result<SessionState> {
    let sql = format!(
        "SELECT held.state FROM {NO_PROGRAM}, LATERAL (SELECT json_build_object('aal', coalesce(s.aal::text, 'aal1'), \
         'amr', (SELECT coalesce(json_agg(json_build_array(c.authentication_method, \
         floor(extract(epoch from c.updated_at))::bigint, CASE WHEN c.authentication_method = 'sso/saml' THEN \
         (SELECT substr(min(i.provider), 5) FROM auth.identities i WHERE i.user_id = s.user_id AND i.provider LIKE 'sso:%') END) \
         ORDER BY floor(extract(epoch from c.updated_at)) DESC, c.created_at), '[]') \
         FROM auth.mfa_amr_claims c WHERE c.session_id = s.id), \
         'client', oauth_client_id::text, 'scopes', scopes::text)::text AS state \
         FROM auth.sessions s WHERE s.id = $1::uuid) AS held"
    );
    let found = context
        .read_json(&sql, &[Some(session_id.to_owned())])
        .await
        .map_err(|error| AuthError::database("Database error finding session", &error))?
        .ok_or_else(|| {
            AuthError::new(403, "session_not_found", "Session from session_id claim in JWT does not exist")
        })?;
    let amr = found
        .get("amr")
        .and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter_map(|entry| {
                    let provider = entry.get(2).and_then(Value::as_str).map(str::to_owned);
                    Some((entry.get(0)?.as_str()?.to_owned(), entry.get(1)?.as_i64()?, provider))
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(SessionState {
        aal: found.get("aal").and_then(Value::as_str).unwrap_or("aal1").to_owned(),
        amr,
        client: field(&found, "client").map(str::to_owned),
        scopes: field(&found, "scopes").map(str::to_owned),
    })
}

/// The access token of a user in a session : GoTrue's claims, through the custom access token hook.
async fn access_token(
    context: &Context,
    settings: &Settings,
    user: &Value,
    session_id: &str,
    state: &SessionState,
    method: &str,
    now: i64,
) -> Result<(String, i64)> {
    let expires_at = now + settings.jwt_expiry;
    let mut claims = Map::new();
    claims.insert("iss".to_owned(), json!(settings.token_issuer));
    claims.insert("sub".to_owned(), json!(field(user, "id").unwrap_or_default()));
    claims.insert("aud".to_owned(), json!(user.get("aud").and_then(Value::as_str).unwrap_or("authenticated")));
    claims.insert("exp".to_owned(), json!(expires_at));
    claims.insert("iat".to_owned(), json!(now));
    claims.insert("email".to_owned(), json!(user.get("email").and_then(Value::as_str).unwrap_or_default()));
    claims.insert("phone".to_owned(), json!(user.get("phone").and_then(Value::as_str).unwrap_or_default()));
    for name in ["app_metadata", "user_metadata"] {
        let mut metadata = user.get(name).cloned().unwrap_or_else(|| json!({}));
        metadata.sort_all_objects();
        claims.insert(name.to_owned(), metadata);
    }
    claims.insert(
        "role".to_owned(),
        json!(user.get("role").and_then(Value::as_str).filter(|role| !role.is_empty()).unwrap_or("authenticated")),
    );
    claims.insert("aal".to_owned(), json!(state.aal));
    let amr: Vec<Value> = state
        .amr
        .iter()
        .map(|(method, timestamp, provider)| match provider {
            Some(provider) => json!({ "method": method, "timestamp": timestamp, "provider": provider }),
            None => json!({ "method": method, "timestamp": timestamp }),
        })
        .collect();
    claims.insert("amr".to_owned(), Value::Array(amr));
    claims.insert("session_id".to_owned(), json!(session_id));
    claims.insert("is_anonymous".to_owned(), json!(user.get("is_anonymous").and_then(Value::as_bool).unwrap_or(false)));
    for (name, value) in [("client_id", &state.client), ("scope", &state.scopes)] {
        if let Some(value) = value {
            claims.insert(name.to_owned(), json!(value));
        }
    }
    let claims = hooks::claims(context, settings, field(user, "id").unwrap_or_default(), claims, method).await?;
    let token = context.keys.signing.sign(&claims).map_err(|error| AuthError::unexpected(error.to_string()))?;
    Ok((token, expires_at))
}

/// The answer of a sign-in : the tokens, the user, and the headers GoTrue adds.
#[allow(clippy::too_many_arguments, reason = "the parts of GoTrue's answer, each named where it is called")]
fn session_reply(
    access: &str,
    expires_at: i64,
    expires_in: i64,
    refresh: &str,
    user: &Value,
    session_id: &str,
    weak_password: Option<Value>,
    reused: Option<bool>,
) -> Reply {
    let mut body = Map::new();
    body.insert("access_token".to_owned(), json!(access));
    body.insert("token_type".to_owned(), json!("bearer"));
    body.insert("expires_in".to_owned(), json!(expires_in));
    body.insert("expires_at".to_owned(), json!(expires_at));
    body.insert("refresh_token".to_owned(), json!(refresh));
    body.insert("user".to_owned(), present(user, false));
    if let Some(weak) = weak_password {
        body.insert("weak_password".to_owned(), weak);
    }
    let mut headers = vec![("sb-auth-refresh-token-prefix", refresh.chars().take(5).collect::<String>())];
    if let Some(reused) = reused {
        headers.push(("sb-auth-refresh-token-reuse", reused.to_string()));
    }
    headers.push(("sb-auth-session-id", session_id.to_owned()));
    headers.push(("sb-auth-user-id", field(user, "id").unwrap_or_default().to_owned()));
    with_headers(ok(&Value::Object(body)), &headers)
}

/// Signs a user in : a new session made by `method`, its refresh token, the time of the sign-in ; the answer GoTrue
/// gives a sign-in.
///
/// # Errors
///
/// When the database refused it, or the hook did.
pub async fn issue(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    user_id: &str,
    method: &str,
    factor: Option<&str>,
    now: i64,
) -> Result<Reply> {
    issue_with(context, settings, asked, SignIn { factor, ..SignIn::by(user_id, method) }, now).await
}

/// [`issue`] which is noted : `about` is what the log says of it.
///
/// # Errors
///
/// As [`issue`].
pub(super) async fn issue_noted(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    user_id: &str,
    method: &str,
    noted: Entry,
    now: i64,
) -> Result<Reply> {
    let sign_in = SignIn { noted: Some(noted), ..SignIn::by(user_id, method) };
    issue_with(context, settings, asked, sign_in, now).await
}

/// [`issue`] of a session which ends at a time (`ends`, in seconds), however often it is renewed.
///
/// # Errors
///
/// As [`issue`].
pub(super) async fn issue_until(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    user_id: &str,
    method: &str,
    ends: Option<i64>,
    now: i64,
) -> Result<Reply> {
    issue_with(context, settings, asked, SignIn { ends, ..SignIn::by(user_id, method) }, now).await
}

/// [`issue`] for somebody who signed up with a password, where nobody confirms an address : `made` with this request, or
/// there before it, by an admin or with a code which was never used.
///
/// # Errors
///
/// As [`issue`].
pub(super) async fn issue_to_new(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    user_id: &str,
    made: bool,
    noted: Entry,
    now: i64,
) -> Result<Reply> {
    let signed_up = if made { SignedUp::Made } else { SignedUp::Found };
    let sign_in = SignIn { signed_up, noted: Some(noted), ..SignIn::by(user_id, "password") };
    issue_with(context, settings, asked, sign_in, now).await
}

/// [`issue`] for a program a user signs in to (`[auth.oauth_server]`) : the session is its own, with its scopes.
///
/// # Errors
///
/// As [`issue`].
#[expect(clippy::too_many_arguments, reason = "the parts of a sign-in")]
pub(super) async fn issue_to_program(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    user_id: &str,
    method: &str,
    client_id: &str,
    scopes: &str,
    now: i64,
) -> Result<Reply> {
    let sign_in = SignIn { program: Some((client_id, scopes)), ..SignIn::by(user_id, method) };
    issue_with(context, settings, asked, sign_in, now).await
}

/// The answer of a sign-up is the user as GoTrue wrote it : without `confirmed_at` (a column the database makes), and for
/// somebody it made with the metadata of the user as the data of their identity, which are one and the same until they
/// are read again.
fn as_signed_up(user: &mut Value, signed_up: SignedUp) {
    if signed_up == SignedUp::Made {
        let metadata = user["user_metadata"].clone();
        if let Some(identity) = user["identities"].get_mut(0) {
            identity["identity_data"] = metadata;
        }
    }
    if let Some(user) = user.as_object_mut() {
        user.shift_remove("confirmed_at");
    }
}

async fn issue_with(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    SignIn { user_id, method, factor, weak_password, verified, program, signed_up, ends, noted }: SignIn<'_>,
    now: i64,
) -> Result<Reply> {
    let session_id = uuid::Uuid::new_v4().to_string();
    let refresh = refresh_token();
    let user_agent = asked.header("user-agent").unwrap_or_default().to_owned();
    let ip = super::ip_of(asked);
    // The columns of the program are named for a program only : a database of an older Supabase has none.
    let (columns, places) = if program.is_some() {
        (", oauth_client_id, scopes", ", $9::uuid, $10::text")
    } else if ends.is_some() {
        (", not_after", ", to_timestamp($9::double precision)")
    } else {
        ("", "")
    };
    // The row of the user is held with the hash the password was checked against : a change of the password is before this
    // sign-in, which is refused then, or after it, and ends the new session.
    let (held, from) = if verified.is_some() {
        (
            "person AS (SELECT id FROM auth.users WHERE id = $2::uuid AND encrypted_password = $9::text FOR UPDATE), ",
            " FROM person",
        )
    } else {
        ("", "")
    };
    let sql = format!(
        "WITH {held}session AS (\
        INSERT INTO auth.sessions (id, user_id, created_at, updated_at, factor_id, aal, user_agent, ip{columns}) \
        SELECT $1::uuid, $2::uuid, now(), now(), $3::uuid, 'aal1', $4::text, $5::inet{places}{from} RETURNING id), \
      claim AS (INSERT INTO auth.mfa_amr_claims (id, session_id, created_at, updated_at, authentication_method) \
        SELECT gen_random_uuid(), id, now(), now(), $6::text FROM session RETURNING id), \
      token AS (INSERT INTO auth.refresh_tokens (instance_id, token, user_id, revoked, created_at, updated_at, parent, session_id) \
        SELECT $7::uuid, $8::text, $2::text, false, now(), now(), NULL, id FROM session RETURNING id), \
      signed AS (UPDATE auth.users SET last_sign_in_at = now(), updated_at = now() WHERE id = $2::uuid \
        AND EXISTS (SELECT 1 FROM session) RETURNING id) SELECT (SELECT count(*) FROM session)::text"
    );
    let mut values = vec![
        Some(session_id.clone()),
        Some(user_id.to_owned()),
        factor.map(str::to_owned),
        Some(user_agent),
        Some(ip),
        Some(method.to_owned()),
        Some(users::INSTANCE.to_owned()),
        Some(refresh.clone()),
    ];
    if let Some((client_id, scopes)) = program {
        values.extend([Some(client_id.to_owned()), Some(scopes.to_owned())]);
    }
    values.extend(ends.map(|ends| Some(ends.to_string())));
    values.extend(verified.map(|hash| Some(hash.to_owned())));
    let made = context
        .sql_kept(&sql, &values)
        .await
        .map_err(|error| AuthError::database("Database error granting user", &error))?;
    if made.rows.first().and_then(|row| row.first()).and_then(Option::as_deref) == Some("0") {
        return Err(wrong_login());
    }
    let mut user = users::raw_user(context, user_id)
        .await?
        .ok_or_else(|| AuthError::new(404, "user_not_found", "User not found"))?;
    if signed_up != SignedUp::Before {
        as_signed_up(&mut user, signed_up);
    }
    let state = state_of(context, &session_id).await?;
    match access_token(context, settings, &user, &session_id, &state, method, now).await {
        Ok((access, expires_at)) => {
            audit::note(context, settings, noted.as_slice()).await;
            let (expires_in, reused) = (settings.jwt_expiry, None);
            Ok(session_reply(&access, expires_at, expires_in, &refresh, &user, &session_id, weak_password, reused))
        }
        Err(refused) => {
            // Nobody was given the session.
            let gone = context.sql("DELETE FROM auth.sessions WHERE id = $1::uuid", &[Some(session_id)]).await;
            if let Err(error) = gone {
                tracing::debug!(%error, "the session of a sign-in which was refused stays");
            }
            Err(refused)
        }
    }
}

/// The access token of a session as a second factor will leave it : raised, by `method`, now.
///
/// # Errors
///
/// When the session went, or the hook of the claims refused it.
pub(super) async fn token_of_raised(
    context: &Context,
    settings: &Settings,
    user: &Value,
    session_id: &str,
    method: &str,
    now: i64,
) -> Result<(String, i64)> {
    let mut state = state_of(context, session_id).await?;
    "aal2".clone_into(&mut state.aal);
    state.amr.retain(|(had, ..)| had != method);
    // The latest first ; of one second, in the order they were made.
    state.amr.push((method.to_owned(), now, None));
    state.amr.sort_by_key(|(_, at, _)| std::cmp::Reverse(*at));
    access_token(context, settings, user, session_id, &state, method, now).await
}

/// The answer of a session a second factor raised.
///
/// # Errors
///
/// When the user went.
pub(super) async fn raised(
    context: &Context,
    settings: &Settings,
    user_id: &str,
    session_id: &str,
    refresh: &str,
    (access, expires_at): (String, i64),
) -> Result<Reply> {
    let user = users::raw_user(context, user_id)
        .await?
        .ok_or_else(|| AuthError::new(404, "user_not_found", "User not found"))?;
    Ok(session_reply(&access, expires_at, settings.jwt_expiry, refresh, &user, session_id, None, None))
}

/// `POST /token` : `grant_type` = `password`, `refresh_token`, `pkce` (`id_token` : [`super::external::id_token`]).
pub(super) async fn token(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    query: &BTreeMap<String, String>,
    now: i64,
) -> Result<Reply> {
    match query.get("grant_type").map(String::as_str) {
        Some("password") => password_grant(context, settings, asked, now).await,
        Some("refresh_token") => {
            let body = params::of(asked, &params::REFRESH_GRANT)?;
            let token = body.get("refresh_token").and_then(Value::as_str).unwrap_or_default();
            if !is_refresh_token(token) {
                return Err(AuthError::validation("Refresh token is not valid"));
            }
            refresh_grant(context, settings, asked, token, None, now).await
        }
        Some("pkce") => pkce_grant(context, settings, asked, now).await,
        Some("web3") => Err(AuthError::new(422, "web3_provider_disabled", "Web3 provider is disabled")),
        _ => Err(AuthError::new(400, "invalid_credentials", "unsupported_grant_type")),
    }
}

/// GoTrue's one answer for a wrong password and for an address nobody has.
fn wrong_login() -> AuthError {
    AuthError::new(400, "invalid_credentials", "Invalid login credentials")
}

async fn password_grant(context: &Context, settings: &Settings, asked: &Asked, now: i64) -> Result<Reply> {
    let body = params::of(asked, &params::PASSWORD_GRANT)?;
    let given = |name: &str| body.get(name).and_then(Value::as_str).filter(|value| !value.is_empty());
    let password = given("password").unwrap_or_default();
    let by_email = given("email").is_some();
    let user = match (given("email"), given("phone")) {
        (Some(_), Some(_)) => {
            let said = "Only an email address or phone number should be provided on login.";
            return Err(AuthError::validation(said));
        }
        (Some(email), None) => {
            if !settings.email {
                return Err(AuthError::new(422, "email_provider_disabled", "Email logins are disabled"));
            }
            users::raw_user_by_email(context, &email.to_lowercase()).await?
        }
        (None, Some(phone)) => {
            if !settings.phone() {
                return Err(AuthError::new(422, "phone_provider_disabled", "Phone logins are disabled"));
            }
            match users::phone_of(phone) {
                Some(phone) => users::raw_user_by_phone(context, &phone).await?,
                None => None,
            }
        }
        (None, None) => return Err(AuthError::validation("missing email or phone")),
    };
    let Some(user) = user else { return Err(wrong_login()) };
    let Some(hash) = field(&user, "_password") else { return Err(wrong_login()) };
    if is_banned(&user) {
        return Err(AuthError::new(400, "user_banned", "User is banned"));
    }
    let valid = users::password_matches(password, Some(hash));
    // A password which the rules of today would not take still signs in : the app is told, and can ask for a better one.
    let weak = match users::check_password(settings, password) {
        Err(weak) if valid && weak.code == "weak_password" => {
            json!({ "message": weak.message, "reasons": weak.reasons })
        }
        _ => Value::Null,
    };
    let id = field(&user, "id").unwrap_or_default().to_owned();
    // The project's own rule of how often a password is tried (`password_verification_attempt`).
    let about = || {
        let mut about = Map::new();
        about.insert("user_id".to_owned(), json!(id));
        about.insert("valid".to_owned(), json!(valid));
        about
    };
    if let Some(rejected) = hooks::attempt(context, settings, Name::PasswordVerification, about).await? {
        if rejected.log_out {
            end_sessions(context, &id).await?;
        }
        return Err(AuthError::new(400, "invalid_credentials", rejected.message));
    }
    if !valid {
        return Err(wrong_login());
    }
    if by_email && field(&user, "email_confirmed_at").is_none() {
        return Err(AuthError::new(400, "email_not_confirmed", "Email not confirmed"));
    }
    if !by_email && field(&user, "phone_confirmed_at").is_none() {
        return Err(AuthError::new(400, "phone_not_confirmed", "Phone not confirmed"));
    }
    let provider = if by_email { "email" } else { "phone" };
    let noted = Some(Entry::of(&Actor::user(&user), audit::LOGIN, json!({ "provider": provider })));
    let sign_in = SignIn { weak_password: Some(weak), verified: Some(hash), noted, ..SignIn::by(&id, "password") };
    issue_with(context, settings, asked, sign_in, now).await
}

/// Whether a user is banned now.
pub(super) fn is_banned(user: &Value) -> bool {
    user.get("_banned").and_then(Value::as_bool).unwrap_or(false)
}

/// Every session of a user ends.
///
/// # Errors
///
/// When the database refused it.
pub(super) async fn end_sessions(context: &Context, user_id: &str) -> Result<()> {
    context
        .sql("DELETE FROM auth.sessions WHERE user_id = $1::uuid", &[Some(user_id.to_owned())])
        .await
        .map(|_| ())
        .map_err(|error| AuthError::database("Database error logging out", &error))
}

/// A refresh token as the database holds it.
#[derive(Debug)]
struct Held {
    session_id: String,
    user_id: String,
    revoked: bool,
    /// When it was made, or took its place by the next one.
    updated: f64,
    /// The token of the session which counts now, when it took the place of this one.
    next: Option<String>,
    /// The program its session was given to.
    client: Option<String>,
    /// When its session was made.
    session_made: f64,
    /// When its session was last renewed.
    session_renewed: f64,
    /// When its session ends whatever happens (`not_after`).
    session_ends: Option<f64>,
}

async fn held(context: &Context, token: &str) -> Result<Option<Held>> {
    let sql = format!(
        "SELECT held.token FROM {NO_PROGRAM}, LATERAL (SELECT json_build_object('revoked', coalesce(rt.revoked, false), \
         'user_id', rt.user_id, 'updated', extract(epoch from rt.updated_at), \
         'next', (SELECT CASE WHEN a.parent = rt.token THEN a.token END FROM auth.refresh_tokens a \
         WHERE a.session_id = rt.session_id AND NOT coalesce(a.revoked, false) ORDER BY a.id DESC LIMIT 1), \
         'session', s.id, 'client', oauth_client_id::text, 'made', extract(epoch from s.created_at), \
         'ends', extract(epoch from s.not_after), 'renewed', extract(epoch from coalesce(s.refreshed_at AT TIME ZONE 'UTC', \
         greatest(rt.updated_at, s.created_at))))::text AS token \
         FROM auth.refresh_tokens rt LEFT JOIN auth.sessions s ON s.id = rt.session_id WHERE rt.token = $1::text) AS held"
    );
    let found = context
        .read_json(&sql, &[Some(token.to_owned())])
        .await
        .map_err(|error| AuthError::database("Database error finding refresh token", &error))?;
    let text = |found: &Value, name: &str| found.get(name).and_then(Value::as_str).map(str::to_owned);
    let number = |found: &Value, name: &str| found.get(name).and_then(Value::as_f64);
    // A token whose session ended is none.
    Ok(found.and_then(|found| {
        Some(Held {
            session_id: text(&found, "session")?,
            user_id: text(&found, "user_id").unwrap_or_default(),
            revoked: found.get("revoked").and_then(Value::as_bool).unwrap_or(false),
            updated: number(&found, "updated").unwrap_or(0.0),
            next: text(&found, "next"),
            client: text(&found, "client"),
            session_made: number(&found, "made").unwrap_or(0.0),
            session_renewed: number(&found, "renewed").unwrap_or(0.0),
            session_ends: number(&found, "ends"),
        })
    }))
}

/// A session goes on only within the limits of the project (`[auth.sessions]`) : `timebox` from its first sign-in,
/// `inactivity_timeout` from the last time it was renewed.
fn may_go_on(settings: &Settings, held: &Held, now: i64) -> Result<()> {
    let now = now as f64;
    let expired = |said: &str| Err(AuthError::new(400, "session_expired", said));
    if held.session_ends.is_some_and(|ends| now > ends)
        || settings.session_timebox.is_some_and(|most| now > held.session_made + most)
    {
        return expired("Invalid Refresh Token: Session Expired");
    }
    if settings.session_inactivity.is_some_and(|most| now > held.session_renewed + most) {
        return expired("Invalid Refresh Token: Session Expired (Inactivity)");
    }
    Ok(())
}

/// What a token which was used before gives. The one which took its place, when that one was never used itself : the app did
/// not get the answer which held it, or two of its requests came at once. Else nothing within the reuse interval, so that a
/// new one is made, and after it somebody else may have it : every token of the session is revoked.
async fn used_again(context: &Context, settings: &Settings, held: &Held, now: i64) -> Result<Option<String>> {
    if held.next.is_some() {
        return Ok(held.next.clone());
    }
    if now as f64 <= held.updated + settings.reuse_interval as f64 {
        return Ok(None);
    }
    if settings.rotation {
        let sql = "UPDATE auth.refresh_tokens SET revoked = true, updated_at = now() \
                   WHERE session_id = $1::uuid AND NOT coalesce(revoked, false)";
        context
            .sql(sql, &[Some(held.session_id.clone())])
            .await
            .map_err(|error| AuthError::database("Database error revoking refresh tokens", &error))?;
    }
    Err(AuthError::new(400, "refresh_token_already_used", "Invalid Refresh Token: Already Used"))
}

/// Whether a text is written as a refresh token is : twelve letters and digits, or the longer ones of GoTrue (their
/// version, session, counter, signature and checksum in base64).
fn is_refresh_token(text: &str) -> bool {
    use base64::Engine as _;
    use sha2::Digest as _;
    if text.len() <= 12 {
        return text.len() == 12 && text.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit());
    }
    let Ok(bytes) = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(text) else { return false };
    bytes.len() >= 1 + 16 + 1 + 16 + 4 && bytes[0] == 0 && {
        let (said, checksum) = bytes.split_at(bytes.len() - 4);
        sha2::Sha256::digest(said)[..4] == *checksum
    }
}

/// A new access token for a refresh token. `program` : the one which asks, at `/oauth/token`.
pub(super) async fn refresh_grant(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    token: &str,
    program: Option<&str>,
    now: i64,
) -> Result<Reply> {
    let not_found = || AuthError::new(400, "refresh_token_not_found", "Invalid Refresh Token: Refresh Token Not Found");
    let found = held(context, token).await?.ok_or_else(not_found)?;
    // The tokens of a program are renewed by it alone, and it renews no others.
    let refused = match (&found.client, program) {
        (Some(_), None) => Some("Client authentication required for OAuth session"),
        (Some(of), Some(program)) if of != program => Some("Client does not match the session's OAuth client"),
        (None, Some(_)) => Some("Client authentication not allowed for non-OAuth session"),
        _ => None,
    };
    let user = users::raw_user(context, &found.user_id).await?.ok_or_else(not_found)?;
    if is_banned(&user) {
        return Err(AuthError::new(400, "user_banned", "Invalid Refresh Token: User Banned"));
    }
    may_go_on(settings, &found, now)?;
    if let Some(why) = refused {
        return Err(AuthError::oauth("invalid_client", why));
    }
    let given_again = if found.revoked { used_again(context, settings, &found, now).await? } else { None };
    // The access token first : while the hook of the claims refuses or does not answer, the refresh token of the
    // person stays the one they have, and their session goes on once it answers.
    let session_id = found.session_id.as_str();
    let state = state_of(context, session_id).await?;
    let (access, expires_at) = access_token(context, settings, &user, session_id, &state, "token_refresh", now).await?;
    let (refresh, revoked) = match given_again {
        Some(next) => {
            renewed(context, asked, session_id).await?;
            (next, false)
        }
        None => match rotated(context, asked, token, &found).await? {
            Some(next) => (next, true),
            // Another request with the same token was faster : its token is the one which took the place.
            None => {
                let found = held(context, token).await?.ok_or_else(not_found)?;
                let next = used_again(context, settings, &found, now).await?.ok_or_else(|| {
                    let said = "Too many concurrent token refresh requests on the same session or refresh token";
                    AuthError::new(409, "conflict", said)
                })?;
                (next, false)
            }
        },
    };
    let actor = Actor::user(&user);
    let of = |action| Entry::of(&actor, action, Value::Null);
    let noted = [of(audit::TOKEN_REFRESHED), of(audit::TOKEN_REVOKED)];
    audit::note(context, settings, if revoked { &noted } else { &noted[..1] }).await;
    Ok(session_reply(&access, expires_at, settings.jwt_expiry, &refresh, &user, session_id, None, Some(false)))
}

/// Notes that a session was renewed, and from where.
async fn renewed(context: &Context, asked: &Asked, session_id: &str) -> Result<()> {
    let sql = "UPDATE auth.sessions SET refreshed_at = now() AT TIME ZONE 'UTC', updated_at = now(), user_agent = $2::text, \
               ip = $3::inet WHERE id = $1::uuid";
    let agent = asked.header("user-agent").filter(|agent| !agent.is_empty()).map(str::to_owned);
    context
        .sql(sql, &[Some(session_id.to_owned()), agent, Some(super::ip_of(asked))])
        .await
        .map(|_| ())
        .map_err(|error| AuthError::database("failed to update session information", &error))
}

/// A new refresh token in the place of one, which is revoked. `None` when another request took its place meanwhile : what
/// `held` read of it is not true any more.
async fn rotated(context: &Context, asked: &Asked, token: &str, held: &Held) -> Result<Option<String>> {
    let next = refresh_token();
    let agent = asked.header("user-agent").filter(|agent| !agent.is_empty()).map(str::to_owned);
    let made = context
        .sql_json(
            "WITH revoked AS (UPDATE auth.refresh_tokens SET revoked = true, updated_at = now() \
               WHERE token = $1::text AND coalesce(revoked, false) = $6::boolean RETURNING id), \
             made AS (INSERT INTO auth.refresh_tokens (instance_id, token, user_id, revoked, created_at, updated_at, parent, session_id) \
               SELECT $2::uuid, $3::text, $4::text, false, now(), now(), $1::text, $5::uuid FROM revoked RETURNING id), \
             touched AS (UPDATE auth.sessions SET refreshed_at = now() AT TIME ZONE 'UTC', updated_at = now(), user_agent = $7::text, \
               ip = $8::inet WHERE id = $5::uuid AND EXISTS (SELECT 1 FROM revoked) RETURNING id) \
             SELECT (SELECT count(*) FROM made)::text",
            &[
                Some(token.to_owned()),
                Some(users::INSTANCE.to_owned()),
                Some(next.clone()),
                Some(held.user_id.clone()),
                Some(held.session_id.clone()),
                Some(held.revoked.to_string()),
                agent,
                Some(super::ip_of(asked)),
            ],
        )
        .await
        .map_err(|error| AuthError::database("Database error granting user", &error))?;
    Ok((made.and_then(|made| made.as_i64()) == Some(1)).then_some(next))
}

async fn pkce_grant(context: &Context, settings: &Settings, asked: &Asked, now: i64) -> Result<Reply> {
    let body = params::of(asked, &params::PKCE_GRANT)?;
    let given = |name: &str| body.get(name).and_then(Value::as_str).filter(|value| !value.is_empty());
    let (Some(code), Some(verifier)) = (given("auth_code"), given("code_verifier")) else {
        let said = "invalid request: both auth code and code verifier should be non-empty";
        return Err(AuthError::validation(said));
    };
    // As GoTrue : the flow is found, then checked ; it goes once its code gave a session. A wrong verifier leaves it,
    // so the right one still works.
    let flow = context
        .sql_json(
            "SELECT json_build_object('user_id', user_id, 'provider_type', provider_type, \
             'challenge', code_challenge, 'method', code_challenge_method, 'authentication_method', authentication_method, \
             'provider_token', provider_access_token, 'provider_refresh_token', provider_refresh_token, \
             'age', extract(epoch from now() - created_at))::text FROM auth.flow_state WHERE auth_code = $1::text",
            &[Some(code.to_owned())],
        )
        .await
        .map_err(|error| AuthError::database("Database error finding flow state", &error))?
        .ok_or_else(|| AuthError::new(404, "flow_state_not_found", "invalid flow state, no valid flow state found"))?;
    let user_id = flow.get("user_id").and_then(Value::as_str).unwrap_or_default().to_owned();
    if user_id.is_empty() {
        // A flow whose provider never sent the browser back : nobody signed in with it.
        return Err(AuthError::new(404, "flow_state_not_found", "invalid flow state, no valid flow state found"));
    }
    if flow.get("age").and_then(Value::as_f64).unwrap_or(f64::MAX) > 300.0 {
        return Err(AuthError::new(422, "flow_state_expired", "invalid flow state, flow state has expired"));
    }
    let challenge = flow.get("challenge").and_then(Value::as_str).unwrap_or_default();
    let computed = match flow.get("method").and_then(Value::as_str) {
        Some("plain") => verifier.to_owned(),
        _ => {
            use base64::Engine as _;
            use sha2::Digest as _;
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(sha2::Sha256::digest(verifier.as_bytes()))
        }
    };
    if computed != challenge {
        return Err(AuthError::new(
            400,
            "bad_code_verifier",
            "code challenge does not match previously saved code verifier",
        ));
    }
    // Its code is good once : of two requests at once, one takes it.
    let taken = context
        .sql("DELETE FROM auth.flow_state WHERE auth_code = $1::text RETURNING id::text", &[Some(code.to_owned())])
        .await
        .map_err(|error| AuthError::database("Database error deleting flow state", &error))?;
    if taken.rows.is_empty() {
        return Err(AuthError::new(404, "flow_state_not_found", "invalid flow state, no valid flow state found"));
    }
    let method = flow.get("authentication_method").and_then(Value::as_str).unwrap_or("otp").to_owned();
    let user = users::raw_user(context, &user_id).await?.unwrap_or_default();
    let noted = Entry::of(&Actor::user(&user), audit::LOGIN, json!({ "provider_type": flow["provider_type"] }));
    let signed = issue_noted(context, settings, asked, &user_id, &method, noted, now).await?;
    let token =
        |name: &str| flow.get(name).and_then(Value::as_str).filter(|token| !token.is_empty()).map(str::to_owned);
    Ok(with_provider_tokens(signed, token("provider_token"), token("provider_refresh_token")))
}

/// A sign-in answered with the tokens of the provider it came through (`provider_token`, `provider_refresh_token`),
/// after the user, as GoTrue answers them.
#[must_use]
pub fn with_provider_tokens(mut signed: Reply, access: Option<String>, refresh: Option<String>) -> Reply {
    if access.is_none() && refresh.is_none() {
        return signed;
    }
    let Ok(Value::Object(body)) = serde_json::from_slice::<Value>(&signed.body) else { return signed };
    let mut out = Map::new();
    let mut pending = vec![("provider_token", access), ("provider_refresh_token", refresh)];
    for (name, value) in body {
        let after_user = name == "user";
        out.insert(name, value);
        if after_user {
            for (key, token) in pending.drain(..) {
                if let Some(token) = token {
                    out.insert(key.to_owned(), Value::String(token));
                }
            }
        }
    }
    signed.body = bytes::Bytes::from(Value::Object(out).to_string());
    signed
}

/// Whether a session was made by a code or a link which recovers an account (`IsRecovery`).
pub(super) async fn is_recovery(context: &Context, session_id: &str) -> Result<bool> {
    if session_id.is_empty() {
        return Ok(false);
    }
    let sql = "SELECT 1 FROM auth.mfa_amr_claims WHERE session_id = $1::uuid \
               AND authentication_method IN ('otp', 'magiclink', 'recovery') LIMIT 1";
    context
        .sql(sql, &[Some(session_id.to_owned())])
        .await
        .map(|found| !found.rows.is_empty())
        .map_err(|error| AuthError::database("Database error finding session", &error))
}

/// What a code of a mail or an SMS is for, and the columns of the user which hold it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Purpose {
    /// A sign-up or an invite : the confirmation code.
    Confirmation,
    /// A magic link or a recovery : the recovery code.
    Recovery,
    /// A change of email.
    EmailChange,
    /// A phone number's code.
    Sms,
    /// A change of phone.
    PhoneChange,
}

impl Purpose {
    /// The columns of the user which hold its code : each one's name is the kind of its one-time token too.
    const fn columns(self) -> &'static [&'static str] {
        match self {
            Self::Confirmation | Self::Sms => &["confirmation_token"],
            Self::Recovery => &["recovery_token"],
            Self::EmailChange => &["email_change_token_new", "email_change_token_current"],
            Self::PhoneChange => &["phone_change_token"],
        }
    }

    /// When its code was sent, in a raw user, and for how long it is good.
    fn sent(self, settings: &Settings) -> (&'static str, i64) {
        match self {
            Self::Confirmation => ("_confirmation_sent_at_epoch", settings.otp_expiry),
            Self::Recovery => ("_recovery_sent_at_epoch", settings.otp_expiry),
            Self::EmailChange => ("_email_change_sent_at_epoch", settings.otp_expiry),
            Self::Sms => ("_confirmation_sent_at_epoch", settings.sms_otp_expiry),
            Self::PhoneChange => ("_phone_change_sent_at_epoch", settings.sms_otp_expiry),
        }
    }

    /// Whether the time of its code is over.
    fn is_over(self, settings: &Settings, user: &Value, now: i64) -> bool {
        let (sent, expiry) = self.sent(settings);
        user.get(sent).and_then(Value::as_f64).is_none_or(|sent| now as f64 > sent + expiry as f64)
    }
}

/// What the `type` of a code is for.
fn purposes_of(kind: &str) -> Option<&'static [Purpose]> {
    Some(match kind {
        "signup" | "invite" => &[Purpose::Confirmation],
        "magiclink" | "recovery" => &[Purpose::Recovery],
        "email" => &[Purpose::Confirmation, Purpose::Recovery],
        "email_change" => &[Purpose::EmailChange],
        "sms" => &[Purpose::Sms],
        "phone_change" => &[Purpose::PhoneChange],
        _ => return None,
    })
}

/// The expired or wrong code.
fn otp_expired() -> AuthError {
    AuthError::new(403, "otp_expired", "Token has expired or is invalid")
}

/// Somebody the project shut out.
fn banned() -> AuthError {
    AuthError::new(403, "user_banned", "User is banned")
}

/// What a code or a link proved : whose it is, what it is for, and the column which holds it.
struct Proved {
    user: Value,
    purpose: Purpose,
    column: &'static str,
}

/// Checks a code of a user.
fn matched(settings: &Settings, user: Value, purposes: &[Purpose], hash: &str, now: i64) -> Result<Proved> {
    // The code of a mail of a flow of PKCE is kept with GoTrue's prefix : the code itself matches it too.
    let in_flow = format!("{}{hash}", users::PKCE_PREFIX);
    let found = purposes.iter().find_map(|purpose| {
        let column = purpose.columns().iter().find(|column| {
            let kept = field(&user, &format!("_{column}")).unwrap_or_default();
            let same = |given: &str| am_crypto::hash::same_secret(kept.as_bytes(), given.as_bytes());
            !kept.is_empty() && (same(hash) || same(&in_flow))
        })?;
        (!purpose.is_over(settings, &user, now)).then_some((*purpose, *column))
    });
    let (purpose, column) = found.ok_or_else(otp_expired)?;
    Ok(Proved { user, purpose, column })
}

/// The user of the hash of a link (`token_hash`), and what it is for : as GoTrue, the links which count are the ones of
/// `auth.one_time_tokens`, so that each of them goes when one was used, and when the address of the user changed.
async fn of_link(context: &Context, settings: &Settings, kind: &str, hash: &str, now: i64) -> Result<Proved> {
    let purposes = purposes_of(kind)
        .filter(|purposes| !matches!(purposes[0], Purpose::Sms | Purpose::PhoneChange))
        .ok_or_else(|| AuthError::validation("Invalid email verification type"))?;
    let over = || AuthError::new(403, "otp_expired", "Email link is invalid or has expired");
    let columns =
        || purposes.iter().flat_map(|purpose| purpose.columns().iter().map(move |column| (*purpose, *column)));
    let kinds = columns().map(|(_, column)| format!("'{column}'")).collect::<Vec<_>>().join(", ");
    let sql = format!(
        "SELECT json_build_object('kind', t.token_type::text, 'user', {})::text FROM auth.one_time_tokens t \
         JOIN auth.users u ON u.id = t.user_id WHERE t.token_hash = $1::text AND t.token_type::text IN ({kinds}) LIMIT 1",
        users::user_json_sql()
    );
    let mut found = context
        .sql_json(&sql, &[Some(hash.to_owned())])
        .await
        .map_err(|error| AuthError::database("Database error finding user from email link", &error))?
        .ok_or_else(over)?;
    let user = found["user"].take();
    let (purpose, column) = columns().find(|(_, column)| found["kind"] == **column).ok_or_else(over)?;
    if is_banned(&user) {
        return Err(banned());
    }
    if purpose.is_over(settings, &user, now) {
        return Err(over());
    }
    Ok(Proved { user, purpose, column })
}

/// What a code did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Applied {
    /// The user is signed in.
    SignedIn,
    /// One of the two addresses of a change of email agreed : the other one has to, too.
    OneOfTwo,
}

/// What GoTrue says of the first of the two codes of a change of email.
const ONE_OF_TWO: &str = "Confirmation link accepted. Please proceed to confirm link sent to the other email";

/// Applies what a code proved.
async fn apply(context: &Context, settings: &Settings, proved: &Proved) -> Result<Applied> {
    let Proved { user, purpose, column } = proved;
    let id = field(user, "id").unwrap_or_default();
    let noted = |action, about| Entry::of(&Actor::user(user), action, about);
    let entry = match purpose {
        Purpose::Confirmation => {
            // Somebody who was invited has no password yet : one nobody knows, until they choose theirs.
            if field(user, "_password").is_none() && field(user, "invited_at").is_some() {
                let unknown = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
                users::set_password(context, id, &unknown, None).await?;
            }
            users::confirm_email(context, id).await?;
            Some(noted(audit::SIGNED_UP, json!({ "provider": "email" })))
        }
        Purpose::Recovery => {
            let is_new = field(user, "email_confirmed_at").is_none();
            if is_new {
                // The link proves the address. A password set before that may be of somebody who does not own it.
                users::forget_unconfirmed_password(context, id).await?;
                users::confirm(context, id).await?;
            }
            let sql = "WITH done AS (UPDATE auth.users SET recovery_token = '', updated_at = now() WHERE id = $1::uuid \
                       RETURNING id) DELETE FROM auth.one_time_tokens WHERE user_id = $1::uuid";
            context
                .sql(sql, &[Some(id.to_owned())])
                .await
                .map_err(|error| AuthError::database("Database error updating user", &error))?;
            Some(match is_new {
                true => noted(audit::SIGNED_UP, json!({ "provider": "email" })),
                false => noted(audit::LOGIN, Value::Null),
            })
        }
        Purpose::EmailChange => {
            let none_agreed = user.get("_email_change_confirm_status").and_then(Value::as_i64).unwrap_or(0) == 0;
            // (Where nobody confirms an address, one of the two is enough.)
            let both = settings.email_confirmations && settings.double_confirm;
            if both && none_agreed && field(user, "email").is_some() {
                // The code goes : the same one does not agree twice.
                let sql = format!(
                    "WITH done AS (UPDATE auth.users SET email_change_confirm_status = 1, {column} = '', updated_at = now() \
                     WHERE id = $1::uuid RETURNING id) \
                     DELETE FROM auth.one_time_tokens WHERE user_id = $1::uuid AND token_type = '{column}'"
                );
                context
                    .sql(&sql, &[Some(id.to_owned())])
                    .await
                    .map_err(|error| AuthError::database("Database error updating user", &error))?;
                return Ok(Applied::OneOfTwo);
            }
            take_email(context, settings, user, field(user, "new_email").unwrap_or_default()).await?;
            None
        }
        Purpose::Sms => {
            users::confirm_phone_by_code(context, id).await?;
            Some(noted(audit::SIGNED_UP, json!({ "provider": "phone" })))
        }
        Purpose::PhoneChange => {
            users::take_phone(context, settings, user, field(user, "new_phone").unwrap_or_default()).await?;
            None
        }
    };
    super::external::update_providers(context, id).await?;
    audit::note(context, settings, entry.as_slice()).await;
    Ok(Applied::SignedIn)
}

/// An email a user proved to be theirs, or which needs no proof, takes the place of the one they had : their identity and
/// their account name it, every link which waits for them goes, and a guest is one no more. The address they had is told.
pub(super) async fn take_email(context: &Context, settings: &Settings, user: &Value, email: &str) -> Result<()> {
    let id = field(user, "id").unwrap_or_default();
    users::prove_identity(context, id, "email", email).await?;
    let sql = "WITH done AS (UPDATE auth.users SET email = $2::text, email_change = '', email_change_token_new = '', \
               email_change_token_current = '', email_change_confirm_status = 0, is_anonymous = false, \
               confirmation_token = CASE WHEN email_confirmed_at IS NULL THEN '' ELSE confirmation_token END, \
               raw_user_meta_data = CASE WHEN email_confirmed_at IS NULL \
                 THEN coalesce(raw_user_meta_data, '{}'::jsonb) || '{\"email_verified\": true}'::jsonb ELSE raw_user_meta_data END, \
               email_confirmed_at = coalesce(email_confirmed_at, now()), updated_at = now() WHERE id = $1::uuid RETURNING id) \
               DELETE FROM auth.one_time_tokens WHERE user_id = $1::uuid";
    context
        .sql(sql, &[Some(id.to_owned()), Some(email.to_owned())])
        .await
        .map_err(|error| AuthError::database("Error confirm email", &error))?;
    audit::note(context, settings, &[Entry::of(&Actor::user(user), audit::MODIFIED, Value::Null)]).await;
    if let Some(old_email) = field(user, "email").filter(|old| *old != email && !email.is_empty()) {
        let change = Change { old_email, ..Change::default() };
        mail::notify(context, settings, mail::Kind::EmailChanged, id, change).await;
    }
    Ok(())
}

/// `POST /verify` : a code of a mail or an SMS (`email` or `phone` with `token`), or the hash of a link (`token_hash`).
pub(super) async fn verify(context: &Context, settings: &Settings, asked: &Asked, now: i64) -> Result<Reply> {
    let body = params::of(asked, &params::VERIFY)?;
    let given = |name: &str| body.get(name).and_then(Value::as_str).filter(|value| !value.is_empty());
    let kind = given("type").ok_or_else(|| AuthError::validation("Verify requires a verification type"))?;
    let proved = match (given("token"), given("token_hash")) {
        (Some(code), None) => match (given("email"), given("phone")) {
            (Some(email), None) => {
                let email = users::valid_email(email)
                    .map_err(|_| AuthError::new(422, "validation_failed", "Invalid email format"))?;
                of_code(context, settings, kind, code, (&email, ""), now).await?
            }
            (None, Some(phone)) => {
                of_code(context, settings, kind, code, ("", &users::valid_phone(phone)?), now).await?
            }
            _ => {
                let said = "Only an email address or phone number should be provided on verify";
                return Err(AuthError::validation(said));
            }
        },
        (None, Some(hash)) => {
            if ["email", "phone", "redirect_to"].into_iter().any(|name| given(name).is_some()) {
                return Err(AuthError::validation("Only the token_hash and type should be provided"));
            }
            of_link(context, settings, kind, hash, now).await?
        }
        _ => return Err(AuthError::validation("Verify requires either a token or a token hash")),
    };
    match apply(context, settings, &proved).await? {
        Applied::SignedIn => {
            issue(context, settings, asked, field(&proved.user, "id").unwrap_or_default(), "otp", None, now).await
        }
        Applied::OneOfTwo => Ok(ok(&json!({ "code": "200", "msg": ONE_OF_TWO }))),
    }
}

/// The user of a code which was typed in, with the email or the phone it was sent to.
async fn of_code(
    context: &Context,
    settings: &Settings,
    kind: &str,
    code: &str,
    (email, phone): (&str, &str),
    now: i64,
) -> Result<Proved> {
    let hash = users::token_hash(if phone.is_empty() { email } else { phone }, code);
    let user = match kind {
        "phone_change" => users::raw_user_by_phone_change(context, phone).await?,
        "sms" => users::raw_user_by_phone(context, phone).await?,
        // Either address of a change of email is told with its own code : the user is found by the code.
        "email_change" => user_of_email_change(context, &hash).await?,
        _ => users::raw_user_by_email(context, email).await?,
    };
    let user = user.ok_or_else(otp_expired)?;
    if is_banned(&user) {
        return Err(banned());
    }
    let purposes = purposes_of(kind).ok_or_else(otp_expired)?;
    let by_phone = matches!(purposes[0], Purpose::Sms | Purpose::PhoneChange);
    // A number of the settings has one code, which is good whenever it is typed in.
    if by_phone && settings.test_otp.get(phone).is_some_and(|fixed| fixed == code) {
        return Ok(Proved { user, purpose: purposes[0], column: purposes[0].columns()[0] });
    }
    matched(settings, user, purposes, &hash, now)
}

/// The user a code of a change of email belongs to.
async fn user_of_email_change(context: &Context, hash: &str) -> Result<Option<Value>> {
    let sql = format!(
        "SELECT {}::text FROM auth.users u WHERE u.id = (SELECT user_id FROM auth.one_time_tokens \
         WHERE token_hash IN ($1::text, '{}' || $1::text) AND token_type IN ('email_change_token_new', 'email_change_token_current') \
         LIMIT 1)",
        users::user_json_sql(),
        users::PKCE_PREFIX
    );
    context
        .sql_json(&sql, &[Some(hash.to_owned())])
        .await
        .map_err(|error| AuthError::database("Database error finding user", &error))
}

/// `GET /verify?token=&type=&redirect_to=` : the link of a mail. Signs in and sends the browser to `redirect_to` with the
/// tokens in its fragment, or with the error.
pub(super) async fn verify_link(context: &Context, settings: &Settings, asked: &Asked, now: i64) -> Result<Reply> {
    let query: BTreeMap<String, String> = am_supabase::rest::parse::pairs(&asked.query).into_iter().collect();
    let redirect = super::redirect_of(settings, asked, &query);
    let given = |name: &str| query.get(name).map(String::as_str).filter(|value| !value.is_empty());
    let kind = given("type").ok_or_else(|| AuthError::validation("Verify requires a verification type"))?;
    let hash = given("token").ok_or_else(|| AuthError::validation("Verify requires a token or a token hash"))?;
    // A flow of PKCE (`@supabase/ssr`) : the browser comes back with a code of the flow, which the app exchanges with its
    // verifier (`exchangeCodeForSession`), as GoTrue's `prepPKCERedirectURL` writes it.
    let method = if hash.starts_with(users::PKCE_PREFIX) {
        let unknown = "Unexpected failure, please check server logs for more information";
        Some(method_of_flow(kind).ok_or_else(|| AuthError::unexpected(unknown))?)
    } else {
        None
    };
    // As GoTrue sends the browser on : `303`, so that it comes by a GET. What there is to say is in the fragment, and in the
    // query too for a flow.
    let sent_on =
        |address: &str| Reply { body: super::link_to(address, "See Other"), status: 303, ..super::redirect(address) };
    let told = |values: &[(&str, &str)]| {
        let mut fragment: BTreeMap<String, String> =
            values.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
        fragment.insert("sb".to_owned(), String::new());
        let address = if method.is_some() {
            values
                .iter()
                .fold(redirect.clone(), |address, (name, value)| super::external::with_query(&address, name, value))
        } else {
            redirect.split('#').next().unwrap_or(&redirect).to_owned()
        };
        sent_on(&format!("{address}#{}", super::external::go_encode(&fragment)))
    };
    let done = async {
        let proved = of_link(context, settings, kind, hash, now).await?;
        let id = field(&proved.user, "id").unwrap_or_default().to_owned();
        if apply(context, settings, &proved).await? == Applied::OneOfTwo {
            return Ok(told(&[("message", ONE_OF_TWO)]));
        }
        if let Some(method) = method {
            let code = code_of_flow(context, &id, method).await?.ok_or_else(|| {
                let said = "No associated flow state found. 422: No valid flow state found for user.";
                AuthError::new(400, "flow_state_not_found", said)
            })?;
            return Ok(sent_on(&super::external::with_query(&redirect, "code", &code)));
        }
        let signed = issue(context, settings, asked, &id, "otp", None, now).await?;
        let tokens: Value = serde_json::from_slice(&signed.body).unwrap_or(Value::Null);
        Ok(sent_on(&format!(
            "{redirect}#access_token={}&expires_at={}&expires_in={}&refresh_token={}&sb=&token_type=bearer&type={kind}",
            tokens["access_token"].as_str().unwrap_or_default(),
            tokens["expires_at"],
            tokens["expires_in"],
            tokens["refresh_token"].as_str().unwrap_or_default()
        )))
    };
    let failed: AuthError = match done.await {
        Ok(reply) => return Ok(reply),
        Err(error) => error,
    };
    let status = match failed.status {
        400 => Some("invalid_request"),
        401 => Some("unauthorized_client"),
        403 => Some("access_denied"),
        500 => Some("server_error"),
        503 => Some("temporarily_unavailable"),
        _ => None,
    };
    let mut values = vec![("error_code", failed.code.as_str()), ("error_description", failed.message.as_str())];
    values.extend(status.map(|status| ("error", status)));
    Ok(told(&values))
}

/// GoTrue's name of the way of signing in the kind of a link is, in a flow of PKCE (`ParseAuthenticationMethod`).
fn method_of_flow(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "signup" => "email/signup",
        "invite" => "invite",
        "magiclink" => "magiclink",
        "recovery" => "recovery",
        "email_change" => "email_change",
        _ => return None,
    })
}

/// The code of the newest flow of PKCE of a user which signs in this way (GoTrue's `issueAuthCode`) : what
/// `POST /token?grant_type=pkce` exchanges.
async fn code_of_flow(context: &Context, user_id: &str, method: &str) -> Result<Option<String>> {
    let code = uuid::Uuid::new_v4().to_string();
    let issued = context
        .sql(
            "UPDATE auth.flow_state SET auth_code = $3::text, auth_code_issued_at = now(), updated_at = now() \
             WHERE id = (SELECT id FROM auth.flow_state WHERE user_id = $1::uuid AND authentication_method = $2::text \
             ORDER BY created_at DESC LIMIT 1) RETURNING id::text",
            &[Some(user_id.to_owned()), Some(method.to_owned()), Some(code.clone())],
        )
        .await
        .map_err(|error| AuthError::database("Database error issuing auth code", &error))?;
    Ok((!issued.rows.is_empty()).then_some(code))
}

/// `POST /logout?scope=global|local|others` : the sessions of the caller go. A program which the user let in
/// (`[auth.oauth_server]`) ends its own session (`local`), and no other one. GoTrue took any scope of a program up to
/// 2.197 and takes none since 2.198, so that a program which signs out (the command line of Grida does) leaves a session
/// behind which still refreshes. Its own is not the account of the user, which the rule is there for.
pub(super) async fn logout(
    context: &Context,
    settings: &Settings,
    caller: &Caller,
    query: &BTreeMap<String, String>,
) -> Result<Reply> {
    let user_id = users::user_id_of(caller)?;
    let scope = query.get("scope").map(String::as_str).filter(|scope| !scope.is_empty()).unwrap_or("global");
    if scope != "local" && super::oauth_server::is_of_a_program(caller) {
        return Err(super::oauth_server::not_for_programs());
    }
    let session = caller.claims.get("session_id").and_then(Value::as_str).unwrap_or_default().to_owned();
    let sql = match scope {
        "local" => "DELETE FROM auth.sessions WHERE id = $2::uuid AND user_id = $1::uuid",
        "others" => "DELETE FROM auth.sessions WHERE user_id = $1::uuid AND id <> $2::uuid",
        "global" => "DELETE FROM auth.sessions WHERE user_id = $1::uuid AND $2::text IS NOT NULL",
        other => {
            let said = format!("Unsupported logout scope {}", crate::supabase::tokens::go_quote(other));
            return Err(AuthError::validation(said));
        }
    };
    let session_value = if session.is_empty() { None } else { Some(session) };
    if session_value.is_some() || sql.contains("$2::text IS NOT NULL") {
        context
            .sql(sql, &[Some(user_id.clone()), session_value.or_else(|| Some(String::new()))])
            .await
            .map_err(|error| AuthError::database("Database error logging out", &error))?;
    }
    if settings.audit
        && let Some(user) = users::raw_user(context, &user_id).await?
    {
        audit::note(context, settings, &[Entry::of(&Actor::user(&user), audit::LOGOUT, Value::Null)]).await;
    }
    Ok(Reply { status: 204, headers: Vec::new(), body: bytes::Bytes::new() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_tokens_look_like_gotrue_s() {
        let token = refresh_token();
        assert_eq!(token.len(), 12);
        assert!(token.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()));
        assert_ne!(refresh_token(), token);
        assert!(is_refresh_token(&token));
    }

    #[test]
    fn what_is_no_refresh_token_is_not_looked_for() {
        use base64::Engine as _;
        use sha2::Digest as _;
        for text in ["", "nothing", "ABCDEFGHIJKL", "abcdefghijk!", "abcdefghijklm", "eyJhbGciOiJIUzI1NiJ9.e30.x"] {
            assert!(!is_refresh_token(text), "{text}");
        }
        // One of GoTrue's longer ones : version 0, the session, the counter 7, 16 bytes of signature, 4 of checksum.
        let mut bytes = vec![0_u8];
        bytes.extend([9; 16]);
        bytes.push(7);
        bytes.extend([1; 16]);
        let checksum = sha2::Sha256::digest(&bytes);
        bytes.extend(&checksum[..4]);
        let encode = |bytes: &[u8]| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes);
        assert!(is_refresh_token(&encode(&bytes)));
        *bytes.last_mut().unwrap() ^= 1;
        assert!(!is_refresh_token(&encode(&bytes)), "another checksum");
    }

    #[test]
    fn every_kind_of_code_has_its_purposes() {
        assert_eq!(purposes_of("email"), Some(&[Purpose::Confirmation, Purpose::Recovery][..]));
        assert_eq!(purposes_of("sms"), Some(&[Purpose::Sms][..]));
        assert_eq!(purposes_of("nope"), None);
    }
}
