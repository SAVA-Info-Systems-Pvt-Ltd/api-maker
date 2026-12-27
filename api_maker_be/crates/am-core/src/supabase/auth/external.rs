//! Users of other providers, signed in as GoTrue signs them in : OAuth (`GET /authorize` sends the browser to the
//! provider, which sends it back to `GET|POST /callback`), an ID token a provider gave an app (`POST
//! /token?grant_type=id_token`, `signInWithIdToken`), and the identities a user links and unlinks itself (`GET
//! /user/identities/authorize`, `DELETE /user/identities/{id}`, with `[auth] enable_manual_linking`).
//!
//! Who signs in is decided as GoTrue decides it (`DetermineAccountLinking`) : the user of the identity, when it is
//! known ; else the one user whose email is one the provider verified ; else a new user. A user whose email is not
//! confirmed yet keeps only the identity it signs in with : who made an account with somebody else's address before
//! them gets nothing of it (`RemoveUnconfirmedIdentities`).
//!
//! The flow is carried by a state the provider gives back : a token signed with the project's JWT secret, which lives
//! five minutes. A client which asks for PKCE gets a code on its page (`?code=`), which `/token?grant_type=pkce`
//! exchanges ; another gets the session in the fragment of its page (`#access_token=…`).

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use super::mail::Kind as MailKind;
use super::providers::{self, UserData};
use super::users::{self, field};
use super::{AuthError, Result, Settings, ok, text};
use crate::supabase::keys::Caller;
use crate::supabase::{Asked, Context, Reply};

/// How long the state of an OAuth flow lives (GoTrue : five minutes).
const STATE_SECONDS: i64 = 300;
/// The issuer of Apple's ID tokens.
const APPLE: &str = "https://appleid.apple.com";
/// The issuer of Google's ID tokens.
const GOOGLE: &str = "https://accounts.google.com";
/// The issuer of Facebook's ID tokens (Limited Login).
const FACEBOOK: &str = "https://www.facebook.com";
/// The issuer of Kakao's ID tokens.
const KAKAO: &str = "https://kauth.kakao.com";

/// A value of a query as Go's `url.QueryEscape` writes it.
#[must_use]
pub fn go_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(char::from(byte)),
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// Pairs as Go's `url.Values.Encode` writes them : sorted by name.
#[must_use]
pub fn go_encode(pairs: &BTreeMap<String, String>) -> String {
    pairs.iter().map(|(name, value)| format!("{}={}", go_escape(name), go_escape(value))).collect::<Vec<_>>().join("&")
}

/// The pairs of a query or a form.
fn pairs_of(text: &str) -> BTreeMap<String, String> {
    am_supabase::rest::parse::pairs(text).into_iter().collect()
}

/// An address with one more value in its query, its query written again as Go writes it.
pub(super) fn with_query(address: &str, name: &str, value: &str) -> String {
    let address = address.split('#').next().unwrap_or(address);
    let (base, query) = address.split_once('?').unwrap_or((address, ""));
    let mut values = pairs_of(query);
    values.insert(name.to_owned(), value.to_owned());
    format!("{base}?{}", go_encode(&values))
}

/// The state of a flow, carried by the provider.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct State {
    /// The provider.
    provider: String,
    /// Where the browser goes back.
    referrer: String,
    /// The flow of PKCE, when the client asked for one.
    flow_state_id: String,
    /// The user an identity is linked to (`linkIdentity`).
    linking_target_id: Option<String>,
}

/// The state as a token signed with the JWT secret (`ExternalProviderClaims`).
fn sign_state(context: &Context, settings: &Settings, state: &State, now: i64) -> String {
    let mut claims = Map::new();
    claims.insert("exp".to_owned(), json!(now + STATE_SECONDS));
    claims.insert("site_url".to_owned(), json!(settings.site_url));
    claims.insert("id".to_owned(), json!(users::INSTANCE));
    claims.insert("function_hooks".to_owned(), Value::Null);
    claims.insert("provider".to_owned(), json!(state.provider));
    if !state.referrer.is_empty() {
        claims.insert("referrer".to_owned(), json!(state.referrer));
    }
    claims.insert("flow_state_id".to_owned(), json!(state.flow_state_id));
    if let Some(target) = &state.linking_target_id {
        claims.insert("linking_target_id".to_owned(), json!(target));
    }
    am_crypto::jws::sign_hs256(&claims, context.keys.jwt_secret.as_bytes())
}

/// The state of a token this project signed, while it lives.
fn read_state(context: &Context, token: &str, now: i64) -> Option<State> {
    let keys = am_crypto::jws::Keys { secret: Some(context.keys.jwt_secret.as_bytes()), public: Vec::new() };
    let claims = am_crypto::jws::verify(token, &keys, now).ok()?;
    let text = |name: &str| claims.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    let provider = text("provider");
    if provider.is_empty() || claims.get("exp").and_then(Value::as_i64).is_none() {
        return None;
    }
    Some(State {
        provider,
        referrer: text("referrer"),
        flow_state_id: text("flow_state_id"),
        linking_target_id: Some(text("linking_target_id")).filter(|target| !target.is_empty()),
    })
}

