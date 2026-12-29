//! Users of other providers, signed in as GoTrue signs them in : OAuth (`GET /authorize` sends the browser to the
//! provider, which sends it back to `GET|POST /callback`), an ID token a provider gave an app (`POST
//! /token?grant_type=id_token`, `signInWithIdToken`), and the identities a user links and unlinks itself (`GET
//! /user/identities/authorize`, `DELETE /user/identities/{id}`, with `[auth] enable_manual_linking`). A provider is one of
//! the settings (`[auth.external.<name>]`), or one the project made itself ([`super::custom_providers`]).
//!
//! Who signs in is decided as GoTrue decides it (`DetermineAccountLinking`) : the user of the identity, when it is
//! known ; else the one user whose email is one the provider verified ; else a new user. A user whose email is not
//! confirmed yet keeps only the identity it signs in with : who made an account with somebody else's address before
//! them gets nothing of it (`RemoveUnconfirmedIdentities`).
//!
//! A flow is a row of `auth.flow_state` which lives five minutes : its id is the `state` the provider gives back. A client
//! which asks for PKCE gets a code on its page (`?code=`), which `/token?grant_type=pkce` exchanges ; another gets the
//! session in the fragment of its page (`#access_token=…`).

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use super::audit::{self, Actor, Entry};
use super::custom_providers::Custom;
use super::mail::{self, Change, Kind as MailKind};
use super::providers::{self, Endpoints, Tokens, UserData};
use super::users::{self, field};
use super::{AuthError, Provider, Result, Settings, oauth1, ok, text};
use crate::supabase::keys::Caller;
use crate::supabase::{Asked, Context, Reply};

/// How long a flow lives, in seconds (GoTrue : five minutes).
const FLOW_SECONDS: f64 = 300.0;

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

/// A provider somebody signs in with : one of the settings, or one the project made itself (`custom:…`).
struct Chosen {
    /// Its client.
    provider: Provider,
    /// Where it is asked.
    endpoints: Endpoints,
    /// What the project said of its own one.
    custom: Option<Custom>,
}

impl Chosen {
    /// The provider of a name, whatever the size of its letters. `scopes` : the ones of the request.
    ///
    /// # Errors
    ///
    /// Why it is none, in GoTrue's words.
    async fn of(
        context: &Context,
        settings: &Settings,
        name: &str,
        scopes: Option<&str>,
    ) -> std::result::Result<Self, String> {
        let name = name.to_lowercase();
        if name.starts_with(super::custom_providers::PREFIX) {
            let custom = Custom::found(context, &name).await?;
            let (provider, endpoints) = custom.asked(scopes).await?;
            return Ok(Self { provider, endpoints, custom: Some(custom) });
        }
        let provider = settings.providers.get(&name).ok_or_else(|| providers::missing(&name))?.clone();
        let endpoints = providers::endpoints(&name, &provider, scopes)?;
        Ok(Self { provider, endpoints, custom: None })
    }

    /// Where the provider sends the browser back.
    fn callback(&self, settings: &Settings) -> String {
        self.provider.redirect_uri.clone().unwrap_or_else(|| format!("{}/callback", settings.issuer))
    }
}

/// A flow of a browser through a provider, as `auth.flow_state` keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Flow {
    /// Its id : the `state` of the provider.
    id: String,
    /// The provider, as the request named it.
    provider: String,
    /// Where the browser goes back.
    referrer: String,
    /// The code the client gets which asked for PKCE.
    code: Option<String>,
    /// The invitation it accepts (`invite_token`).
    invitation: String,
    /// The user an identity is linked to (`linkIdentity`).
    linking: Option<String>,
    /// The verifier of PKCE the provider asks for (`auth.oauth_client_states`).
    client_state: Option<String>,
    /// The provider may say no email.
    email_optional: bool,
}

/// The parameters of a request to a provider which are the server's to write, whatever the letters of a client's are.
fn is_reserved(parameter: &str) -> bool {
    super::custom_providers::RESERVED.contains(&parameter.to_ascii_lowercase().as_str())
        && !parameter.eq_ignore_ascii_case("nonce")
}

/// Where the browser goes to sign in with a provider (`GetExternalProviderRedirectURL`). `linking` : the user an identity
/// is linked to.
async fn sign_in_page(context: &Context, settings: &Settings, asked: &Asked, linking: Option<&str>) -> Result<String> {
    use base64::Engine as _;
    let query = pairs_of(&asked.query);
    let said = |name: &str| query.get(name).map(String::as_str).filter(|value| !value.is_empty());
    let name = said("provider").unwrap_or_default();
    let chosen = Chosen::of(context, settings, name, said("scopes"))
        .await
        .map_err(|why| AuthError::validation(format!("Unsupported provider: {why}")))?;
    let invitation = said("invite_token").unwrap_or_default().to_owned();
    if !invitation.is_empty() && invited(context, &invitation).await?.is_none() {
        return Err(AuthError::new(404, "user_not_found", "User identified by token not found"));
    }
    let challenge = users::pkce_of(said("code_challenge"), said("code_challenge_method"))?;
    if let Some((_, method)) = &challenge {
        users::known_method(method)?;
    }
    // PKCE between this server and the provider : the verifier stays in the database.
    let verifier = if chosen.endpoints.pkce {
        let mut random = [0_u8; 32];
        getrandom::fill(&mut random).map_err(|error| AuthError::unexpected(format!("no random bytes : {error}")))?;
        Some(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(random))
    } else {
        None
    };
    let flow = Flow {
        id: uuid::Uuid::new_v4().to_string(),
        provider: name.to_owned(),
        referrer: super::redirect_of(settings, asked, &query),
        code: challenge.is_some().then(|| uuid::Uuid::new_v4().to_string()),
        invitation,
        linking: linking.map(str::to_owned),
        client_state: verifier.is_some().then(|| uuid::Uuid::new_v4().to_string()),
        email_optional: chosen.provider.email_optional,
    };
    flow.keep(context, challenge, verifier.as_deref()).await?;
    let callback = chosen.callback(settings);
    if name.eq_ignore_ascii_case("twitter") {
        // (GoTrue sends the browser nowhere when Twitter gives no token.)
        let back = with_query(&callback, "state", &flow.id);
        let token = oauth1::request_token(&chosen.provider, &chosen.endpoints.api, &back).await;
        let token = token.map_err(|error| {
            tracing::info!(%error, "Twitter gave no token to sign in with");
            AuthError::unexpected("Unable to retrieve a request token from the external provider")
        })?;
        return Ok(with_query(&chosen.endpoints.authorize, "oauth_token", &token.token));
    }
    Ok(page_of(&chosen, &callback, name, &query, &flow.id, verifier.as_deref()))
}

