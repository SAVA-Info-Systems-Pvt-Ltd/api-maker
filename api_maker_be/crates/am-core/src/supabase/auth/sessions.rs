//! Sessions : a sign-in makes a session (`auth.sessions`), the way it was made (`auth.mfa_amr_claims`) and a refresh
//! token (`auth.refresh_tokens`, rotated with reuse detection) ; its access token carries GoTrue's claims, passed
//! through the custom access token hook. `/token`, `/verify`, `/logout`, `/authorize`.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use super::hooks::{self, Name};
use super::users::{self, NO_PROGRAM, field, present};
use super::{AuthError, Result, Settings, ok, text, with_headers};
use crate::supabase::keys::Caller;
use crate::supabase::{Asked, Context, Reply};

/// A refresh token as GoTrue makes them : 12 letters and digits in small letters.
fn refresh_token() -> String {
    const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let mut bytes = [0_u8; 12];
    let _ = getrandom::fill(&mut bytes);
    bytes.iter().map(|byte| char::from(LETTERS[usize::from(*byte) % LETTERS.len()])).collect()
}

/// What a session is : its level, how it was made, and the program it was given to (`[auth.oauth_server]`).
#[derive(Debug, Clone)]
struct SessionState {
    aal: String,
    amr: Vec<(String, i64)>,
    client: Option<String>,
    scopes: Option<String>,
}

/// A sign-in : whose, and how it was made.
#[derive(Debug, Clone, Copy)]
struct SignIn<'a> {
    user_id: &'a str,
    /// GoTrue's name of the method.
    method: &'a str,
    /// The factor it was made with.
    factor: Option<&'a str>,
    /// Whether the answer names `weak_password`.
    weak_password: bool,
    /// The program it is for, and the scopes the user gave it.
    program: Option<(&'a str, &'a str)>,
    /// Whether the user signed up with it.
    signed_up: SignedUp,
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
         floor(extract(epoch from c.updated_at))::bigint) ORDER BY c.created_at, c.updated_at), '[]') \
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
                .filter_map(|entry| Some((entry.get(0)?.as_str()?.to_owned(), entry.get(1)?.as_i64()?)))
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
    claims.insert("iss".to_owned(), json!(settings.issuer));
    claims.insert("sub".to_owned(), json!(field(user, "id").unwrap_or_default()));
    claims.insert("aud".to_owned(), json!(user.get("aud").and_then(Value::as_str).unwrap_or("authenticated")));
    claims.insert("exp".to_owned(), json!(expires_at));
    claims.insert("iat".to_owned(), json!(now));
    claims.insert("email".to_owned(), json!(user.get("email").and_then(Value::as_str).unwrap_or_default()));
    claims.insert("phone".to_owned(), json!(user.get("phone").and_then(Value::as_str).unwrap_or_default()));
    claims.insert("app_metadata".to_owned(), user.get("app_metadata").cloned().unwrap_or_else(|| json!({})));
    claims.insert("user_metadata".to_owned(), user.get("user_metadata").cloned().unwrap_or_else(|| json!({})));
    claims.insert(
        "role".to_owned(),
        json!(user.get("role").and_then(Value::as_str).filter(|role| !role.is_empty()).unwrap_or("authenticated")),
    );
    claims.insert("aal".to_owned(), json!(state.aal));
    let amr: Vec<Value> =
        state.amr.iter().map(|(method, timestamp)| json!({ "method": method, "timestamp": timestamp })).collect();
    claims.insert("amr".to_owned(), Value::Array(amr));
    claims.insert("session_id".to_owned(), json!(session_id));
    claims.insert("is_anonymous".to_owned(), json!(user.get("is_anonymous").and_then(Value::as_bool).unwrap_or(false)));
    for (name, value) in [("client_id", &state.client), ("scope", &state.scopes)] {
        if let Some(value) = value {
            claims.insert(name.to_owned(), json!(value));
        }
    }
    let claims = hooks::claims(context, settings, field(user, "id").unwrap_or_default(), claims, method).await?;
    let token = am_crypto::jws::sign_es256(&claims, &context.keys.signing)
        .map_err(|error| AuthError::unexpected(error.to_string()))?;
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
    weak_password: bool,
    reused: Option<bool>,
) -> Reply {
    let mut body = Map::new();
    body.insert("access_token".to_owned(), json!(access));
    body.insert("token_type".to_owned(), json!("bearer"));
    body.insert("expires_in".to_owned(), json!(expires_in));
    body.insert("expires_at".to_owned(), json!(expires_at));
    body.insert("refresh_token".to_owned(), json!(refresh));
    body.insert("user".to_owned(), present(user, false));
    if weak_password {
        body.insert("weak_password".to_owned(), Value::Null);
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
    let sign_in = SignIn { user_id, method, factor, weak_password: false, program: None, signed_up: SignedUp::Before };
    issue_with(context, settings, asked, sign_in, now).await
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
    now: i64,
) -> Result<Reply> {
    let signed_up = if made { SignedUp::Made } else { SignedUp::Found };
    let sign_in = SignIn { user_id, method: "password", factor: None, weak_password: false, program: None, signed_up };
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
    let program = Some((client_id, scopes));
    issue_with(
        context,
        settings,
        asked,
        SignIn { user_id, method, factor: None, weak_password: false, program, signed_up: SignedUp::Before },
        now,
    )
    .await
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
        user.remove("confirmed_at");
    }
}