/// `GET /authorize?provider=` (and `GET /user/identities/authorize`, with the user an identity is linked to) : the
/// browser goes to the provider's sign-in page, or is told where it is (`skip_http_redirect=true`).
///
/// # Errors
///
/// A provider which is not on, a code challenge of no known method.
pub(super) async fn authorize(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    linking: Option<&str>,
    now: i64,
) -> Result<Reply> {
    let query = pairs_of(&asked.query);
    let name = query.get("provider").map(|name| name.to_lowercase()).unwrap_or_default();
    let provider = settings.providers.get(&name).ok_or_else(|| providers::missing(&name))?;
    let endpoints = providers::endpoints(&name, provider)
        .ok_or_else(|| AuthError::validation(format!("Unsupported provider: {name}")))?;
    let referrer = settings.redirect(query.get("redirect_to").map(String::as_str));
    let mut flow_state_id = String::new();
    if Settings::pkce(query.get("code_challenge")) {
        let method = query.get("code_challenge_method").map_or("s256", String::as_str).to_lowercase();
        if method != "s256" && method != "plain" {
            return Err(AuthError::validation(format!("code challenge method not supported : {method}")));
        }
        flow_state_id = uuid::Uuid::new_v4().to_string();
        context
            .sql(
                "INSERT INTO auth.flow_state (id, provider_type, code_challenge, code_challenge_method, authentication_method, \
                 created_at, updated_at, referrer, linking_target_id) \
                 VALUES ($1::uuid, $2::text, $3::text, $4::auth.code_challenge_method, 'oauth', now(), now(), $5::text, $6::uuid)",
                &[
                    Some(flow_state_id.clone()),
                    Some(name.clone()),
                    query.get("code_challenge").cloned(),
                    Some(method),
                    Some(referrer.clone()),
                    linking.map(str::to_owned),
                ],
            )
            .await
            .map_err(|error| AuthError::database("Database error saving flow state", &error))?;
    }
    let state =
        State { provider: name.clone(), referrer, flow_state_id, linking_target_id: linking.map(str::to_owned) };
    let callback = provider.redirect_uri.clone().unwrap_or_else(|| format!("{}/callback", settings.issuer));
    // What the client asked the provider for is passed on (`access_type`, `prompt`, `redirect_to`…). Not to Apple :
    // GoTrue's Apple writes its own address (`AuthCodeURL` takes no other value but `response_mode`).
    let mut parameters: BTreeMap<String, String> = query
        .iter()
        .filter(|(key, _)| {
            name != "apple"
                && !matches!(
                    key.as_str(),
                    "provider"
                        | "scopes"
                        | "code_challenge"
                        | "code_challenge_method"
                        | "invite_token"
                        | "skip_http_redirect"
                        | "flow_type"
                )
        })
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    parameters.insert("client_id".to_owned(), provider.client_id.clone());
    parameters.insert("redirect_uri".to_owned(), callback);
    parameters.insert("response_type".to_owned(), "code".to_owned());
    let scopes = providers::scopes(endpoints.scopes, query.get("scopes").map(String::as_str));
    if !scopes.is_empty() {
        parameters.insert("scope".to_owned(), scopes);
    }
    if name == "apple" {
        // Apple sends the name and the email of a user only by a form posted to the callback.
        parameters.entry("response_mode".to_owned()).or_insert_with(|| "form_post".to_owned());
    }
    parameters.insert("state".to_owned(), sign_state(context, settings, &state, now));
    let url = format!("{}?{}", endpoints.authorize, go_encode(&parameters));
    if query.get("skip_http_redirect").map(String::as_str) == Some("true") {
        return Ok(ok(&json!({ "url": url })));
    }
    Ok(super::redirect(&url))
}

/// `GET /user/identities/authorize` : the signed-in user links another provider (`linkIdentity`).
///
/// # Errors
///
/// Manual linking off, no user signed in, a provider which is not on.
pub(super) async fn link_authorize(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    caller: &Caller,
    now: i64,
) -> Result<Reply> {
    if !settings.manual_linking {
        return Err(AuthError::new(404, "manual_linking_disabled", "Manual linking is disabled"));
    }
    let user = users::signed_in_user(context, caller).await?;
    let id = field(&user, "id").unwrap_or_default().to_owned();
    authorize(context, settings, asked, Some(&id), now).await
}