/// The address of the sign-in page of a provider : what the settings say of it, then what the client asks (`query`).
fn page_of(
    chosen: &Chosen,
    callback: &str,
    name: &str,
    query: &BTreeMap<String, String>,
    state: &str,
    verifier: Option<&str>,
) -> String {
    use base64::Engine as _;
    let mut parameters: BTreeMap<String, String> = BTreeMap::new();
    let mut give = |name: &str, value: &str| parameters.insert(name.to_owned(), value.to_owned());
    give("client_id", chosen.provider.client());
    give("redirect_uri", callback);
    give("response_type", "code");
    give("state", state);
    if !chosen.endpoints.scopes.is_empty() {
        give("scope", &chosen.endpoints.scopes.join(" "));
    }
    if name.eq_ignore_ascii_case("apple") {
        // Apple sends the name and the email of a user only by a form posted to the callback. (GoTrue's Apple takes no
        // other value of a client.)
        give("response_mode", "form_post");
    } else {
        // What the client asked the provider for is passed on (`access_type`, `prompt`, `redirect_to`…), and wins. Not the
        // token of an invitation : it is good for signing in, and no business of the provider.
        for (key, value) in query {
            match key.as_str() {
                "provider" | "scopes" | "invite_token" => {}
                key if is_reserved(key) => {}
                // (https://workos.com/docs/reference/sso/authorize/get)
                "workos_provider" => drop(give("provider", value)),
                key => drop(give(key, value)),
            }
        }
    }
    if let Some(verifier) = verifier {
        use sha2::Digest as _;
        let digest = sha2::Sha256::digest(verifier.as_bytes());
        give("code_challenge", &base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest));
        give("code_challenge_method", "S256");
    }
    // What the project says of its own provider wins over what a client asks.
    for (name, value) in chosen.custom.iter().flat_map(Custom::authorization_params) {
        give(name, value);
    }
    let joined = if chosen.endpoints.authorize.contains('?') { '&' } else { '?' };
    format!("{}{joined}{}", chosen.endpoints.authorize, go_encode(&parameters))
}

impl Flow {
    /// Writes the flow, and the verifier the provider asks for.
    async fn keep(&self, context: &Context, challenge: Option<(String, String)>, verifier: Option<&str>) -> Result<()> {
        let (challenge, method) = challenge.unzip();
        let filled = |text: &str| (!text.is_empty()).then(|| text.to_owned());
        context
            .sql(
                &format!(
                    "{}, verifier AS (INSERT INTO auth.oauth_client_states (id, provider_type, code_verifier, created_at) \
                     SELECT $9::uuid, $2::text, $10::text, now() WHERE $9::uuid IS NOT NULL) \
                     INSERT INTO auth.flow_state (id, provider_type, code_challenge, code_challenge_method, auth_code, \
                     authentication_method, created_at, updated_at, invite_token, referrer, oauth_client_state_id, linking_target_id, \
                     email_optional) VALUES ($1::uuid, $2::text, $3::text, $4::auth.code_challenge_method, $5::text, 'oauth', now(), \
                     now(), $6::text, $7::text, $9::uuid, $8::uuid, $11::boolean)",
                    super::without_old("flow_state", super::A_DAY_OLD)
                ),
                &[
                    Some(self.id.clone()),
                    Some(self.provider.clone()),
                    challenge,
                    method,
                    self.code.clone(),
                    filled(&self.invitation),
                    filled(&self.referrer),
                    self.linking.clone(),
                    self.client_state.clone(),
                    verifier.map(str::to_owned),
                    Some(self.email_optional.to_string()),
                ],
            )
            .await
            .map(|_| ())
            .map_err(|error| AuthError::database("Error creating flow state", &error))
    }

    /// The flow a provider gives the `state` of back.
    ///
    /// # Errors
    ///
    /// None of this project, one which took too long or was used, a user who went away meanwhile.
    async fn of(context: &Context, state: Option<&str>) -> Result<Self> {
        let state = state.filter(|state| !state.is_empty());
        let state = state.ok_or_else(|| AuthError::new(400, "bad_oauth_callback", "OAuth state parameter missing"))?;
        let bad = |why: &str| AuthError::new(400, "bad_oauth_state", why);
        if uuid::Uuid::parse_str(state).is_err() {
            return Err(bad("OAuth state parameter is invalid"));
        }
        let row = context
            .sql_json(
                "SELECT json_build_object('provider', provider_type, 'referrer', referrer, 'code', auth_code, \
                 'pkce', coalesce(code_challenge, '') <> '', 'used', user_id IS NOT NULL, 'invitation', invite_token, \
                 'linking', linking_target_id, 'target', EXISTS (SELECT 1 FROM auth.users u WHERE u.id = linking_target_id), \
                 'client_state', oauth_client_state_id, 'email_optional', email_optional, \
                 'age', extract(epoch from now() - created_at))::text FROM auth.flow_state WHERE id = $1::uuid",
                &[Some(state.to_owned())],
            )
            .await
            .map_err(|error| AuthError::database("Error loading flow state", &error))?
            .ok_or_else(|| bad("OAuth state not found or expired"))?;
        let text = |name: &str| row[name].as_str().unwrap_or_default().to_owned();
        let flag = |name: &str| row[name].as_bool().unwrap_or(false);
        if row["age"].as_f64().unwrap_or(f64::MAX) > FLOW_SECONDS {
            return Err(bad("OAuth state has expired"));
        }
        if flag("pkce") && flag("used") {
            return Err(AuthError::new(400, "flow_state_already_used", "State has already been used"));
        }
        let linking = Some(text("linking")).filter(|target| !target.is_empty());
        if linking.is_some() && !flag("target") {
            return Err(AuthError::new(422, "user_not_found", "Linking target user not found"));
        }
        Ok(Self {
            id: state.to_owned(),
            provider: text("provider"),
            referrer: text("referrer"),
            code: flag("pkce").then(|| text("code")),
            invitation: text("invitation"),
            linking,
            client_state: Some(text("client_state")).filter(|state| !state.is_empty()),
            email_optional: flag("email_optional"),
        })
    }