async fn issue_with(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    SignIn { user_id, method, factor, weak_password, program, signed_up }: SignIn<'_>,
    now: i64,
) -> Result<Reply> {
    let session_id = uuid::Uuid::new_v4().to_string();
    let refresh = refresh_token();
    let user_agent = asked.header("user-agent").unwrap_or_default().to_owned();
    let ip = asked.remote.to_string();
    // The columns of the program are named for a program only : a database of an older Supabase has none.
    let (columns, places) =
        if program.is_some() { (", oauth_client_id, scopes", ", $9::uuid, $10::text") } else { ("", "") };
    let sql = format!(
        "WITH session AS (\
        INSERT INTO auth.sessions (id, user_id, created_at, updated_at, factor_id, aal, user_agent, ip{columns}) \
        VALUES ($1::uuid, $2::uuid, now(), now(), $3::uuid, 'aal1', $4::text, $5::inet{places}) RETURNING id), \
      claim AS (INSERT INTO auth.mfa_amr_claims (id, session_id, created_at, updated_at, authentication_method) \
        SELECT gen_random_uuid(), id, now(), now(), $6::text FROM session RETURNING id), \
      token AS (INSERT INTO auth.refresh_tokens (instance_id, token, user_id, revoked, created_at, updated_at, parent, session_id) \
        SELECT $7::uuid, $8::text, $2::text, false, now(), now(), NULL, id FROM session RETURNING id), \
      signed AS (UPDATE auth.users SET last_sign_in_at = now(), updated_at = now() WHERE id = $2::uuid RETURNING id) \
      SELECT (SELECT count(*) FROM signed)"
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
    context
        .sql_kept(&sql, &values)
        .await
        .map_err(|error| AuthError::database("Database error granting user", &error))?;
    let mut user = users::raw_user(context, user_id)
        .await?
        .ok_or_else(|| AuthError::new(404, "user_not_found", "User not found"))?;
    if signed_up != SignedUp::Before {
        as_signed_up(&mut user, signed_up);
    }
    let state = state_of(context, &session_id).await?;
    match access_token(context, settings, &user, &session_id, &state, method, now).await {
        Ok((access, expires_at)) => {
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

/// A refresh token for the session a second factor raised.
pub(super) fn refresh_token_for_mfa() -> String {
    refresh_token()
}

/// The answer of a session which goes on with a new refresh token (a second factor verified) : its access token made
/// again from its level and methods.
///
/// # Errors
///
/// When the user or the session went, or the hook refused.
pub(super) async fn reissue(
    context: &Context,
    settings: &Settings,
    user_id: &str,
    session_id: &str,
    refresh: &str,
    method: &str,
    now: i64,
) -> Result<Reply> {
    let user = users::raw_user(context, user_id)
        .await?
        .ok_or_else(|| AuthError::new(404, "user_not_found", "User not found"))?;
    let state = state_of(context, session_id).await?;
    let (access, expires_at) = access_token(context, settings, &user, session_id, &state, method, now).await?;
    Ok(session_reply(&access, expires_at, settings.jwt_expiry, refresh, &user, session_id, false, None))
}

/// `POST /token` : `grant_type` = `password`, `refresh_token`, `pkce` (`id_token` : [`super::external::id_token`]).
pub(super) async fn token(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    body: &Map<String, Value>,
    query: &BTreeMap<String, String>,
    now: i64,
) -> Result<Reply> {
    match query.get("grant_type").map(String::as_str) {
        Some("password") => password_grant(context, settings, asked, body, now).await,
        Some("refresh_token") => refresh_grant(context, settings, body, None, now).await,
        Some("pkce") => pkce_grant(context, settings, asked, body, now).await,
        _ => Err(AuthError::new(400, "unsupported_grant_type", "unsupported_grant_type")),
    }
}

async fn password_grant(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    body: &Map<String, Value>,
    now: i64,
) -> Result<Reply> {
    let password = body.get("password").and_then(Value::as_str).unwrap_or_default();
    let user = if let Some(email) = text(body, "email") {
        let email = users::email_of(email).unwrap_or_else(|| email.to_lowercase());
        users::raw_user_by_email(context, &email).await?
    } else if let Some(phone) = text(body, "phone") {
        match users::phone_of(phone) {
            Some(phone) => users::raw_user_by_phone(context, &phone).await?,
            None => None,
        }
    } else {
        return Err(AuthError::validation("missing email or phone"));
    };
    let invalid = || AuthError::new(400, "invalid_credentials", "Invalid login credentials");
    let Some(user) = user else { return Err(invalid()) };
    if user.get("_banned").and_then(Value::as_bool).unwrap_or(false) {
        return Err(AuthError::new(400, "user_banned", "User is banned"));
    }
    let valid = users::password_matches(password, field(&user, "_password"));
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
        return Err(invalid());
    }
    let by_email = text(body, "email").is_some();
    if by_email && field(&user, "email_confirmed_at").is_none() {
        return Err(AuthError::new(400, "email_not_confirmed", "Email not confirmed"));
    }
    if !by_email && field(&user, "phone_confirmed_at").is_none() {
        return Err(AuthError::new(400, "phone_not_confirmed", "Phone not confirmed"));
    }
    let sign_in = SignIn {
        user_id: &id,
        method: "password",
        factor: None,
        weak_password: true,
        program: None,
        signed_up: SignedUp::Before,
    };
    issue_with(context, settings, asked, sign_in, now).await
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
    /// The token which took its place, when nothing took the place of that one.
    next: Option<String>,
    /// The program its session was given to.
    client: Option<String>,
}

async fn held(context: &Context, token: &str) -> Result<Option<Held>> {
    let sql = format!(
        "SELECT held.token FROM {NO_PROGRAM}, LATERAL (SELECT json_build_object('revoked', coalesce(rt.revoked, false), \
         'user_id', rt.user_id, 'updated', extract(epoch from rt.updated_at), \
         'next', (SELECT c.token FROM auth.refresh_tokens c WHERE c.parent = rt.token AND NOT coalesce(c.revoked, false) ORDER BY c.id DESC LIMIT 1), \
         'session', s.id, 'client', oauth_client_id::text)::text AS token \
         FROM auth.refresh_tokens rt LEFT JOIN auth.sessions s ON s.id = rt.session_id WHERE rt.token = $1::text) AS held"
    );
    let found = context
        .read_json(&sql, &[Some(token.to_owned())])
        .await
        .map_err(|error| AuthError::database("Database error finding refresh token", &error))?;
    let text = |found: &Value, name: &str| found.get(name).and_then(Value::as_str).map(str::to_owned);
    // A token whose session ended is none.
    Ok(found.and_then(|found| {
        Some(Held {
            session_id: text(&found, "session")?,
            user_id: text(&found, "user_id").unwrap_or_default(),
            revoked: found.get("revoked").and_then(Value::as_bool).unwrap_or(false),
            updated: found.get("updated").and_then(Value::as_f64).unwrap_or(0.0),
            next: text(&found, "next"),
            client: text(&found, "client"),
        })
    }))
}

/// The token which took the place of one which is used again, within the reuse interval ; used again later, the whole
/// session goes.
async fn used_again(context: &Context, settings: &Settings, held: &Held, now: i64) -> Result<String> {
    if let Some(next) = &held.next
        && (now as f64 - held.updated) <= settings.reuse_interval as f64
    {
        return Ok(next.clone());
    }
    let _ = context.sql("DELETE FROM auth.sessions WHERE id = $1::uuid", &[Some(held.session_id.clone())]).await;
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

/// `program` : the one which asks, at `/oauth/token`.
pub(super) async fn refresh_grant(
    context: &Context,
    settings: &Settings,
    body: &Map<String, Value>,
    program: Option<&str>,
    now: i64,
) -> Result<Reply> {
    let not_found = || AuthError::new(400, "refresh_token_not_found", "Invalid Refresh Token: Refresh Token Not Found");
    let token = text(body, "refresh_token").unwrap_or_default();
    // (`/oauth/token` does not look at how it is written.)
    let written = program.is_some() || is_refresh_token(token);
    let found = held(context, token)
        .await?
        .ok_or_else(|| if written { not_found() } else { AuthError::validation("Refresh token is not valid") })?;
    // The tokens of a program are renewed by it alone, and it renews no others.
    let refused = match (&found.client, program) {
        (Some(_), None) => Some("Client authentication required for OAuth session"),
        (Some(of), Some(program)) if of != program => Some("Client does not match the session's OAuth client"),
        (None, Some(_)) => Some("Client authentication not allowed for non-OAuth session"),
        _ => None,
    };
    if let Some(why) = refused {
        return Err(AuthError::oauth("invalid_client", why));
    }
    let given_again = if found.revoked { Some(used_again(context, settings, &found, now).await?) } else { None };
    let user = users::raw_user(context, &found.user_id).await?.ok_or_else(not_found)?;
    if user.get("_banned").and_then(Value::as_bool).unwrap_or(false) {
        return Err(AuthError::new(400, "user_banned", "Invalid Refresh Token: User Banned"));
    }
    // The access token first : while the hook of the claims refuses or does not answer, the refresh token of the
    // person stays the one they have, and their session goes on once it answers.
    let session_id = found.session_id.as_str();
    let state = state_of(context, session_id).await?;
    let (access, expires_at) = access_token(context, settings, &user, session_id, &state, "token_refresh", now).await?;
    let refresh = match given_again {
        Some(next) => next,
        None if settings.rotation => match rotated(context, token, &found).await? {
            Some(next) => next,
            // Another request with the same token was faster : its token is the one which took the place.
            None => {
                let found = held(context, token).await?.ok_or_else(not_found)?;
                used_again(context, settings, &found, now).await?
            }
        },
        None => token.to_owned(),
    };
    Ok(session_reply(&access, expires_at, settings.jwt_expiry, &refresh, &user, session_id, false, Some(false)))
}

/// A new refresh token in the place of one, which is revoked : `None` when another took its place already.
async fn rotated(context: &Context, token: &str, held: &Held) -> Result<Option<String>> {
    let next = refresh_token();
    let made = context
        .sql_json(
            "WITH revoked AS (UPDATE auth.refresh_tokens SET revoked = true, updated_at = now() \
               WHERE token = $1::text AND NOT coalesce(revoked, false) RETURNING id), \
             made AS (INSERT INTO auth.refresh_tokens (instance_id, token, user_id, revoked, created_at, updated_at, parent, session_id) \
               SELECT $2::uuid, $3::text, $4::text, false, now(), now(), $1::text, $5::uuid FROM revoked RETURNING id), \
             touched AS (UPDATE auth.sessions SET refreshed_at = now() AT TIME ZONE 'UTC', updated_at = now() WHERE id = $5::uuid RETURNING id) \
             SELECT (SELECT count(*) FROM made)::text",
            &[
                Some(token.to_owned()),
                Some(users::INSTANCE.to_owned()),
                Some(next.clone()),
                Some(held.user_id.clone()),
                Some(held.session_id.clone()),
            ],
        )
        .await
        .map_err(|error| AuthError::database("Database error granting user", &error))?;
    Ok((made.and_then(|made| made.as_i64()) == Some(1)).then_some(next))
}

async fn pkce_grant(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    body: &Map<String, Value>,
    now: i64,
) -> Result<Reply> {
    let code = text(body, "auth_code").ok_or_else(|| {
        AuthError::validation("invalid request: both auth code and code verifier should be non-empty")
    })?;
    let verifier = text(body, "code_verifier").ok_or_else(|| {
        AuthError::validation("invalid request: both auth code and code verifier should be non-empty")
    })?;
    // As GoTrue : the flow is found, then checked ; it goes once its code gave a session. A wrong verifier leaves it,
    // so the right one still works.
    let flow = context
        .sql_json(
            "SELECT json_build_object('user_id', user_id, \
             'challenge', code_challenge, 'method', code_challenge_method, 'authentication_method', authentication_method, \
             'provider_token', provider_access_token, 'provider_refresh_token', provider_refresh_token, \
             'age', extract(epoch from now() - created_at))::text FROM auth.flow_state WHERE auth_code = $1::text",
            &[Some(code.to_owned())],
        )
        .await
        .map_err(|error| AuthError::database("Database error finding flow state", &error))?
        .ok_or_else(|| AuthError::new(404, "flow_state_not_found", "invalid flow state, no valid flow state found"))?;
    if flow.get("age").and_then(Value::as_f64).unwrap_or(f64::MAX) > 300.0 {
        return Err(AuthError::new(400, "flow_state_expired", "invalid flow state, flow state has expired"));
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
    let user_id = flow.get("user_id").and_then(Value::as_str).unwrap_or_default().to_owned();
    if user_id.is_empty() {
        // A flow whose provider never sent the browser back : nobody signed in with it.
        return Err(AuthError::new(404, "flow_state_not_found", "invalid flow state, no valid flow state found"));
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
    let signed = issue(context, settings, asked, &user_id, &method, None, now).await?;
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
    /// The columns of the user which hold its code.
    const fn columns(self) -> &'static [&'static str] {
        match self {
            Self::Confirmation | Self::Sms => &["confirmation_token"],
            Self::Recovery => &["recovery_token"],
            Self::EmailChange => &["email_change_token_new", "email_change_token_current"],
            Self::PhoneChange => &["phone_change_token"],
        }
    }
}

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

/// Checks a code (or the hash of a link) for a user : the purpose it matched, and the column which holds it.
fn matched(
    settings: &Settings,
    user: &Value,
    purposes: &[Purpose],
    hash: &str,
    now: i64,
) -> Result<(Purpose, &'static str)> {
    // The code of a mail of a flow of PKCE is kept with GoTrue's prefix : the code itself matches it too.
    let in_flow = format!("{}{hash}", users::PKCE_PREFIX);
    for purpose in purposes {
        for column in purpose.columns() {
            let kept = field(user, &format!("_{column}")).unwrap_or_default();
            let same = |given: &str| am_crypto::hash::same_secret(kept.as_bytes(), given.as_bytes());
            if kept.is_empty() || !(same(hash) || same(&in_flow)) {
                continue;
            }
            let (sent, expiry) = match purpose {
                Purpose::Confirmation => ("_confirmation_sent_at_epoch", settings.otp_expiry),
                Purpose::Recovery => ("_recovery_sent_at_epoch", settings.otp_expiry),
                Purpose::EmailChange => ("_email_change_sent_at_epoch", settings.otp_expiry),
                Purpose::Sms => ("_confirmation_sent_at_epoch", settings.sms_otp_expiry),
                Purpose::PhoneChange => ("_phone_change_sent_at_epoch", settings.sms_otp_expiry),
            };
            let sent = user.get(sent).and_then(Value::as_f64).unwrap_or(0.0);
            if now as f64 > sent + expiry as f64 {
                return Err(otp_expired());
            }
            return Ok((*purpose, column));
        }
    }
    Err(otp_expired())
}

/// What a code did.
enum Applied {
    /// The user is signed in, by this method.
    SignedIn(&'static str),
    /// One of the two addresses of a change of email agreed : the other one has to, too.
    OneOfTwo,
}

/// What GoTrue says of the first of the two codes of a change of email.
const ONE_OF_TWO: &str = "Confirmation link accepted. Please proceed to confirm link sent to the other email";

/// Applies what a code proved.
async fn apply(
    context: &Context,
    settings: &Settings,
    user: &Value,
    (purpose, column): (Purpose, &'static str),
    by_link: bool,
) -> Result<Applied> {
    let id = field(user, "id").unwrap_or_default().to_owned();
    let sql_error = |error: crate::supabase::SqlError| AuthError::database("Database error updating user", &error);
    match purpose {
        Purpose::Confirmation => {
            // Somebody who was invited has no password yet : one nobody knows, until they choose theirs.
            if field(user, "_password").is_none() && field(user, "invited_at").is_some() {
                let unknown = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
                users::set_password(context, &id, &unknown, None).await?;
            }
            users::confirm_email(context, &id).await?;
            Ok(Applied::SignedIn(if by_link { "email/signup" } else { "otp" }))
        }
        Purpose::Recovery => {
            if field(user, "email_confirmed_at").is_none() {
                // The link proves the address. A password set before that may be of somebody who does not own it.
                users::forget_unconfirmed_password(context, &id).await?;
                users::confirm(context, &id).await?;
            }
            context
                .sql(
                    "WITH done AS (UPDATE auth.users SET recovery_token = '', updated_at = now() WHERE id = $1::uuid RETURNING id) \
                     DELETE FROM auth.one_time_tokens WHERE user_id = $1::uuid AND token_type = 'recovery_token'",
                    &[Some(id)],
                )
                .await
                .map_err(sql_error)?;
            Ok(Applied::SignedIn(if by_link { "magiclink" } else { "otp" }))
        }
        Purpose::EmailChange => {
            let none_agreed = user.get("_email_change_confirm_status").and_then(Value::as_i64).unwrap_or(0) == 0;
            if settings.double_confirm && none_agreed && field(user, "email").is_some() {
                // The code goes : the same one does not agree twice.
                let sql = format!(
                    "WITH done AS (UPDATE auth.users SET email_change_confirm_status = 1, {column} = '', updated_at = now() \
                     WHERE id = $1::uuid RETURNING id) \
                     DELETE FROM auth.one_time_tokens WHERE user_id = $1::uuid AND token_type = '{column}'"
                );
                context.sql(&sql, &[Some(id)]).await.map_err(sql_error)?;
                return Ok(Applied::OneOfTwo);
            }
            let email = field(user, "new_email").unwrap_or_default().to_owned();
            users::prove_identity(context, &id, "email", &email).await?;
            context
                .sql(
                    "WITH done AS (UPDATE auth.users SET email = $2, email_change = '', email_change_token_new = '', \
                     email_change_token_current = '', email_change_confirm_status = 0, email_confirmed_at = now(), \
                     is_anonymous = false, updated_at = now() WHERE id = $1::uuid RETURNING id) \
                     DELETE FROM auth.one_time_tokens WHERE user_id = $1::uuid \
                     AND token_type IN ('email_change_token_new', 'email_change_token_current')",
                    &[Some(id), Some(email)],
                )
                .await
                .map_err(sql_error)?;
            Ok(Applied::SignedIn("otp"))
        }
        Purpose::Sms => {
            context
                .sql(
                    "WITH done AS (UPDATE auth.users SET phone_confirmed_at = coalesce(phone_confirmed_at, now()), confirmation_token = '', \
                     updated_at = now() WHERE id = $1::uuid RETURNING id) \
                     DELETE FROM auth.one_time_tokens WHERE user_id = $1::uuid AND token_type = 'confirmation_token'",
                    &[Some(id)],
                )
                .await
                .map_err(sql_error)?;
            Ok(Applied::SignedIn("otp"))
        }
        Purpose::PhoneChange => {
            users::take_phone(context, &id, field(user, "new_phone").unwrap_or_default()).await?;
            Ok(Applied::SignedIn("otp"))
        }
    }
}

/// `POST /verify` : a code of a mail or an SMS (`email` or `phone` with `token`), or the hash of a link (`token_hash`).
pub(super) async fn verify(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    body: &Map<String, Value>,
    now: i64,
) -> Result<Reply> {
    let kind = text(body, "type").ok_or_else(|| AuthError::validation("Verify requires a verification type"))?;
    let purposes =
        purposes_of(kind).ok_or_else(|| AuthError::validation(format!("Unsupported verification type: {kind}")))?;
    let (user, hash) = if let Some(hash) = text(body, "token_hash") {
        (user_of_hash(context, purposes, hash).await?, hash.to_owned())
    } else {
        let code =
            text(body, "token").ok_or_else(|| AuthError::validation("Verify requires a token or a token hash"))?;
        if let Some(email) = text(body, "email") {
            let email = users::email_of(email).unwrap_or_else(|| email.to_lowercase());
            let hash = users::token_hash(&email, code);
            // Either address of a change of email is told with its own code : the user is found by the code.
            let user = if purposes == [Purpose::EmailChange] {
                user_of_hash(context, purposes, &hash).await?
            } else {
                users::raw_user_by_email(context, &email).await?
            };
            (user, hash)
        } else if let Some(phone) = text(body, "phone") {
            let phone = users::phone_of(phone)
                .ok_or_else(|| AuthError::validation("Invalid phone number format (E.164 required)"))?;
            let user = if purposes == [Purpose::PhoneChange] {
                users::raw_user_by_phone_change(context, &phone).await?
            } else {
                users::raw_user_by_phone(context, &phone).await?
            };
            (user, users::token_hash(&phone, code))
        } else {
            return Err(AuthError::validation("Only an email address or phone number should be provided on verify"));
        }
    };
    let user = user.ok_or_else(otp_expired)?;
    let proved = matched(settings, &user, purposes, &hash, now)?;
    match apply(context, settings, &user, proved, false).await? {
        Applied::SignedIn(method) => {
            let id = field(&user, "id").unwrap_or_default().to_owned();
            issue(context, settings, asked, &id, method, None, now).await
        }
        Applied::OneOfTwo => Ok(super::ok(&json!({ "code": "200", "msg": ONE_OF_TWO }))),
    }
}

/// The user a hash of a link belongs to.
async fn user_of_hash(context: &Context, purposes: &[Purpose], hash: &str) -> Result<Option<Value>> {
    let columns: Vec<&str> = purposes.iter().flat_map(|purpose| purpose.columns()).copied().collect();
    let condition = columns.iter().map(|column| format!("u.{column} = $1::text")).collect::<Vec<_>>().join(" OR ");
    let sql = format!("SELECT {}::text FROM auth.users u WHERE {condition} LIMIT 1", users::user_json_sql());
    context
        .sql_json(&sql, &[Some(hash.to_owned())])
        .await
        .map_err(|error| AuthError::database("Database error finding user", &error))
}

/// `GET /verify?token=&type=&redirect_to=` : the link of a mail. Signs in and sends the browser to `redirect_to` with the
/// tokens in its fragment, or with the error.
pub(super) async fn verify_link(context: &Context, settings: &Settings, asked: &Asked, now: i64) -> Result<Reply> {
    let query: BTreeMap<String, String> = am_supabase::rest::parse::pairs(&asked.query).into_iter().collect();
    let redirect = settings.redirect(query.get("redirect_to").map(String::as_str));
    let kind = query.get("type").cloned().unwrap_or_default();
    // As GoTrue sends the browser on : `303`, so that it comes by a GET.
    let sent_on = |fragment: &str| Reply { status: 303, ..super::redirect(&format!("{redirect}#{fragment}")) };
    let failed = |code: &str, description: &str| {
        let description = description.replace(' ', "+");
        Ok(sent_on(&format!("error=access_denied&error_code={code}&error_description={description}&sb=")))
    };
    let Some(purposes) = purposes_of(&kind) else {
        return failed("validation_failed", "Unsupported verification type");
    };
    let Some(hash) = query.get("token").filter(|hash| !hash.is_empty()) else {
        return failed("validation_failed", "Verify requires a token");
    };
    let Some(user) = user_of_hash(context, purposes, hash).await? else {
        return failed("otp_expired", "Email link is invalid or has expired");
    };
    let Ok(proved) = matched(settings, &user, purposes, hash, now) else {
        return failed("otp_expired", "Email link is invalid or has expired");
    };
    let method = match apply(context, settings, &user, proved, true).await? {
        Applied::SignedIn(method) => method,
        Applied::OneOfTwo => return Ok(sent_on(&format!("message={}&sb=", ONE_OF_TWO.replace(' ', "+")))),
    };
    let id = field(&user, "id").unwrap_or_default().to_owned();
    if hash.starts_with(users::PKCE_PREFIX) {
        // A flow of PKCE (`@supabase/ssr`) : the browser comes back with a code of the flow, which the app exchanges
        // with its verifier (`exchangeCodeForSession`), as GoTrue's `prepPKCERedirectURL` writes it.
        return match code_of_flow(context, &id, &kind).await? {
            Some(code) => {
                Ok(Reply { status: 303, ..super::redirect(&super::external::with_query(&redirect, "code", &code)) })
            }
            None => failed("flow_state_not_found", "Flow state not found"),
        };
    }
    let signed = issue(context, settings, asked, &id, method, None, now).await?;
    let tokens: Value = serde_json::from_slice(&signed.body).unwrap_or(Value::Null);
    let fragment = format!(
        "access_token={}&expires_at={}&expires_in={}&refresh_token={}&sb=&token_type=bearer&type={kind}",
        tokens["access_token"].as_str().unwrap_or_default(),
        tokens["expires_at"],
        tokens["expires_in"],
        tokens["refresh_token"].as_str().unwrap_or_default()
    );
    Ok(sent_on(&fragment))
}

/// The code of the newest flow of PKCE of a user for the kind of a link (GoTrue's `issueAuthCode`) : what
/// `POST /token?grant_type=pkce` exchanges. The kinds of links are GoTrue's authentication methods.
async fn code_of_flow(context: &Context, user_id: &str, kind: &str) -> Result<Option<String>> {
    let method = match kind {
        "signup" => "email/signup",
        "invite" => "invite",
        "magiclink" => "magiclink",
        "recovery" => "recovery",
        "email_change" => "email_change",
        _ => return Ok(None),
    };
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
pub(super) async fn logout(context: &Context, caller: &Caller, query: &BTreeMap<String, String>) -> Result<Reply> {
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
        _ => return Err(AuthError::validation("Unsupported logout scope")),
    };
    let session_value = if session.is_empty() { None } else { Some(session) };
    if session_value.is_some() || sql.contains("$2::text IS NOT NULL") {
        context
            .sql(sql, &[Some(user_id), session_value.or_else(|| Some(String::new()))])
            .await
            .map_err(|error| AuthError::database("Database error logging out", &error))?;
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