/// `GET|POST /callback` : the provider sends the browser back with a code ; the user signs in and the browser goes
/// to its page. What fails goes there too, said in the query and the fragment. A callback without a state, with one this
/// project did not sign or with one which was used goes to the site itself : nothing says which page it left from.
///
/// # Errors
///
/// When the database did not say whether the state was used.
pub(super) async fn callback(context: &Context, settings: &Settings, asked: &Asked, now: i64) -> Result<Reply> {
    let mut values = pairs_of(&asked.query);
    if asked.method == "POST" {
        // Values of the body win over the query's (`FormValue`).
        values.extend(pairs_of(&String::from_utf8_lossy(&asked.body)));
    }
    let lost = |code: &str, message: &str| {
        let whole = failure_location(&settings.site_url, &AuthError::new(400, code, message));
        let location = whole.split('#').next().unwrap_or_default().to_owned();
        Ok(Reply { status: 303, ..super::redirect(&location) })
    };
    let Some(token) = values.get("state").filter(|state| !state.is_empty()) else {
        return lost("bad_oauth_callback", "OAuth state parameter missing");
    };
    let Some(state) = read_state(context, token, now) else {
        // One of this project says itself whether it is too old (its own time is left out).
        return if read_state(context, token, 0).is_some() {
            lost("bad_oauth_state", "OAuth state has expired")
        } else if uuid::Uuid::parse_str(token).is_ok() {
            lost("bad_oauth_state", "OAuth state not found or expired")
        } else {
            lost("bad_oauth_state", "OAuth state parameter is invalid")
        };
    };
    if !state.flow_state_id.is_empty() {
        // The flow of PKCE it began, which one callback ends.
        let flow = context
            .sql(
                "SELECT (user_id IS NOT NULL)::text FROM auth.flow_state WHERE id = $1::uuid",
                &[Some(state.flow_state_id.clone())],
            )
            .await
            .map_err(|error| AuthError::database("Error loading flow state", &error))?;
        match column(&flow).first().map(String::as_str) {
            None => return lost("bad_oauth_state", "OAuth state not found or expired"),
            Some("true") => return lost("flow_state_already_used", "State has already been used"),
            Some(_) => {}
        }
    }
    let target = if state.referrer.is_empty() { settings.site_url.clone() } else { state.referrer.clone() };
    match finish(context, settings, asked, &values, &state, &target, now).await {
        Ok(location) => Ok(super::redirect(&location)),
        Err(error) => Ok(super::redirect(&failure_location(&target, &error))),
    }
}

/// GoTrue's mark in the fragment of an address it sends a browser to : a client tells it from the fragment of somebody else.
const MARK: &str = "sb";

/// Where the browser goes when a callback failed : the page, the error in its query and in its fragment.
pub(super) fn failure_location(target: &str, error: &AuthError) -> String {
    let address = target.split('#').next().unwrap_or(target);
    let (base, query) = address.split_once('?').unwrap_or((address, ""));
    let mut values = pairs_of(query);
    let kind = if error.oauth {
        error.code.clone()
    } else if matches!(error.code.as_str(), "signup_disabled" | "user_banned" | "provider_email_needs_verification")
        || (error.code == "email_exists" && error.status == 422)
    {
        "access_denied".to_owned()
    } else {
        match error.status {
            400 => "invalid_request",
            401 => "unauthorized_client",
            403 => "access_denied",
            503 => "temporarily_unavailable",
            _ => "server_error",
        }
        .to_owned()
    };
    let mut fragment = BTreeMap::new();
    fragment.insert("error".to_owned(), kind.clone());
    values.insert("error".to_owned(), kind);
    values.insert("error_description".to_owned(), error.message.clone());
    if !error.message.is_empty() {
        fragment.insert("error_description".to_owned(), error.message.clone());
    }
    if !error.oauth {
        values.insert("error_code".to_owned(), error.code.clone());
        fragment.insert("error_code".to_owned(), error.code.clone());
    }
    fragment.insert(MARK.to_owned(), String::new());
    format!("{base}?{}#{}", go_encode(&values), go_encode(&fragment))
}