    /// The verifier the provider asked for, which is good once.
    async fn verifier(&self, context: &Context, needed: bool) -> Result<Option<String>> {
        let Some(id) = &self.client_state else {
            if needed {
                return Err(AuthError::new(400, "oauth_invalid_state", "OAuth PKCE code verifier missing"));
            }
            return Ok(None);
        };
        let row = context
            .sql_json(
                // (The ones nobody came back with go with it, a day later.)
                "WITH old AS (DELETE FROM auth.oauth_client_states WHERE id IN (SELECT id FROM auth.oauth_client_states \
                   WHERE created_at < now() - interval '24 hours' AND id <> $1::uuid LIMIT 100 FOR UPDATE SKIP LOCKED)), \
                 gone AS (DELETE FROM auth.oauth_client_states WHERE id = $1::uuid RETURNING *) \
                 SELECT json_build_object('provider', provider_type, 'verifier', code_verifier, \
                 'age', extract(epoch from now() - created_at))::text FROM gone",
                &[Some(id.clone())],
            )
            .await
            .map_err(|error| AuthError::database("Failed to find OAuth state", &error))?
            .ok_or_else(|| AuthError::new(422, "oauth_client_state_not_found", "OAuth state not found"))?;
        if row["provider"].as_str() != Some(&self.provider) {
            return Err(AuthError::new(400, "oauth_invalid_state", "OAuth provider mismatch"));
        }
        if row["age"].as_f64().unwrap_or(f64::MAX) > FLOW_SECONDS {
            return Err(AuthError::new(422, "oauth_client_state_expired", "OAuth state expired"));
        }
        Ok(row["verifier"].as_str().map(str::to_owned))
    }
}

/// The user an invitation is of (`invite_token` : the token of the link of its mail), while it is one.
async fn invited(context: &Context, token: &str) -> Result<Option<Value>> {
    let sql = format!(
        "SELECT {}::text FROM auth.one_time_tokens t JOIN auth.users u ON u.id = t.user_id \
         WHERE t.token_hash = $1::text AND t.token_type = 'confirmation_token' LIMIT 1",
        users::user_json_sql()
    );
    context
        .sql_json(&sql, &[Some(token.to_owned())])
        .await
        .map_err(|error| AuthError::database("Database error finding user", &error))
}

/// `GET /authorize?provider=` : the browser goes to the provider's sign-in page.
///
/// # Errors
///
/// A provider which is not on, a code challenge of no known method, an invitation which is none.
pub(super) async fn authorize(context: &Context, settings: &Settings, asked: &Asked) -> Result<Reply> {
    Ok(super::redirect(&sign_in_page(context, settings, asked, None).await?))
}

/// `GET /user/identities/authorize` : the signed-in user links another provider (`linkIdentity`). The browser goes to the
/// provider's sign-in page, or is told where it is (`skip_http_redirect=true`).
///
/// # Errors
///
/// Manual linking off, no user signed in, a provider which is not on.
pub(super) async fn link_authorize(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    caller: &Caller,
) -> Result<Reply> {
    if !settings.manual_linking {
        return Err(AuthError::new(404, "manual_linking_disabled", "Manual linking is disabled"));
    }
    let user = users::signed_in_user(context, caller).await?;
    let address = sign_in_page(context, settings, asked, field(&user, "id")).await?;
    if pairs_of(&asked.query).get("skip_http_redirect").map(String::as_str) == Some("true") {
        return Ok(ok(&json!({ "url": address })));
    }
    Ok(super::redirect(&address))
}