/// The rest of a callback : the code exchanged, the user found or made, the page with a code (PKCE) or a session.
async fn finish(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    values: &BTreeMap<String, String>,
    state: &State,
    target: &str,
    now: i64,
) -> Result<String> {
    if let Some(error) = values.get("error").filter(|error| !error.is_empty()) {
        return Err(AuthError::oauth(error, values.get("error_description").cloned().unwrap_or_default()));
    }
    let name = state.provider.as_str();
    let provider = settings.providers.get(name).ok_or_else(|| providers::missing(name))?;
    let endpoints = providers::endpoints(name, provider)
        .ok_or_else(|| AuthError::validation(format!("Unsupported provider: {name}")))?;
    let code = values.get("code").filter(|code| !code.is_empty()).ok_or_else(|| {
        AuthError::new(400, "bad_oauth_callback", "OAuth callback with missing authorization code missing")
    })?;
    let callback = provider.redirect_uri.clone().unwrap_or_else(|| format!("{}/callback", settings.issuer));
    let tokens = providers::exchange(&endpoints, provider, code, &callback).await.map_err(|error| {
        tracing::info!(provider = name, %error, "the code of a provider was not exchanged");
        AuthError::unexpected(format!("Unable to exchange external code: {code}"))
    })?;
    let mut data = providers::user_data(name, &endpoints, provider, &tokens).await.map_err(|error| {
        tracing::info!(provider = name, %error, "a provider did not say who its user is");
        AuthError::unexpected("Error getting user profile from external provider")
    })?;
    if name == "apple"
        && let Some(user) = values.get("user")
    {
        providers::apple_user_named(user, &mut data);
    }
    if data.emails.is_empty() && !provider.email_optional {
        return Err(AuthError::unexpected("Error getting user email from external provider"));
    }
    data.settle_email();
    let flow = Some(state.flow_state_id.clone()).filter(|flow| !flow.is_empty());
    let user_id = match &state.linking_target_id {
        Some(target_user) => link(context, target_user, name, &data).await?,
        None => account(context, settings, name, &data, provider.email_optional, now).await?,
    };
    if let Some(flow) = flow {
        let auth_code = uuid::Uuid::new_v4().to_string();
        let ended = context
            .sql(
                "UPDATE auth.flow_state SET auth_code = $2::text, user_id = $3::uuid, provider_access_token = $4::text, \
                 provider_refresh_token = $5::text, auth_code_issued_at = now(), updated_at = now() \
                 WHERE id = $1::uuid AND user_id IS NULL RETURNING id::text",
                &[
                    Some(flow),
                    Some(auth_code.clone()),
                    Some(user_id),
                    Some(tokens.access.clone()),
                    Some(tokens.refresh.clone()),
                ],
            )
            .await
            .map_err(|error| AuthError::oauth("server_error", error.to_string()))?;
        if ended.rows.is_empty() {
            // Another callback with the same state came first.
            return Err(AuthError::new(400, "flow_state_already_used", "State has already been used"));
        }
        return Ok(with_query(target, "code", &auth_code));
    }
    let signed = super::sessions::issue(context, settings, asked, &user_id, "oauth", None, now).await?;
    let session: Value = serde_json::from_slice(&signed.body).unwrap_or(Value::Null);
    let mut fragment = BTreeMap::new();
    let value = |name: &str| match &session[name] {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    for name in ["access_token", "token_type", "expires_in", "expires_at", "refresh_token"] {
        fragment.insert(name.to_owned(), value(name));
    }
    fragment.insert("provider_token".to_owned(), tokens.access.clone());
    if !tokens.refresh.is_empty() {
        fragment.insert("provider_refresh_token".to_owned(), tokens.refresh.clone());
    }
    fragment.insert(MARK.to_owned(), String::new());
    Ok(format!("{target}#{}", go_encode(&fragment)))
}

/// Texts as an array of PostgreSQL (`{"a","b"}`), each quoted and escaped.
#[must_use]
pub fn text_array(items: &[String]) -> String {
    let quoted: Vec<String> =
        items.iter().map(|item| format!("\"{}\"", item.replace('\\', "\\\\").replace('"', "\\\""))).collect();
    format!("{{{}}}", quoted.join(","))
}

/// The domain identities are linked in : one per SSO provider, one for all the others.
fn linking_domain(provider: &str) -> &str {
    if provider.starts_with("sso:") { provider } else { "default" }
}

/// The texts of the first column of an answer.
fn column(answer: &crate::engine::postgres::Rows) -> Vec<String> {
    answer.rows.iter().filter_map(|row| row.first().cloned().flatten()).collect()
}

/// Says the providers of a user's identities in its `app_metadata` (`UpdateAppMetaDataProviders`).
///
/// # Errors
///
/// When the database refused it.
pub(super) async fn update_providers(context: &Context, user_id: &str) -> Result<()> {
    context
        .sql(
            "WITH listed AS (SELECT coalesce(jsonb_agg(provider ORDER BY first), '[]'::jsonb) AS providers FROM \
             (SELECT provider, min(created_at) AS first FROM auth.identities WHERE user_id = $1::uuid GROUP BY provider) p) \
             UPDATE auth.users SET raw_app_meta_data = coalesce(raw_app_meta_data, '{}'::jsonb) \
             || jsonb_build_object('providers', (SELECT providers FROM listed)) \
             || CASE WHEN jsonb_array_length((SELECT providers FROM listed)) > 0 \
                THEN jsonb_build_object('provider', (SELECT providers->0 FROM listed)) ELSE '{}'::jsonb END, \
             updated_at = now() WHERE id = $1::uuid",
            &[Some(user_id.to_owned())],
        )
        .await
        .map(|_| ())
        .map_err(|error| AuthError::database("Database error updating user providers", &error))
}

/// Adds the identity data of a provider to the user's metadata (`UpdateUserMetaData`).
async fn merge_metadata(context: &Context, user_id: &str, data: &Map<String, Value>) -> Result<()> {
    context
        .sql(
            "UPDATE auth.users SET raw_user_meta_data = coalesce(raw_user_meta_data, '{}'::jsonb) || $2::jsonb, \
             updated_at = now() WHERE id = $1::uuid",
            &[Some(user_id.to_owned()), Some(Value::Object(data.clone()).to_string())],
        )
        .await
        .map(|_| ())
        .map_err(|error| AuthError::database("Database error updating user", &error))
}

/// A new identity of a user.
pub(super) async fn add_identity(
    context: &Context,
    user_id: &str,
    provider: &str,
    subject: &str,
    data: &Map<String, Value>,
) -> Result<String> {
    let made = context
        .sql(
            "INSERT INTO auth.identities (id, provider_id, user_id, identity_data, provider, last_sign_in_at, created_at, updated_at) \
             VALUES (gen_random_uuid(), $1::text, $2::uuid, $3::jsonb, $4::text, now(), now(), now()) RETURNING id::text",
            &[
                Some(subject.to_owned()),
                Some(user_id.to_owned()),
                Some(Value::Object(data.clone()).to_string()),
                Some(provider.to_owned()),
            ],
        )
        .await
        .map_err(|error| {
            if error.code() == Some("23505") {
                AuthError::new(422, "identity_already_exists", "Identity is already linked to another user")
            } else {
                AuthError::database("Database error creating identity", &error)
            }
        })?;
    Ok(column(&made).into_iter().next().unwrap_or_default())
}

/// What GoTrue decided for a user of a provider.
enum Decision {
    /// The identity is known : its user.
    Exists(String),
    /// The identity is new, its user is this one.
    Link(String),
    /// A new user.
    Create,
}

/// The user a provider's user signs in as (`createAccountFromExternalIdentity`) : found, linked or made ; confirmed
/// when the provider verified its email.
///
/// # Errors
///
/// Sign-ups off, a banned user, an email nobody verified, what the database refused.
pub(super) async fn account(
    context: &Context,
    settings: &Settings,
    provider: &str,
    data: &UserData,
    email_optional: bool,
    now: i64,
) -> Result<String> {
    let identity_data = data.claims.to_map();
    let subject = data.claims.sub.clone();
    if subject.is_empty() {
        return Err(AuthError::unexpected("Error getting user profile from external provider"));
    }
    let autoconfirm = !settings.email_confirmations;
    let verified: Vec<String> = data
        .emails
        .iter()
        .filter(|email| email.verified || autoconfirm)
        .map(|email| email.email.to_lowercase())
        .collect();
    let mut candidate = data.emails.iter().find(|email| email.primary).cloned().unwrap_or_default();
    candidate.email = candidate.email.to_lowercase();
    let found = context
        .sql(
            "SELECT user_id::text FROM auth.identities WHERE provider_id = $1::text AND provider = $2::text",
            &[Some(subject.clone()), Some(provider.to_owned())],
        )
        .await
        .map_err(|error| AuthError::database("Database error finding identity", &error))?;
    let decision = if let Some(user_id) = column(&found).into_iter().next() {
        Decision::Exists(user_id)
    } else if verified.is_empty() {
        // No verified email : a new user, without an email another user has.
        if !candidate.email.is_empty() {
            let taken = context
                .sql(
                    "SELECT id::text FROM auth.users WHERE lower(email) = $1::text AND NOT coalesce(is_sso_user, false) LIMIT 1",
                    &[Some(candidate.email.clone())],
                )
                .await
                .map_err(|error| AuthError::database("Database error finding user", &error))?;
            if !taken.rows.is_empty() {
                candidate.email.clear();
            }
        }
        Decision::Create
    } else {
        let emails = Some(text_array(&verified));
        let identities = context
            .sql(
                "SELECT provider, user_id::text FROM auth.identities WHERE email = ANY($1::text[])",
                std::slice::from_ref(&emails),
            )
            .await
            .map_err(|error| AuthError::database("Database error finding identities", &error))?;
        let domain = linking_domain(provider);
        let linking: Vec<String> = identities
            .rows
            .iter()
            .filter(|row| row.first().cloned().flatten().is_some_and(|found| linking_domain(&found) == domain))
            .filter_map(|row| row.get(1).cloned().flatten())
            .collect();
        if linking.is_empty() {
            let users_found = if provider.starts_with("sso:") {
                Vec::new()
            } else {
                let answer = context
                    .sql(
                        "SELECT id::text FROM auth.users WHERE lower(email) = ANY($1::text[]) AND NOT coalesce(is_sso_user, false)",
                        std::slice::from_ref(&emails),
                    )
                    .await
                    .map_err(|error| AuthError::database("Database error finding users", &error))?;
                column(&answer)
            };
            match users_found.as_slice() {
                [] => Decision::Create,
                [one] => Decision::Link(one.clone()),
                _ => {
                    return Err(AuthError::unexpected(format!(
                        "Multiple accounts with the same email address in the same linking domain detected: {domain}"
                    )));
                }
            }
        } else if linking.iter().all(|user| *user == linking[0]) {
            Decision::Link(linking[0].clone())
        } else {
            return Err(AuthError::unexpected(format!(
                "Multiple accounts with the same email address in the same linking domain detected: {domain}"
            )));
        }
    };
    let user_id = match decision {
        Decision::Exists(user_id) => {
            context
                .sql(
                    "UPDATE auth.identities SET identity_data = $3::jsonb, last_sign_in_at = now(), updated_at = now() \
                     WHERE provider_id = $1::text AND provider = $2::text",
                    &[
                        Some(subject.clone()),
                        Some(provider.to_owned()),
                        Some(Value::Object(identity_data.clone()).to_string()),
                    ],
                )
                .await
                .map_err(|error| AuthError::database("Database error updating identity", &error))?;
            merge_metadata(context, &user_id, &identity_data).await?;
            update_providers(context, &user_id).await?;
            let user = users::raw_user(context, &user_id)
                .await?
                .ok_or_else(|| AuthError::new(404, "user_not_found", "User not found"))?;
            candidate.email = field(&user, "email").unwrap_or_default().to_owned();
            user_id
        }
        Decision::Link(user_id) => {
            add_identity(context, &user_id, provider, &subject, &identity_data).await?;
            merge_metadata(context, &user_id, &identity_data).await?;
            update_providers(context, &user_id).await?;
            user_id
        }
        Decision::Create => {
            if !settings.signup {
                return Err(AuthError::new(422, "signup_disabled", "Signups not allowed for this instance"));
            }
            let mut app_metadata = Map::new();
            app_metadata.insert("provider".to_owned(), json!(provider));
            app_metadata.insert("providers".to_owned(), json!([provider]));
            let id = users::create(
                context,
                settings,
                users::NewUser {
                    email: Some(candidate.email.clone()).filter(|email| !email.is_empty()),
                    app_metadata,
                    user_metadata: identity_data.clone(),
                    provider: Some(provider.to_owned()),
                    provider_id: Some(subject.clone()),
                    identity_data: identity_data.clone(),
                    sso: provider.starts_with("sso:"),
                    ..users::NewUser::default()
                },
            )
            .await?;
            users::created(context, settings, &id).await?;
            id
        }
    };
    let user = users::raw_user(context, &user_id)
        .await?
        .ok_or_else(|| AuthError::new(404, "user_not_found", "User not found"))?;
    if user.get("_banned").and_then(Value::as_bool).unwrap_or(false) {
        return Err(AuthError::new(403, "user_banned", "User is banned"));
    }
    let has_emails = !(email_optional && candidate.email.is_empty());
    let confirmed = field(&user, "email_confirmed_at").is_some() || field(&user, "phone_confirmed_at").is_some();
    if has_emails && !confirmed {
        keep_only_identity(context, &user_id, provider, &subject).await?;
        if candidate.verified || autoconfirm {
            users::confirm_email(context, &user_id).await?;
        } else {
            if field(&user, "email").is_some() {
                let redirect = &settings.site_url;
                users::send_confirmation(context, settings, &user, MailKind::Confirmation, redirect, now, None).await?;
                return Err(AuthError::new(
                    422,
                    "provider_email_needs_verification",
                    format!(
                        "Unverified email with {provider}. A confirmation email has been sent to your {provider} email"
                    ),
                ));
            }
            return Err(AuthError::new(
                422,
                "provider_email_needs_verification",
                format!("Unverified email with {provider}. Verify the email with {provider} in order to sign in"),
            ));
        }
    }
    Ok(user_id)
}

/// A user whose email is not confirmed keeps only the identity it signs in with, its metadata, and no password
/// unless that identity is its email or its phone (`RemoveUnconfirmedIdentities`).
async fn keep_only_identity(context: &Context, user_id: &str, provider: &str, subject: &str) -> Result<()> {
    context
        .sql(
            "WITH kept AS (SELECT id, identity_data FROM auth.identities WHERE user_id = $1::uuid AND provider = $2::text AND provider_id = $3::text), \
             gone AS (DELETE FROM auth.identities WHERE user_id = $1::uuid AND id NOT IN (SELECT id FROM kept) RETURNING id), \
             reset AS (UPDATE auth.users SET \
                encrypted_password = CASE WHEN $2::text IN ('email', 'phone') THEN encrypted_password ELSE NULL END, \
                raw_user_meta_data = coalesce(raw_user_meta_data, '{}'::jsonb) || coalesce((SELECT identity_data FROM kept), '{}'::jsonb), \
                updated_at = now() WHERE id = $1::uuid RETURNING id) \
             SELECT (SELECT count(*) FROM gone)",
            &[Some(user_id.to_owned()), Some(provider.to_owned()), Some(subject.to_owned())],
        )
        .await
        .map_err(|error| AuthError::database("Error updating user", &error))?;
    update_providers(context, user_id).await
}

/// Links the identity of a provider to a user (`linkIdentityToUser`) : a user without an email takes the one of
/// its identities, an anonymous user is one no more.
///
/// # Errors
///
/// An identity already linked, an email another user has.
pub(super) async fn link(context: &Context, target: &str, provider: &str, data: &UserData) -> Result<String> {
    let identity_data = data.claims.to_map();
    let subject = data.claims.sub.clone();
    let found = context
        .sql(
            "SELECT user_id::text FROM auth.identities WHERE provider_id = $1::text AND provider = $2::text",
            &[Some(subject.clone()), Some(provider.to_owned())],
        )
        .await
        .map_err(|error| AuthError::database("Database error finding identity for linking", &error))?;
    if let Some(owner) = column(&found).into_iter().next() {
        return Err(AuthError::new(
            422,
            "identity_already_exists",
            if owner == target { "Identity is already linked" } else { "Identity is already linked to another user" },
        ));
    }
    add_identity(context, target, provider, &subject, &identity_data).await?;
    context
        .sql(
            "UPDATE auth.users SET email = coalesce(nullif(email, ''), (SELECT i.email FROM auth.identities i \
             WHERE i.user_id = $1::uuid AND coalesce(i.email, '') <> '' ORDER BY i.created_at LIMIT 1)), \
             is_anonymous = false, updated_at = now() WHERE id = $1::uuid",
            &[Some(target.to_owned())],
        )
        .await
        .map_err(|error| {
            if error.code() == Some("23505") {
                AuthError::new(400, "email_exists", "A user with this email address has already been registered")
            } else {
                AuthError::database("Database error updating user email", &error)
            }
        })?;
    update_providers(context, target).await?;
    Ok(target.to_owned())
}

/// `DELETE /user/identities/{id}` : the signed-in user unlinks one of its identities ; it keeps one at least.
///
/// # Errors
///
/// Manual linking off, its last identity, an identity of nobody, an email another user has.
pub(super) async fn unlink(context: &Context, settings: &Settings, caller: &Caller, identity: &str) -> Result<Reply> {
    if !settings.manual_linking {
        return Err(AuthError::new(404, "manual_linking_disabled", "Manual linking is disabled"));
    }
    let user = users::signed_in_user(context, caller).await?;
    if uuid::Uuid::parse_str(identity).is_err() {
        return Err(AuthError::new(404, "validation_failed", "identity_id must be an UUID"));
    }
    let audience = match caller.claims.get("aud") {
        Some(Value::String(one)) => one.clone(),
        Some(Value::Array(many)) => many.first().and_then(Value::as_str).unwrap_or_default().to_owned(),
        _ => String::new(),
    };
    if audience != "authenticated" {
        return Err(AuthError::new(403, "unexpected_audience", "Token audience doesn't match request audience"));
    }
    let identities = user.get("identities").and_then(Value::as_array).cloned().unwrap_or_default();
    if identities.len() <= 1 {
        return Err(AuthError::new(
            422,
            "single_identity_not_deletable",
            "User must have at least 1 identity after unlinking",
        ));
    }
    let Some(gone) = identities.iter().find(|found| found.get("identity_id").and_then(Value::as_str) == Some(identity))
    else {
        return Err(AuthError::new(422, "identity_not_found", "Identity doesn't exist"));
    };
    let user_id = field(&user, "id").unwrap_or_default().to_owned();
    context
        .sql("DELETE FROM auth.identities WHERE id = $1::uuid", &[Some(identity.to_owned())])
        .await
        .map_err(|error| AuthError::database("Database error deleting identity", &error))?;
    if gone.get("provider").and_then(Value::as_str) == Some("phone") {
        context
            .sql(
                "UPDATE auth.users SET phone = NULL, phone_confirmed_at = NULL, updated_at = now() WHERE id = $1::uuid",
                &[Some(user_id.clone())],
            )
            .await
            .map_err(|error| AuthError::database("Database error updating user phone", &error))?;
    } else {
        // An email no identity has any more gives way to the email of another identity.
        context
            .sql(
                "UPDATE auth.users u SET email = coalesce((SELECT i.email FROM auth.identities i WHERE i.user_id = u.id \
                 AND coalesce(i.email, '') <> '' ORDER BY i.created_at LIMIT 1), u.email), updated_at = now() \
                 WHERE u.id = $1::uuid AND coalesce(u.email, '') <> '' AND NOT EXISTS (SELECT 1 FROM auth.identities i \
                 WHERE i.user_id = u.id AND i.email = lower(u.email))",
                &[Some(user_id.clone())],
            )
            .await
            .map_err(|error| {
                if error.code() == Some("23505") {
                    AuthError::new(
                        422,
                        "email_conflict_identity_not_deletable",
                        "Unable to unlink identity due to email conflict",
                    )
                } else {
                    AuthError::database("Database error updating user email", &error)
                }
            })?;
    }
    update_providers(context, &user_id).await?;
    Ok(ok(&json!({})))
}

/// Azure's issuers : `https://login.microsoftonline.com/{tenant}/v2.0`.
fn is_azure(issuer: &str) -> bool {
    issuer
        .strip_prefix("https://login.microsoftonline.com/")
        .and_then(|rest| rest.strip_suffix("/v2.0"))
        .is_some_and(|tenant| !tenant.is_empty() && !tenant.contains('/'))
}

/// `POST /token?grant_type=id_token` : a user signs in with the ID token a provider gave the app (Sign in with Apple,
/// Google One Tap…), checked with the provider's published keys, its audience one of the provider's client ids, its
/// nonce the hash of the one the app gives.
///
/// # Errors
///
/// OAuth errors (`invalid request`, `invalid nonce`), a provider which is not on, what [`account`] refuses.
pub(super) async fn id_token(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    caller: &Caller,
    body: &Map<String, Value>,
    now: i64,
) -> Result<Reply> {
    let token =
        text(body, "id_token").ok_or_else(|| AuthError::oauth("invalid request", "id_token required"))?.to_owned();
    let named = text(body, "provider").unwrap_or_default().to_owned();
    let asked_issuer = text(body, "issuer").unwrap_or_default().to_owned();
    if named.is_empty() && (text(body, "client_id").is_none() || asked_issuer.is_empty()) {
        return Err(AuthError::oauth("invalid request", "provider or client_id and issuer required"));
    }
    let keycloak_url = settings.providers.get("keycloak").and_then(|provider| provider.url.clone()).unwrap_or_default();
    let (kind, issuer) = if named == "apple" || asked_issuer == APPLE {
        ("apple", APPLE.to_owned())
    } else if named == "google" || asked_issuer == GOOGLE {
        ("google", GOOGLE.to_owned())
    } else if named == "azure" || is_azure(&asked_issuer) {
        let issuer = if is_azure(&asked_issuer) {
            asked_issuer.clone()
        } else {
            am_crypto::jws::read_unchecked(&token)
                .and_then(|(_, claims)| claims.get("iss").and_then(Value::as_str).map(str::to_owned))
                .filter(|issuer| is_azure(issuer))
                .ok_or_else(|| AuthError::validation("Unable to detect issuer in ID token for Azure provider"))?
        };
        ("azure", issuer)
    } else if named == "facebook" || asked_issuer == FACEBOOK {
        ("facebook", FACEBOOK.to_owned())
    } else if named == "keycloak"
        || (!keycloak_url.is_empty() && crate::oidc::same_issuer(&asked_issuer, &keycloak_url))
    {
        ("keycloak", keycloak_url.clone())
    } else if named == "kakao" || asked_issuer == KAKAO {
        ("kakao", KAKAO.to_owned())
    } else {
        let shown = if asked_issuer.is_empty() { named.clone() } else { asked_issuer.clone() };
        return Err(AuthError::validation(format!("Custom OIDC provider \"{shown}\" not allowed")));
    };
    let provider = settings.providers.get(kind).ok_or_else(|| {
        AuthError::new(400, "provider_disabled", format!("Provider (issuer \"{issuer}\") is not enabled"))
    })?;
    let discovery = crate::oidc::discover(&issuer).await.map_err(|error| {
        tracing::info!(%issuer, %error, "the keys of an issuer of ID tokens could not be read");
        AuthError::unexpected(format!("Unable to read the OIDC discovery document of {issuer}"))
    })?;
    let mut issuers = vec![discovery.issuer.clone()];
    if kind == "google" {
        issuers.push("accounts.google.com".to_owned());
    }
    let checks = crate::oidc::Checks { issuers, audiences: Vec::new(), now, leeway: 0 };
    let claims = crate::oidc::verify(&token, &discovery.jwks_uri, &checks).await.map_err(|error| {
        tracing::info!(%issuer, %error, "an ID token was refused");
        AuthError::oauth("invalid request", "Bad ID token")
    })?;
    if let Some(access) = text(body, "access_token")
        && let Some(at_hash) = claims.get("at_hash").and_then(Value::as_str)
    {
        let algorithm = am_crypto::jws::read_unchecked(&token)
            .and_then(|(header, _)| header.get("alg").and_then(Value::as_str).map(str::to_owned))
            .unwrap_or_default();
        if !crate::oidc::access_token_matches(&algorithm, access, at_hash) {
            return Err(AuthError::oauth("invalid request", "Bad ID token"));
        }
    }
    let mut data =
        providers::of_id_token(kind, &claims).map_err(|_| AuthError::oauth("invalid request", "Bad ID token"))?;
    data.settle_email();
    if data.claims.sub.is_empty() {
        return Err(AuthError::oauth("invalid request", "Missing sub claim in id_token"));
    }
    let clients: Vec<&str> = provider.client_id.split(',').map(str::trim).filter(|client| !client.is_empty()).collect();
    let audiences = crate::oidc::audiences_of(&claims);
    if !audiences.iter().any(|audience| clients.contains(&audience.as_str())) {
        return Err(AuthError::oauth(
            "invalid request",
            format!("Unacceptable audience in id_token: [{}]", audiences.join(" ")),
        ));
    }
    let token_nonce = claims.get("nonce").and_then(Value::as_str).unwrap_or_default();
    let asked_nonce = text(body, "nonce").unwrap_or_default();
    if !token_nonce.is_empty() && !asked_nonce.is_empty() {
        use sha2::Digest as _;
        let hashed = hex::encode(sha2::Sha256::digest(asked_nonce.as_bytes()));
        if hashed != token_nonce {
            return Err(AuthError::oauth("invalid nonce", "Nonces mismatch"));
        }
    } else if !provider.skip_nonce_check && (token_nonce.is_empty() != asked_nonce.is_empty()) {
        return Err(AuthError::oauth(
            "invalid nonce",
            "Passed nonce and nonce in id_token should either both exist or not.",
        ));
    }
    let linking = body.get("link_identity").and_then(Value::as_bool).unwrap_or(false);
    let user_id = if linking {
        if !settings.manual_linking {
            return Err(AuthError::new(404, "manual_linking_disabled", "Manual linking is disabled"));
        }
        let user = users::signed_in_user(context, caller).await?;
        link(context, field(&user, "id").unwrap_or_default(), kind, &data).await?
    } else {
        account(context, settings, kind, &data, provider.email_optional, now).await?
    };
    super::sessions::issue(context, settings, asked, &user_id, "oauth", None, now).await
}

#[cfg(test)]
#[path = "external_tests.rs"]
mod tests;