/// `GET|POST /callback` : the provider sends the browser back with a code ; the user signs in and the browser goes
/// to its page. What fails goes there too, said in the query and the fragment. A callback without a state, or with one
/// which is none (any more), goes to the site itself : nothing says which page it left from.
///
/// # Errors
///
/// None : a failure is said to the page.
pub(super) async fn callback(context: &Context, settings: &Settings, asked: &Asked, now: i64) -> Result<Reply> {
    let mut values = pairs_of(&asked.query);
    if asked.method == "POST" {
        // Values of the body win over the query's (`FormValue`).
        values.extend(pairs_of(&String::from_utf8_lossy(&asked.body)));
    }
    let flow = match Flow::of(context, values.get("state").map(String::as_str)).await {
        Ok(flow) => flow,
        Err(error) => {
            let whole = failure_location(&settings.site_url, &error);
            let location = whole.split('#').next().unwrap_or_default();
            let body = super::link_to(location, "See Other");
            return Ok(Reply { status: 303, body, ..super::redirect(location) });
        }
    };
    let target = if flow.referrer.is_empty() { settings.site_url.clone() } else { flow.referrer.clone() };
    match finish(context, settings, asked, &values, &flow, &target, now).await {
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
    // (Go writes a fragment which is written already once more.)
    format!("{base}?{}#{}", go_encode(&values), go_encode(&fragment).replace('%', "%25"))
}

/// The rest of a callback : the user found or made, the page with a code (PKCE) or a session.
async fn finish(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    values: &BTreeMap<String, String>,
    flow: &Flow,
    target: &str,
    now: i64,
) -> Result<String> {
    let (mut data, tokens) = given(context, settings, values, flow, now).await?;
    if data.emails.is_empty() && !flow.email_optional {
        return Err(AuthError::unexpected("Error getting user email from external provider"));
    }
    data.settle_email();
    let name = flow.provider.as_str();
    let account = if let Some(target_user) = &flow.linking {
        Account::linked(link(context, settings, asked, target_user, name, &data, now).await?)
    } else if flow.invitation.is_empty() {
        account(context, settings, asked, name, &data, flow.email_optional, now).await?
    } else {
        accept_invitation(context, &flow.invitation, name, &data).await?
    };
    let user_id = account.id.clone();
    if let Some(code) = &flow.code {
        let ended = context
            .sql(
                "UPDATE auth.flow_state SET user_id = $2::uuid, provider_access_token = $3::text, \
                 provider_refresh_token = $4::text, auth_code_issued_at = now(), updated_at = now() \
                 WHERE id = $1::uuid AND user_id IS NULL RETURNING id::text",
                &[Some(flow.id.clone()), Some(user_id), Some(tokens.access.clone()), Some(tokens.refresh.clone())],
            )
            .await
            .map_err(|error| AuthError::oauth("server_error", error.to_string()))?;
        if ended.rows.is_empty() {
            // Another callback with the same state came first.
            return Err(AuthError::new(400, "flow_state_already_used", "State has already been used"));
        }
        account.note(context, settings).await;
        return Ok(with_query(target, "code", code));
    }
    let signed = super::sessions::issue(context, settings, asked, &user_id, "oauth", None, now).await?;
    account.note(context, settings).await;
    let gone = context.sql("DELETE FROM auth.flow_state WHERE id = $1::uuid", &[Some(flow.id.clone())]).await;
    gone.map_err(|error| AuthError::oauth("server_error", error.to_string()))?;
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

/// What the provider of a flow says of the user it sent back, and its tokens.
async fn given(
    context: &Context,
    settings: &Settings,
    values: &BTreeMap<String, String>,
    flow: &Flow,
    now: i64,
) -> Result<(UserData, Tokens)> {
    let said = |name: &str| values.get(name).map(String::as_str).filter(|value| !value.is_empty());
    let name = flow.provider.to_lowercase();
    let not_one =
        |why: String| AuthError::new(400, "oauth_provider_not_supported", format!("Unsupported provider: {why}"));
    if name == "twitter" {
        let Chosen { provider, endpoints, .. } = Chosen::of(context, settings, &name, None).await.map_err(not_one)?;
        let (token, verifier) = (said("oauth_token"), said("oauth_verifier"));
        let token =
            oauth1::access_token(&provider, &endpoints.api, token.unwrap_or_default(), verifier.unwrap_or_default());
        let token = token.await.map_err(|error| {
            tracing::info!(%error, "Twitter gave no token of a user");
            AuthError::unexpected("Unable to retrieve access token")
        })?;
        let from = format!("{}/1.1/account/verify_credentials.json", endpoints.api);
        let wanted = [("include_email", "true"), ("include_entities", "false"), ("skip_status", "true")];
        let user = oauth1::read(&provider, &from, &wanted, &token).await.map_err(|error| {
            tracing::info!(%error, "Twitter did not say who its user is");
            AuthError::unexpected("Error getting user email from external provider")
        })?;
        return Ok((providers::of_twitter(&user, &from), Tokens { access: token.token, ..Tokens::default() }));
    }
    if let Some(error) = said("error") {
        return Err(AuthError::oauth(error, said("error_description").unwrap_or_default()));
    }
    let code = said("code").ok_or_else(|| {
        AuthError::new(400, "bad_oauth_callback", "OAuth callback with missing authorization code missing")
    })?;
    let chosen = Chosen::of(context, settings, &name, None).await.map_err(not_one)?;
    let verifier = flow.verifier(context, chosen.endpoints.pkce).await?;
    let callback = chosen.callback(settings);
    let with = providers::Exchange {
        client: chosen.provider.client(),
        secret: &chosen.provider.secret,
        code,
        redirect_uri: &callback,
        verifier: verifier.as_deref(),
    };
    let tokens = providers::exchange(&chosen.endpoints, &with).await.map_err(|error| {
        tracing::info!(provider = name, %error, "the code of a provider was not exchanged");
        AuthError::unexpected(format!("Unable to exchange external code: {}", code.chars().take(4).collect::<String>()))
    })?;
    let data = match &chosen.custom {
        Some(custom) => custom.user_data(&chosen.endpoints, &tokens, now).await,
        None => providers::user_data(&name, &chosen.endpoints, &chosen.provider, &tokens, now).await,
    };
    let mut data = data.map_err(|error| {
        tracing::info!(provider = name, %error, "a provider did not say who its user is");
        AuthError::unexpected("Error getting user profile from external provider")
    })?;
    if name == "apple"
        && let Some(user) = said("user")
    {
        providers::apple_user_named(user, &mut data).map_err(|error| AuthError::oauth("server_error", error))?;
    }
    Ok((data, tokens))
}

/// Somebody who was invited signs in with a provider instead (`processInvite`) : theirs is the account the invitation made,
/// when the provider says the address it was sent to.
async fn accept_invitation(context: &Context, token: &str, provider: &str, data: &UserData) -> Result<Account> {
    let user = invited(context, token).await?;
    let mut user = user.ok_or_else(|| AuthError::new(404, "invite_not_found", "Invite not found"))?;
    let email = field(&user, "email").unwrap_or_default();
    if !data.emails.iter().any(|given| given.email == email) {
        return Err(AuthError::validation("Invited email does not match emails from external provider"));
    }
    let id = field(&user, "id").unwrap_or_default().to_owned();
    add_identity(context, &id, provider, &data.claims.sub, &data.claims.to_map()).await?;
    keep_only_identity(context, &id, provider, &data.claims.sub).await?;
    users::confirm(context, &id).await?;
    if let Some(name) = data.claims.to_map().remove("full_name") {
        user["user_metadata"]["full_name"] = name;
    }
    let noted = Entry::of(&Actor::user(&user), audit::INVITE_ACCEPTED, json!({ "provider": provider }));
    Ok(Account { noted: vec![noted], ..Account::linked(id) })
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

/// The user somebody signs in as, and how they came to it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Account {
    /// The id of the user.
    pub id: String,
    /// The user was made now.
    made: bool,
    /// The identity is new to a user who was there.
    linked: bool,
    /// Their email was confirmed now.
    confirmed: bool,
    /// What is noted of it, once they are signed in ([`Account::note`]).
    noted: Vec<Entry>,
}

impl Account {
    /// One to whom a signed-in user linked an identity.
    fn linked(id: String) -> Self {
        Self { id, made: false, linked: true, confirmed: false, noted: Vec::new() }
    }

    /// Notes how they signed in. (Not before they are : Supabase notes nothing of a sign-in which came to nothing.)
    pub(super) async fn note(&self, context: &Context, settings: &Settings) {
        audit::note(context, settings, &self.noted).await;
    }

    /// The answer of a sign-in as GoTrue gives it : the user as it read or wrote them, before what the same request changed.
    fn answered(&self, mut signed: Reply, provider: &str, subject: &str) -> Reply {
        let Ok(mut body) = serde_json::from_slice::<Value>(&signed.body) else { return signed };
        let Some(user) = body.get_mut("user").and_then(Value::as_object_mut) else { return signed };
        if self.made || self.confirmed {
            // (A column the database makes.)
            user.shift_remove("confirmed_at");
        }
        let metadata = user.get("user_metadata").cloned().unwrap_or_default();
        if let Some(identities) = user.get_mut("identities").and_then(Value::as_array_mut) {
            if self.linked {
                identities.retain(|identity| identity["provider"] != *provider || identity["id"] != *subject);
            }
            if self.made
                && let Some(identity) = identities.first_mut()
            {
                // The metadata of a new user and the data of their identity are one and the same until they are read again.
                identity["identity_data"] = metadata;
            }
        }
        signed.body = bytes::Bytes::from(body.to_string());
        signed
    }
}

/// What names an identity in the log.
fn identity_named(id: &str, provider: &str, subject: &str) -> Value {
    json!({ "identity_id": id, "provider": provider, "provider_id": subject })
}

/// Refuses somebody the project shut out.
async fn refuse_banned(context: &Context, user_id: &str) -> Result<()> {
    let sql = "SELECT 1 FROM auth.users WHERE id = $1::uuid AND banned_until > now()";
    let found = context
        .sql(sql, &[Some(user_id.to_owned())])
        .await
        .map_err(|error| AuthError::database("Database error finding user", &error))?;
    if found.rows.is_empty() { Ok(()) } else { Err(AuthError::new(403, "user_banned", "User is banned")) }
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
    asked: &Asked,
    provider: &str,
    data: &UserData,
    email_optional: bool,
    now: i64,
) -> Result<Account> {
    let identity_data = data.claims.to_map();
    let subject = data.claims.sub.clone();
    if subject.is_empty() {
        return Err(AuthError::oauth("server_error", "error missing provider id"));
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
    let (made, linked) = (matches!(decision, Decision::Create), matches!(decision, Decision::Link(_)));
    let mut identity = String::new();
    let user_id = match decision {
        Decision::Exists(user_id) => {
            refuse_banned(context, &user_id).await?;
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
            refuse_banned(context, &user_id).await?;
            identity = add_identity(context, &user_id, provider, &subject, &identity_data).await?;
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
    let mut user = users::raw_user(context, &user_id)
        .await?
        .ok_or_else(|| AuthError::new(404, "user_not_found", "User not found"))?;
    let mut noted = Vec::new();
    if linked {
        let about = identity_named(&identity, provider, &subject);
        noted.push(Entry::of(&Actor::user(&user), audit::IDENTITY_LINKED, about).from(asked));
    }
    let has_emails = !(email_optional && candidate.email.is_empty());
    let confirmed = field(&user, "email_confirmed_at").is_some() || field(&user, "phone_confirmed_at").is_some();
    if has_emails && !confirmed {
        keep_only_identity(context, &user_id, provider, &subject).await?;
        if candidate.verified || autoconfirm {
            users::confirm(context, &user_id).await?;
            user["user_metadata"] = Value::Object(identity_data);
            noted.push(Entry::of(&Actor::user(&user), audit::SIGNED_UP, json!({ "provider": provider })));
        } else {
            // (The identity stays, whoever has to confirm their address first.)
            audit::note(context, settings, &noted).await;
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
    } else {
        noted.push(Entry::of(&Actor::user(&user), audit::LOGIN, json!({ "provider": provider })));
    }
    Ok(Account { id: user_id, made, linked, confirmed: has_emails && !confirmed, noted })
}

/// A user whose email is not confirmed keeps only the identity it signs in with, the metadata of that identity alone, and no
/// password unless that identity is its email or its phone (`RemoveUnconfirmedIdentities`) : somebody else may have written the
/// rest.
async fn keep_only_identity(context: &Context, user_id: &str, provider: &str, subject: &str) -> Result<()> {
    context
        .sql(
            "WITH kept AS (SELECT id, identity_data FROM auth.identities WHERE user_id = $1::uuid AND provider = $2::text AND provider_id = $3::text), \
             gone AS (DELETE FROM auth.identities WHERE user_id = $1::uuid AND id NOT IN (SELECT id FROM kept) RETURNING id), \
             reset AS (UPDATE auth.users SET \
                encrypted_password = CASE WHEN $2::text IN ('email', 'phone') THEN encrypted_password ELSE NULL END, \
                raw_user_meta_data = coalesce((SELECT identity_data FROM kept), '{}'::jsonb), \
                updated_at = now() WHERE id = $1::uuid RETURNING id) \
             SELECT (SELECT count(*) FROM gone)",
            &[Some(user_id.to_owned()), Some(provider.to_owned()), Some(subject.to_owned())],
        )
        .await
        .map_err(|error| AuthError::database("Error updating user", &error))?;
    update_providers(context, user_id).await
}

/// The email a user has by their identities, once one came or one goes.
#[derive(Debug, PartialEq, Eq)]
enum EmailNow {
    /// One of the identities has the email of the user.
    Same,
    /// Another one takes its place (none : an empty text), and whether its provider verified it.
    Other(String, bool),
    /// Each one is the email of another user.
    Taken,
}

/// The email the identities of a user leave them (`UpdateUserEmailFromIdentities`) : one a provider verified before one nobody
/// did, and none at last. `without` : the identity which goes.
async fn email_now(context: &Context, user_id: &str, without: Option<&str>) -> Result<EmailNow> {
    let found = context
        .sql_json(
            "WITH mine AS (SELECT lower(coalesce(i.identity_data->>'email', '')) AS email, i.created_at, i.id, \
               coalesce(i.identity_data->'email_verified' = 'true'::jsonb, false) AS verified \
               FROM auth.identities i WHERE i.user_id = $1::uuid AND ($2::uuid IS NULL OR i.id <> $2::uuid)), \
             free AS (SELECT m.* FROM mine m WHERE m.email = '' OR NOT EXISTS (SELECT 1 FROM auth.users other \
               WHERE lower(other.email) = m.email AND NOT other.is_sso_user AND other.id <> $1::uuid)) \
             SELECT json_build_object('same', (SELECT count(*) FROM mine m, auth.users u WHERE u.id = $1::uuid \
               AND m.email = lower(coalesce(u.email, ''))) > 0, \
             'chosen', (SELECT json_build_object('email', f.email, 'verified', f.verified) FROM free f \
               ORDER BY CASE WHEN f.email = '' THEN 2 WHEN f.verified THEN 0 ELSE 1 END, f.created_at, f.id LIMIT 1))::text",
            &[Some(user_id.to_owned()), without.map(str::to_owned)],
        )
        .await
        .map_err(|error| AuthError::database("Database error updating user email", &error))?
        .unwrap_or_default();
    if found["same"].as_bool().unwrap_or(false) {
        return Ok(EmailNow::Same);
    }
    Ok(match found["chosen"]["email"].as_str() {
        Some(email) => EmailNow::Other(email.to_owned(), found["chosen"]["verified"].as_bool().unwrap_or(false)),
        None => EmailNow::Taken,
    })
}

/// Gives a user the email their identities leave them. Every code and link which was sent before goes. One which nobody
/// verified is not confirmed, unless the project confirms every address.
async fn take_email_now(
    context: &Context,
    settings: &Settings,
    user_id: &str,
    email: &str,
    verified: bool,
) -> Result<()> {
    let confirmed = !email.is_empty() && (verified || !settings.email_confirmations);
    context
        .sql(
            "WITH person AS (UPDATE auth.users SET email = nullif($2::text, ''), \
               email_confirmed_at = CASE WHEN $3::boolean THEN email_confirmed_at END, \
               raw_user_meta_data = CASE WHEN $3::boolean THEN raw_user_meta_data \
                 ELSE coalesce(raw_user_meta_data, '{}'::jsonb) || '{\"email_verified\": false}'::jsonb END, \
               confirmation_token = '', confirmation_sent_at = NULL, recovery_token = '', recovery_sent_at = NULL, \
               email_change = '', email_change_token_current = '', email_change_token_new = '', email_change_sent_at = NULL, \
               email_change_confirm_status = 0, phone_change = '', phone_change_token = '', phone_change_sent_at = NULL, \
               reauthentication_token = '', reauthentication_sent_at = NULL, updated_at = now() WHERE id = $1::uuid RETURNING id) \
             DELETE FROM auth.one_time_tokens WHERE user_id = $1::uuid",
            &[Some(user_id.to_owned()), Some(email.to_owned()), Some(confirmed.to_string())],
        )
        .await
        .map(|_| ())
        .map_err(|error| AuthError::database("Database error updating user email", &error))
}

/// Links the identity of a provider to a user (`linkIdentityToUser`). A user without an email takes the one of the identity,
/// and a guest is one no more, once it is verified : by the provider, else by the mail which is sent now.
///
/// # Errors
///
/// An identity already linked, an email another user has, one nobody verified.
pub(super) async fn link(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    target: &str,
    provider: &str,
    data: &UserData,
    now: i64,
) -> Result<String> {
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
    let identity = add_identity(context, target, provider, &subject, &identity_data).await?;
    let user = users::raw_user(context, target).await?.ok_or_else(|| AuthError::unexpected("the user went away"))?;
    let about = identity_named(&identity, provider, &subject);
    let noted = [Entry::of(&Actor::user(&user), audit::IDENTITY_LINKED, about).from(asked)];
    if field(&user, "email").is_none() {
        match email_now(context, target, None).await? {
            EmailNow::Same => {}
            EmailNow::Other(email, verified) => take_email_now(context, settings, target, &email, verified).await?,
            EmailNow::Taken => {
                // (Nothing was linked, as in GoTrue's transaction.)
                let sql = "DELETE FROM auth.identities WHERE user_id = $1::uuid AND provider = $2::text AND provider_id = $3::text";
                let _ = context.sql(sql, &[Some(target.to_owned()), Some(provider.to_owned()), Some(subject)]).await;
                let said = "A user with this email address has already been registered";
                return Err(AuthError::new(400, "email_exists", said));
            }
        }
        if !data.claims.email_verified {
            let user = users::raw_user(context, target).await?.unwrap_or(user);
            let redirect = &settings.site_url;
            users::send_confirmation(context, settings, &user, MailKind::Confirmation, redirect, now, None).await?;
            audit::note(context, settings, &noted).await;
            let said = format!(
                "Unverified email with {provider}. A confirmation email has been sent to your {provider} email"
            );
            return Err(AuthError::new(422, "email_not_confirmed", said));
        }
        users::confirmed_by_provider(context, target).await?;
    }
    update_providers(context, target).await?;
    audit::note(context, settings, &noted).await;
    let change = Change { provider, ..Change::default() };
    mail::notify(context, settings, MailKind::IdentityLinked, target, change).await;
    Ok(target.to_owned())
}

/// `DELETE /user/identities/{id}` : the signed-in user unlinks one of its identities ; it keeps one at least.
///
/// # Errors
///
/// Manual linking off, its last identity, an identity of nobody, an email another user has.
pub(super) async fn unlink(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    caller: &Caller,
    identity: &str,
) -> Result<Reply> {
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
    let provider = gone.get("provider").and_then(Value::as_str).unwrap_or_default();
    let by_phone = provider == "phone";
    let email = if by_phone { EmailNow::Same } else { email_now(context, &user_id, Some(identity)).await? };
    if email == EmailNow::Taken {
        let said = "Unable to unlink identity due to email conflict";
        return Err(AuthError::new(422, "email_conflict_identity_not_deletable", said));
    }
    context
        .sql("DELETE FROM auth.identities WHERE id = $1::uuid", &[Some(identity.to_owned())])
        .await
        .map_err(|error| AuthError::database("Database error deleting identity", &error))?;
    if by_phone {
        context
            .sql(
                "UPDATE auth.users SET phone = NULL, phone_confirmed_at = NULL, updated_at = now() WHERE id = $1::uuid",
                &[Some(user_id.clone())],
            )
            .await
            .map_err(|error| AuthError::database("Database error updating user phone", &error))?;
    }
    if let EmailNow::Other(email, verified) = email {
        take_email_now(context, settings, &user_id, &email, verified).await?;
    }
    update_providers(context, &user_id).await?;
    let about = identity_named(identity, provider, gone["id"].as_str().unwrap_or_default());
    let noted = Entry::of(&Actor::user(&user), audit::IDENTITY_UNLINKED, about).from(asked);
    audit::note(context, settings, &[noted]).await;
    // (The address they had is told : the one of another identity may have taken its place.)
    let change = Change { provider, to: Some(field(&user, "email").unwrap_or_default()), ..Change::default() };
    mail::notify(context, settings, MailKind::IdentityUnlinked, &user_id, change).await;
    Ok(ok(&json!({})))
}

/// Who may have signed an ID token of the request, and what is asked of it (`getProvider`).
struct Expected {
    /// The provider its user signs in with.
    provider: String,
    /// Its issuer.
    issuer: String,
    /// The clients it may be made for.
    clients: Vec<String>,
    skip_nonce_check: bool,
    email_optional: bool,
}

impl Expected {
    /// Of a request : by the name of a provider, or by an issuer and a client.
    async fn of(context: &Context, settings: &Settings, body: &Map<String, Value>, token: &str) -> Result<Self> {
        use providers::{APPLE, FACEBOOK, GOOGLE, KAKAO, OTHER_APPLE, SNAPCHAT, VERCEL, is_azure};
        let said = |name: &str| body.get(name).and_then(Value::as_str).unwrap_or_default();
        let (named, asked) = (said("provider"), said("issuer"));
        // The issuer the token says it is of, for the two which have several.
        let detected = |whose: &str| {
            let read = am_crypto::jws::read_unchecked(token);
            let issuer =
                read.map(|(_, claims)| claims.get("iss").and_then(Value::as_str).unwrap_or_default().to_owned());
            issuer.ok_or_else(|| {
                AuthError::validation(format!("Unable to detect issuer in ID token for {whose} provider"))
            })
        };
        let is_its = |issuer: String| {
            if asked.is_empty() || asked == issuer {
                Ok(issuer)
            } else {
                Err(AuthError::validation("Provided issuer does not match ID token issuer"))
            }
        };
        let keycloak = settings.providers.get("keycloak").and_then(|keycloak| keycloak.url.clone()).unwrap_or_default();
        let is_apple = |issuer: &str| issuer == APPLE || issuer == OTHER_APPLE;
        let (kind, issuer) = if named == "apple" || is_apple(asked) {
            let issuer = detected("Apple")?;
            if !is_apple(&issuer) {
                let said = "Detected ID token issuer is not an Apple ID token issuer";
                return Err(AuthError::validation(said));
            }
            ("apple", is_its(issuer)?)
        } else if named == "google" || asked == GOOGLE {
            ("google", GOOGLE.to_owned())
        } else if named == "azure" || is_azure(asked) {
            let issuer = detected("Azure")?;
            let of_azure = ["https://login.microsoftonline.com/", "https://sts.windows.net/"];
            if !of_azure.iter().any(|start| issuer.starts_with(start)) {
                let said = "Detected ID token issuer is not an Azure ID token issuer";
                return Err(AuthError::validation(said));
            }
            ("azure", is_its(issuer)?)
        } else if named == "facebook" || asked == FACEBOOK {
            ("facebook", FACEBOOK.to_owned())
        } else if named == "keycloak" || (!keycloak.is_empty() && asked == keycloak) {
            ("keycloak", keycloak)
        } else if named == "kakao" || asked == KAKAO {
            ("kakao", KAKAO.to_owned())
        } else if named == "vercel_marketplace" || asked == VERCEL {
            ("vercel_marketplace", VERCEL.to_owned())
        } else if named == "snapchat" || asked == SNAPCHAT {
            ("snapchat", SNAPCHAT.to_owned())
        } else if named.starts_with(super::custom_providers::PREFIX) {
            return Self::of_custom(context, named).await;
        } else {
            let shown = crate::supabase::tokens::go_quote(named);
            return Err(AuthError::validation(format!("Custom OIDC provider {shown} not allowed")));
        };
        let provider = settings.providers.get(kind).ok_or_else(|| {
            AuthError::new(400, "provider_disabled", format!("Provider (issuer \"{issuer}\") is not enabled"))
        })?;
        Ok(Self {
            provider: kind.to_owned(),
            issuer,
            clients: provider.clients().map(str::to_owned).collect(),
            // (Facebook's Limited Login has no nonce which could be checked.)
            skip_nonce_check: provider.skip_nonce_check || kind == "facebook",
            email_optional: provider.email_optional,
        })
    }

    /// One the project made itself.
    async fn of_custom(context: &Context, name: &str) -> Result<Self> {
        let shown = crate::supabase::tokens::go_quote(name);
        let custom = Custom::read(context, name).await?;
        let custom = custom.ok_or_else(|| AuthError::validation(format!("Custom provider {shown} not found")))?;
        if !custom.enabled {
            let said = format!("Custom provider {shown} is disabled");
            return Err(AuthError::new(400, "provider_disabled", said));
        }
        if !custom.is_oidc() {
            return Err(AuthError::validation(format!("Provider {shown} is not an OIDC provider")));
        }
        let issuer = custom.issuer.clone();
        let issuer = issuer.ok_or_else(|| AuthError::validation(format!("OIDC provider {shown} missing issuer")))?;
        let clients = std::iter::once(custom.client_id.clone()).chain(custom.acceptable_client_ids.clone()).collect();
        Ok(Self {
            provider: name.to_owned(),
            issuer,
            clients,
            skip_nonce_check: custom.skip_nonce_check,
            email_optional: custom.email_optional,
        })
    }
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
    now: i64,
) -> Result<Reply> {
    let body = super::params::of(asked, &super::params::ID_TOKEN_GRANT)?;
    let invalid = |why: &str| AuthError::oauth("invalid request", why);
    let token = text(&body, "id_token").ok_or_else(|| invalid("id_token required"))?.to_owned();
    if text(&body, "provider").is_none() && (text(&body, "client_id").is_none() || text(&body, "issuer").is_none()) {
        return Err(invalid("provider or client_id and issuer required"));
    }
    let linking = body.get("link_identity").and_then(Value::as_bool).unwrap_or(false);
    let linked = if linking {
        let user = users::signed_in_user(context, caller).await?;
        field(&user, "id").map(str::to_owned)
    } else {
        None
    };
    let expected = Expected::of(context, settings, &body, &token).await?;
    let discovery = crate::oidc::discover(&expected.issuer).await.map_err(|error| {
        tracing::info!(issuer = expected.issuer, %error, "the keys of an issuer of ID tokens could not be read");
        AuthError::unexpected("Unexpected failure, please check server logs for more information")
    })?;
    let is_apple = expected.provider == "apple";
    let checks = crate::oidc::Checks {
        issuers: if is_apple { Vec::new() } else { providers::issuers_of(&discovery.issuer) },
        audiences: Vec::new(),
        access_token: text(&body, "access_token").map(str::to_owned),
        now,
    };
    let bad = || AuthError::oauth("invalid request", "Bad ID token");
    let claims = crate::oidc::verify(&token, &discovery, &checks).await.map_err(|error| {
        tracing::info!(issuer = expected.issuer, %error, "an ID token was refused");
        bad()
    })?;
    let mut data = providers::of_id_token(&claims).map_err(|_| bad())?;
    data.settle_email();
    if claims.get("sub").and_then(Value::as_str).is_none_or(str::is_empty) {
        return Err(invalid("Missing sub claim in id_token"));
    }
    let audiences = crate::oidc::audiences_of(&claims);
    if !audiences.iter().any(|audience| !audience.is_empty() && expected.clients.contains(audience)) {
        return Err(invalid(&format!("Unacceptable audience in id_token: [{}]", audiences.join(" "))));
    }
    if !expected.skip_nonce_check {
        let of_token = claims.get("nonce").and_then(Value::as_str).unwrap_or_default();
        let given = body.get("nonce").and_then(Value::as_str).unwrap_or_default();
        if of_token.is_empty() != given.is_empty() {
            return Err(invalid("Passed nonce and nonce in id_token should either both exist or not."));
        }
        use sha2::Digest as _;
        if !given.is_empty() && hex::encode(sha2::Sha256::digest(given.as_bytes())) != of_token {
            return Err(AuthError::oauth("invalid nonce", "Nonces mismatch"));
        }
    }
    let provider = expected.provider.as_str();
    let account = match linked {
        Some(user) => Account::linked(link(context, settings, asked, &user, provider, &data, now).await?),
        None => account(context, settings, asked, provider, &data, expected.email_optional, now).await?,
    };
    let signed = super::sessions::issue(context, settings, asked, &account.id, "oauth", None, now).await?;
    account.note(context, settings).await;
    Ok(account.answered(signed, provider, &data.claims.sub))
}

#[cfg(test)]
#[path = "external_tests.rs"]
mod tests;
