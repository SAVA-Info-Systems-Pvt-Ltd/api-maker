//! Auth as an OAuth 2.1 server (`[auth.oauth_server]`) : other programs sign the project's users in, an MCP client first
//! of all. A program registers itself (or an admin registers it), sends the browser to `/oauth/authorize`, the project's own
//! page asks the user (`supabase.auth.oauth`), and the code it comes back with is exchanged at `/oauth/token` : always with
//! PKCE. The tables are GoTrue's (`auth.oauth_clients`, `auth.oauth_authorizations`, `auth.oauth_consents`), the answers
//! and the errors too.
//!
//! A session a program was given holds its id and its scopes ; its access tokens say them (`client_id`, `scope`), so a
//! policy of the database can tell them apart. Such a token reads the user (`GET /user`, `/oauth/userinfo`) and calls the
//! project's data ; it changes nothing of the account ([`super::users::signed_in_user`]).

use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use base64::Engine as _;
use bytes::Bytes;
use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use sha2::Digest as _;

use super::audit::{self, Actor, Entry};
use super::external::with_query;
use super::users::{self, field, ts};
use super::{AuthError, Result, Settings, ip_of, no_method, nowhere, ok, redirect, redirects, sessions};
use crate::supabase::keys::Caller;
use crate::supabase::{Asked, Context, Reply, SqlError};

/// The scopes there are.
const SCOPES: [&str; 5] = ["openid", "profile", "email", "phone", "offline_access"];
/// What is asked for when a request names no scope.
const DEFAULT_SCOPE: &str = "email";
/// The ways a program proves who it is.
const AUTH_METHODS: [&str; 3] = ["none", "client_secret_basic", "client_secret_post"];
/// How a session of a program was made (`amr`).
const METHOD: &str = "oauth_provider/authorization_code";
/// How many programs an address registers in [`REGISTRATIONS_IN`], on a server of the internet.
const MOST_REGISTRATIONS: u32 = 30;
/// See [`MOST_REGISTRATIONS`].
const REGISTRATIONS_IN: Duration = Duration::from_secs(300);

/// Where a program looks for the settings of an issuer whose address has a path (RFC 8414, 3.1) : before that path.
pub(super) const OAUTH_AT_THE_ROOT: &str = "/.well-known/oauth-authorization-server/auth/v1";
/// The same for OpenID Connect.
pub(super) const OPENID_AT_THE_ROOT: &str = "/.well-known/openid-configuration/auth/v1";

/// Whether a path is one of those, which stand outside of `/auth/v1`.
#[must_use]
pub fn is_at_the_root(path: &str) -> bool {
    matches!(path, OAUTH_AT_THE_ROOT | OPENID_AT_THE_ROOT)
}

/// `[auth.oauth_server]` of the settings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OAuthServer {
    /// `enabled`.
    pub enabled: bool,
    /// `allow_dynamic_registration` : a program registers itself.
    pub registration: bool,
    /// `authorization_url_path` : the page of the project's site which asks the user.
    pub path: String,
}

impl OAuthServer {
    /// The settings of a project.
    pub(super) fn of(project: &am_supabase::config::Project) -> Self {
        Self {
            enabled: project.flag("auth.oauth_server.enabled").unwrap_or(false),
            registration: project.flag("auth.oauth_server.allow_dynamic_registration").unwrap_or(false),
            path: project.text("auth.oauth_server.authorization_url_path").unwrap_or_default().trim().to_owned(),
        }
    }
}

fn database(what: &'static str) -> impl Fn(SqlError) -> AuthError {
    move |error| AuthError::database(what, &error)
}

fn disabled() -> AuthError {
    AuthError::new(404, "feature_disabled", "OAuth server is disabled")
}

/// `GET /.well-known/openid-configuration` and `GET /.well-known/oauth-authorization-server` : where everything is, and
/// what it takes. The second one is there only while the server is on.
pub(super) fn metadata(settings: &Settings, of_oauth: bool) -> Result<Reply> {
    let server = &settings.oauth_server;
    if of_oauth && !server.enabled {
        return Err(disabled());
    }
    let issuer = settings.token_issuer.trim_end_matches('/');
    let mut body = json!({
        "issuer": settings.token_issuer,
        "authorization_endpoint": format!("{issuer}/oauth/authorize"),
        "token_endpoint": format!("{issuer}/oauth/token"),
        "jwks_uri": format!("{issuer}/.well-known/jwks.json"),
        "userinfo_endpoint": format!("{issuer}/oauth/userinfo"),
        "registration_endpoint": format!("{issuer}/oauth/clients/register"),
        "scopes_supported": SCOPES,
        "response_types_supported": ["code"],
        "response_modes_supported": ["query"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "subject_types_supported": ["public"],
        "id_token_signing_alg_values_supported": ["RS256", "HS256", "ES256", "ES384", "ES512"],
        "token_endpoint_auth_methods_supported": ["client_secret_basic", "client_secret_post", "none"],
        "claims_supported": [
            "sub", "aud", "iss", "exp", "iat", "auth_time", "nonce", "email", "email_verified", "phone_number",
            "phone_number_verified", "name", "picture", "preferred_username", "updated_at"
        ],
        "code_challenge_methods_supported": ["S256", "plain"],
    });
    if let Some(body) = body.as_object_mut().filter(|_| !server.enabled || !server.registration) {
        body.shift_remove("registration_endpoint");
    }
    let mut reply = ok(&body);
    reply.headers.push(("cache-control".to_owned(), "public, max-age=600".to_owned()));
    Ok(reply)
}

/// `/oauth/…` : what a program calls, without a key of the project, and what the page of the project calls for the user.
pub(super) async fn route(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    rest: &str,
    now: i64,
) -> Result<Reply> {
    if !settings.oauth_server.enabled {
        return Err(disabled());
    }
    let parts: Vec<&str> = rest.trim_matches('/').split('/').collect();
    match (asked.method.as_str(), parts.as_slice()) {
        ("POST", ["clients", "register"]) => register_itself(context, settings, asked).await,
        ("GET", ["authorize"]) => authorize(context, settings, asked).await,
        ("POST", ["token"]) => token(context, settings, asked, now).await,
        ("GET", ["userinfo"]) => userinfo(context, &user_token_of(context, asked, now)?).await,
        ("GET", ["authorizations", id]) => {
            let user = users::signed_in_user(context, &user_token_of(context, asked, now)?).await?;
            asked_of_the_user(context, settings, asked, id, &user).await
        }
        ("POST", ["authorizations", id, "consent"]) => {
            let user = users::signed_in_user(context, &user_token_of(context, asked, now)?).await?;
            decide(context, settings, asked, id, &user).await
        }
        (
            _,
            ["clients", "register"]
            | ["authorize" | "token" | "userinfo"]
            | ["authorizations", _]
            | ["authorizations", _, "consent"],
        ) => Ok(no_method()),
        _ => Ok(nowhere(&asked.path)),
    }
}

/// The caller of a path which takes a user's token alone : a program has no key of the project.
fn user_token_of(context: &Context, asked: &Asked, now: i64) -> Result<Caller> {
    let mut with_key = Asked { body: Bytes::new(), ..asked.clone() };
    if asked.header("apikey").is_none() {
        with_key.headers.push(("apikey".to_owned(), context.keys.anon_key.clone()));
    }
    super::caller_of(context, &with_key, now)
}

/// Whether a token was given to a program (its `client_id`).
pub(super) fn is_of_a_program(caller: &Caller) -> bool {
    caller.claims.get("client_id").and_then(Value::as_str).is_some_and(|client| !client.is_empty())
}

/// What a token of a program is told where it may not go.
pub(super) fn not_for_programs() -> AuthError {
    AuthError::new(403, "no_authorization", "OAuth client access tokens are not allowed to access this endpoint")
}

/// The scopes of a text, one after the other.
fn scopes_of(text: &str) -> Vec<&str> {
    text.split(' ').map(str::trim).filter(|scope| !scope.is_empty()).collect()
}

// ---------------------------------------------------------------------------------------------- the programs (clients)

/// What a program says of itself, at its registration or at a change of it.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Said {
    redirect_uris: Option<Vec<String>>,
    client_type: Option<String>,
    token_endpoint_auth_method: Option<String>,
    grant_types: Option<Vec<String>>,
    client_name: Option<String>,
    client_uri: Option<String>,
    logo_uri: Option<String>,
}

fn said_of(asked: &Asked) -> Result<Said> {
    serde_json::from_slice(&asked.body).map_err(|_| AuthError::new(400, "bad_json", "Invalid JSON body"))
}

/// The scheme of an address, and what follows `scheme:`.
fn scheme_of(address: &str) -> Option<(String, &str)> {
    let (scheme, rest) = address.split_once(':')?;
    let first = scheme.chars().next()?;
    let taken = first.is_ascii_alphabetic()
        && scheme.chars().all(|letter| letter.is_ascii_alphanumeric() || matches!(letter, '+' | '-' | '.'));
    taken.then(|| (scheme.to_ascii_lowercase(), rest))
}

/// Whether an address may be one a program has its users sent back to, else why not.
fn check_redirect(address: &str) -> std::result::Result<(), String> {
    let fail = |why: &str| Err(why.to_owned());
    if address.is_empty() {
        return fail("redirect URI cannot be empty");
    }
    if address.chars().any(char::is_control) {
        return fail("invalid URL format");
    }
    let (address, fragment) = address.split_once('#').unwrap_or((address, ""));
    let host = |rest: &str| {
        let authority = rest.strip_prefix("//")?.split(['/', '?']).next()?.rsplit('@').next()?.to_owned();
        (!authority.is_empty()).then_some(authority)
    };
    let Some((scheme, host)) = scheme_of(address).and_then(|(scheme, rest)| Some((scheme, host(rest)?))) else {
        return fail("must have scheme and host");
    };
    if ["javascript", "data", "file", "vbscript", "about", "blob"].contains(&scheme.as_str()) {
        return Err(format!("scheme '{scheme}' is not allowed for security reasons"));
    }
    let name = match host.strip_prefix('[') {
        Some(number) => number.split(']').next().unwrap_or_default(),
        None => host.split(':').next().unwrap_or_default(),
    };
    if scheme == "http" && !["localhost", "127.0.0.1", "::1"].contains(&name) {
        return fail("HTTP scheme only allowed for localhost");
    }
    if !fragment.is_empty() {
        return fail("fragment not allowed in redirect URI");
    }
    Ok(())
}

fn check_redirects(addresses: &[String], required: bool) -> std::result::Result<(), String> {
    if addresses.is_empty() {
        return Err(if required { "redirect_uris is required" } else { "redirect_uris cannot be empty" }.to_owned());
    }
    if addresses.len() > 10 {
        return Err("redirect_uris cannot exceed 10 items".to_owned());
    }
    addresses
        .iter()
        .try_for_each(|uri| check_redirect(uri).map_err(|why| format!("invalid redirect_uri '{uri}': {why}")))
}

fn check_grants(grants: &[String]) -> std::result::Result<(), String> {
    if grants.is_empty() {
        return Err("grant_types cannot be empty".to_owned());
    }
    if grants.iter().any(|grant| grant != "authorization_code" && grant != "refresh_token") {
        return Err("grant_types must only contain 'authorization_code' and/or 'refresh_token'".to_owned());
    }
    Ok(())
}

/// The name, the site and the logo of a program : what the user is shown.
fn check_shown(said: &Said) -> std::result::Result<(), String> {
    if said.client_name.as_ref().is_some_and(|name| name.len() > 1024) {
        return Err("client_name cannot exceed 1024 characters".to_owned());
    }
    for (name, address) in [("client_uri", &said.client_uri), ("logo_uri", &said.logo_uri)] {
        let Some(address) = address.as_deref().filter(|address| !address.is_empty()) else { continue };
        if address.len() > 2048 {
            return Err(format!("{name} cannot exceed 2048 characters"));
        }
        let readable = !address.chars().any(char::is_control)
            && (address.starts_with('/') || scheme_of(address).is_some_and(|(_, rest)| rest.starts_with('/')));
        if !readable {
            return Err(format!("{name} must be a valid URL"));
        }
    }
    Ok(())
}

/// The kind of program a way to prove who it is means.
fn kind_of(method: &str) -> &'static str {
    if method == "none" { "public" } else { "confidential" }
}

/// Checks a registration, and gives the kind of the program and how it proves who it is.
fn check(said: &Said) -> std::result::Result<(String, String), String> {
    check_redirects(said.redirect_uris.as_deref().unwrap_or_default(), true)?;
    if let Some(grants) = said.grant_types.as_deref().filter(|grants| !grants.is_empty()) {
        check_grants(grants)?;
    }
    check_shown(said)?;
    let given = |value: &Option<String>| value.clone().filter(|value| !value.is_empty());
    let (kind, method) = (given(&said.client_type), given(&said.token_endpoint_auth_method));
    if kind.as_deref().is_some_and(|kind| kind != "public" && kind != "confidential") {
        return Err("client_type must be 'public' or 'confidential'".to_owned());
    }
    if method.as_deref().is_some_and(|method| !AUTH_METHODS.contains(&method)) {
        return Err(format!("token_endpoint_auth_method must be one of: [{}]", AUTH_METHODS.join(" ")));
    }
    if let (Some(kind), Some(method)) = (&kind, &method)
        && kind != kind_of(method)
    {
        return Err(format!(
            "client_type '{kind}' is inconsistent with token_endpoint_auth_method '{method}' (expected client_type '{}')",
            kind_of(method)
        ));
    }
    let kind = kind.unwrap_or_else(|| method.as_deref().map_or("confidential", kind_of).to_owned());
    let method = method.unwrap_or_else(|| if kind == "public" { "none" } else { "client_secret_basic" }.to_owned());
    Ok((kind, method))
}

/// A secret of a program, and what is kept of it.
fn new_secret() -> (String, String) {
    let mut bytes = [0_u8; 32];
    let _ = getrandom::fill(&mut bytes);
    let secret = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes);
    let kept = kept_of(&secret);
    (secret, kept)
}

fn kept_of(text: &str) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(sha2::Sha256::digest(text.as_bytes()))
}

/// The JSON of the program of the row `c`.
fn client_sql() -> String {
    format!(
        "json_build_object('client_id', c.id, 'client_type', c.client_type, 'redirect_uris', c.redirect_uris, \
         'token_endpoint_auth_method', c.token_endpoint_auth_method, 'grant_types', c.grant_types, \
         'client_name', coalesce(c.client_name, ''), 'client_uri', coalesce(c.client_uri, ''), \
         'logo_uri', coalesce(c.logo_uri, ''), 'registration_type', c.registration_type, \
         'created_at', {}, 'updated_at', {}, '_secret', coalesce(c.client_secret_hash, ''))",
        ts("c.created_at"),
        ts("c.updated_at")
    )
}

/// The program of an id, when it is registered.
async fn client_of(context: &Context, id: &str) -> Result<Option<Value>> {
    let sql = format!(
        "SELECT {}::text FROM auth.oauth_clients c WHERE c.id = $1::uuid AND c.deleted_at IS NULL",
        client_sql()
    );
    context.sql_json(&sql, &[Some(id.to_owned())]).await.map_err(database("Error loading OAuth client"))
}

/// The values of a list the table keeps with commas between them.
fn listed(client: &Value, name: &str) -> Vec<String> {
    field(client, name).into_iter().flat_map(|text| text.split(',')).map(str::to_owned).collect()
}

/// The fields of a program, as GoTrue has them.
const PROGRAM: [&str; 13] = [
    "client_id",
    "client_secret",
    "client_type",
    "redirect_uris",
    "token_endpoint_auth_method",
    "grant_types",
    "response_types",
    "client_name",
    "client_uri",
    "logo_uri",
    "registration_type",
    "created_at",
    "updated_at",
];

/// A program as GoTrue answers it ; its secret only when it was just made.
fn present(client: &Value, secret: Option<&str>) -> Value {
    let mut out = client.clone();
    if let Value::Object(map) = &mut out {
        map.retain(|name, value| !name.starts_with('_') && value != "");
        for name in ["redirect_uris", "grant_types"] {
            map.insert(name.to_owned(), json!(listed(client, name)));
        }
        map.insert("response_types".to_owned(), json!(["code"]));
        if let Some(secret) = secret {
            map.insert("client_secret".to_owned(), json!(secret));
        }
    }
    users::go_times(&mut out);
    users::in_order(&mut out, &PROGRAM);
    out
}

fn created(body: &Value) -> Reply {
    Reply { status: 201, ..ok(body) }
}

/// The programs each address registered lately.
static REGISTERED: LazyLock<Mutex<HashMap<String, (Instant, u32)>>> = LazyLock::new(Mutex::default);

/// Whether an address registered too many programs : anybody may call the registration, and each one is a row.
fn too_many(address: &str, now: Instant) -> bool {
    let mut registered = REGISTERED.lock();
    registered.retain(|_, (since, _)| now.duration_since(*since) < REGISTRATIONS_IN);
    let (_, count) = registered.entry(address.to_owned()).or_insert((now, 0));
    *count += 1;
    *count > MOST_REGISTRATIONS
}

/// `POST /oauth/clients/register` : a program registers itself (RFC 7591).
async fn register_itself(context: &Context, settings: &Settings, asked: &Asked) -> Result<Reply> {
    if !settings.local && too_many(&ip_of(asked), Instant::now()) {
        return Err(AuthError::new(429, "over_request_rate_limit", "Request rate limit reached"));
    }
    if !settings.oauth_server.registration {
        return Err(AuthError::new(
            403,
            "oauth_dynamic_client_registration_disabled",
            "Dynamic client registration is not enabled",
        ));
    }
    register(context, asked, "dynamic").await
}

async fn register(context: &Context, asked: &Asked, registration: &str) -> Result<Reply> {
    let said = said_of(asked)?;
    // GoTrue says the status of the error in its text here.
    let (kind, method) = check(&said).map_err(|why| AuthError::validation(format!("400: {why}")))?;
    let secret = (kind == "confidential").then(new_secret);
    let grants = said.grant_types.filter(|grants| !grants.is_empty());
    let grants = grants.unwrap_or_else(|| vec!["authorization_code".to_owned(), "refresh_token".to_owned()]);
    let sql = format!(
        "WITH c AS (INSERT INTO auth.oauth_clients (id, client_secret_hash, registration_type, redirect_uris, grant_types, \
         client_name, client_uri, logo_uri, client_type, token_endpoint_auth_method, created_at, updated_at) \
         VALUES (gen_random_uuid(), $1::text, $2::text::auth.oauth_registration_type, $3::text, $4::text, nullif($5::text, ''), \
         nullif($6::text, ''), nullif($7::text, ''), $8::text::auth.oauth_client_type, $9::text, now(), now()) RETURNING *) \
         SELECT {}::text FROM c",
        client_sql()
    );
    let values = [
        secret.as_ref().map(|(_, kept)| kept.clone()),
        Some(registration.to_owned()),
        Some(said.redirect_uris.unwrap_or_default().join(",")),
        Some(grants.join(",")),
        Some(said.client_name.unwrap_or_default()),
        Some(said.client_uri.unwrap_or_default()),
        Some(said.logo_uri.unwrap_or_default()),
        Some(kind),
        Some(method),
    ];
    let failed = database("failed to create OAuth client");
    let client = context.sql_json(&sql, &values).await.map_err(failed)?.unwrap_or(Value::Null);
    Ok(created(&present(&client, secret.as_ref().map(|(secret, _)| secret.as_str()))))
}

/// `/admin/oauth/clients…` : the programs, for the service role.
pub(super) async fn admin(context: &Context, settings: &Settings, asked: &Asked, rest: &str) -> Result<Reply> {
    if !settings.oauth_server.enabled {
        return Err(disabled());
    }
    let parts: Vec<&str> = rest.trim_matches('/').split('/').collect();
    let method = asked.method.as_str();
    let [ref clients @ .., last] = parts[..] else { return Err(AuthError::new(404, "not_found", "Not Found")) };
    match (method, clients, last) {
        ("POST", [], "clients") => return register(context, asked, "manual").await,
        ("GET", [], "clients") => {
            let sql = format!(
                "SELECT coalesce(json_agg({} ORDER BY c.created_at DESC), '[]')::text FROM auth.oauth_clients c \
                 WHERE c.deleted_at IS NULL",
                client_sql()
            );
            let failed = database("Error listing OAuth clients");
            let found = context.sql_json(&sql, &[]).await.map_err(failed)?;
            let clients: Vec<Value> =
                found.iter().filter_map(Value::as_array).flatten().map(|client| present(client, None)).collect();
            return Ok(ok(&if clients.is_empty() { json!({}) } else { json!({ "clients": clients }) }));
        }
        _ => {}
    }
    let (id, action) = match parts[..] {
        ["clients", id] => (id, None),
        ["clients", id, action] => (id, Some(action)),
        _ => return Err(AuthError::new(404, "not_found", "Not Found")),
    };
    if uuid::Uuid::parse_str(id).is_err() {
        return Err(AuthError::validation("invalid client_id format"));
    }
    let missing = || AuthError::new(404, "oauth_client_not_found", "OAuth client not found");
    let client = client_of(context, id).await?.ok_or_else(missing)?;
    match (method, action) {
        ("GET", None) => Ok(ok(&present(&client, None))),
        ("PUT", None) => update(context, id, &client, said_of(asked)?).await,
        ("DELETE", None) => {
            context
                .sql(
                    "UPDATE auth.oauth_clients SET deleted_at = now(), updated_at = now() WHERE id = $1::uuid",
                    &[Some(id.to_owned())],
                )
                .await
                .map_err(database("Error deleting OAuth client"))?;
            Ok(Reply { status: 204, headers: Vec::new(), body: Bytes::new() })
        }
        ("POST", Some("regenerate_secret")) => {
            if field(&client, "client_type") != Some("confidential") {
                return Err(AuthError::validation("Cannot regenerate secret for public client"));
            }
            let (secret, kept) = new_secret();
            let sql = format!(
                "WITH c AS (UPDATE auth.oauth_clients SET client_secret_hash = $2::text, updated_at = now() \
                 WHERE id = $1::uuid RETURNING *) SELECT {}::text FROM c",
                client_sql()
            );
            let failed = database("Error regenerating OAuth client secret");
            let client = context.sql_json(&sql, &[Some(id.to_owned()), Some(kept)]).await.map_err(failed)?;
            Ok(ok(&present(&client.ok_or_else(missing)?, Some(&secret))))
        }
        _ => Err(AuthError::new(404, "not_found", "Not Found")),
    }
}

/// `PUT /admin/oauth/clients/{id}` : what is given changes, the rest stays.
async fn update(context: &Context, id: &str, client: &Value, said: Said) -> Result<Reply> {
    let nothing = said.redirect_uris.is_none()
        && said.grant_types.is_none()
        && said.client_name.is_none()
        && said.client_uri.is_none()
        && said.logo_uri.is_none()
        && said.token_endpoint_auth_method.is_none();
    if nothing {
        return Err(AuthError::validation("No fields provided for update"));
    }
    if let Some(addresses) = &said.redirect_uris {
        check_redirects(addresses, false).map_err(AuthError::validation)?;
    }
    if let Some(grants) = &said.grant_types {
        check_grants(grants).map_err(AuthError::validation)?;
    }
    check_shown(&said).map_err(AuthError::validation)?;
    if let Some(method) = said.token_endpoint_auth_method.as_deref() {
        if !AUTH_METHODS.contains(&method) {
            return Err(AuthError::validation(format!(
                "invalid token_endpoint_auth_method: must be one of [{}]",
                AUTH_METHODS.join(" ")
            )));
        }
        let kind = field(client, "client_type").unwrap_or_default();
        if kind_of(method) != kind {
            let taken = if kind == "public" { "none" } else { "client_secret_basic client_secret_post" };
            return Err(AuthError::validation(format!(
                "token_endpoint_auth_method '{method}' is not valid for client_type '{kind}'; valid methods: [{taken}]"
            )));
        }
    }
    let sql = format!(
        "WITH c AS (UPDATE auth.oauth_clients SET redirect_uris = coalesce($2::text, redirect_uris), \
         grant_types = coalesce($3::text, grant_types), \
         client_name = CASE WHEN $4::text IS NULL THEN client_name ELSE nullif($4::text, '') END, \
         client_uri = CASE WHEN $5::text IS NULL THEN client_uri ELSE nullif($5::text, '') END, \
         logo_uri = CASE WHEN $6::text IS NULL THEN logo_uri ELSE nullif($6::text, '') END, \
         token_endpoint_auth_method = coalesce($7::text, token_endpoint_auth_method), updated_at = now() \
         WHERE id = $1::uuid RETURNING *) SELECT {}::text FROM c",
        client_sql()
    );
    let values = [
        Some(id.to_owned()),
        said.redirect_uris.map(|addresses| addresses.join(",")),
        said.grant_types.map(|grants| grants.join(",")),
        said.client_name,
        said.client_uri,
        said.logo_uri,
        said.token_endpoint_auth_method,
    ];
    let failed = database("Error updating OAuth client");
    let client = context.sql_json(&sql, &values).await.map_err(failed)?;
    let missing = || AuthError::new(404, "oauth_client_not_found", "OAuth client not found");
    Ok(ok(&present(&client.ok_or_else(missing)?, None)))
}

// ------------------------------------------------------------------------------------- the request, and what the user says

/// What is wrong with a request to sign in, once the program and its address are known : the browser is sent back with it.
fn check_request(scope: &str, query: &BTreeMap<String, String>) -> std::result::Result<(), String> {
    let of = |name: &str| query.get(name).map(String::as_str).unwrap_or_default();
    let fail = |why: &str| Err(why.to_owned());
    if !matches!(of("response_type"), "" | "code") {
        return fail("only response_type=code is supported");
    }
    let scopes = scopes_of(scope);
    if scopes.is_empty() {
        return fail("scope parameter cannot be empty");
    }
    if let Some(unknown) = scopes.iter().find(|scope| !SCOPES.contains(scope)) {
        return Err(format!("unsupported scope: {unknown}"));
    }
    let resource = of("resource");
    if !resource.is_empty() {
        if resource.chars().any(char::is_control) {
            return fail("resource must be a valid URI");
        }
        if scheme_of(resource).is_none() {
            return fail("resource must be an absolute URI");
        }
        let (address, fragment) = resource.split_once('#').unwrap_or((resource, ""));
        if !fragment.is_empty() {
            return fail("resource must not include a fragment component");
        }
        if address.split_once('?').is_some_and(|(_, query)| !query.is_empty()) {
            return fail("resource must not include a query component");
        }
    }
    let (challenge, method) = (of("code_challenge"), of("code_challenge_method").to_ascii_lowercase());
    if challenge.is_empty() || method.is_empty() {
        return fail("PKCE flow requires both code_challenge and code_challenge_method");
    }
    if method != "s256" && method != "plain" {
        return fail("code_challenge_method must be 'S256' or 'plain'");
    }
    if !(43..=128).contains(&challenge.len()) {
        return fail("code_challenge must be between 43 and 128 characters");
    }
    Ok(())
}

/// The address a program's user goes back to with an error.
fn sent_back(address: &str, error: &str, why: &str, state: &str) -> String {
    let address = with_query(&with_query(address, "error", error), "error_description", why);
    if state.is_empty() { address } else { with_query(&address, "state", state) }
}

/// The address a program's user goes back to with their code.
fn sent_back_with_code(address: &str, code: &str, state: &str) -> String {
    let address = with_query(address, "code", code);
    if state.is_empty() { address } else { with_query(&address, "state", state) }
}

/// The id of a request to sign in, as the page of the project gets it : 32 letters and digits.
fn request_id() -> String {
    const LETTERS: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
    let mut bytes = [0_u8; 32];
    let _ = getrandom::fill(&mut bytes);
    bytes.iter().map(|byte| char::from(LETTERS[usize::from(*byte % 32)])).collect()
}

/// `GET /oauth/authorize` : a program sends the browser of a user here ; the request is kept, and the browser goes on to
/// the page of the project which asks the user.
async fn authorize(context: &Context, settings: &Settings, asked: &Asked) -> Result<Reply> {
    let query = super::query_of(asked);
    let of = |name: &str| query.get(name).map(String::as_str).unwrap_or_default();
    let (id, address, state) = (of("client_id"), of("redirect_uri"), of("state"));
    // Until the address is known to be the program's, nobody is sent there.
    for (name, value) in [("client_id", id), ("redirect_uri", address)] {
        if value.is_empty() {
            return Err(AuthError::validation(format!("{name} is required")));
        }
    }
    let unknown = |why: &str| AuthError::new(400, "oauth_client_not_found", why);
    if uuid::Uuid::parse_str(id).is_err() {
        return Err(unknown("invalid client_id format"));
    }
    let client = client_of(context, id).await?.ok_or_else(|| unknown("invalid client_id"))?;
    if !listed(&client, "redirect_uris").iter().any(|registered| registered == address) {
        return Err(AuthError::validation("invalid redirect_uri"));
    }
    let scope = if of("scope").is_empty() { DEFAULT_SCOPE } else { of("scope") };
    if let Err(why) = check_request(scope, &query) {
        return Ok(redirect(&sent_back(address, "invalid_request", &why, state)));
    }
    let failed = |why: &str| Ok(redirect(&sent_back(address, "server_error", why, state)));
    let request = request_id();
    let given = |name: &str| Some(of(name).to_owned()).filter(|value| !value.is_empty());
    let values = [
        Some(request.clone()),
        Some(id.to_owned()),
        Some(address.to_owned()),
        Some(scope.to_owned()),
        given("state"),
        given("resource"),
        given("code_challenge"),
        Some(of("code_challenge_method").to_ascii_lowercase()),
        given("nonce"),
    ];
    // Requests nobody answered go a day later.
    let kept = context
        .sql(
            "WITH old AS (DELETE FROM auth.oauth_authorizations WHERE id IN (SELECT id FROM auth.oauth_authorizations \
               WHERE status = 'pending' AND expires_at < now() - interval '1 day' LIMIT 100 FOR UPDATE SKIP LOCKED)) \
             INSERT INTO auth.oauth_authorizations (id, authorization_id, client_id, redirect_uri, scope, state, resource, \
             code_challenge, code_challenge_method, nonce, response_type, status, created_at, expires_at) \
             VALUES (gen_random_uuid(), $1::text, $2::uuid, $3::text, $4::text, $5::text, $6::text, $7::text, \
             $8::text::auth.code_challenge_method, $9::text, 'code', 'pending', now(), now() + interval '10 minutes')",
            &values,
        )
        .await;
    if let Err(error) = kept {
        tracing::debug!(%error, "a request to sign in was not kept");
        return failed("error creating authorization");
    }
    let page = &settings.oauth_server.path;
    if page.is_empty() {
        return failed("oauth authorization path not configured");
    }
    let page = format!("{}/{}", settings.site_url, page.trim_start_matches('/'));
    Ok(redirect(&format!("{page}?authorization_id={request}")))
}

/// The page which asks the user must be the project's : a browser says where a request comes from.
fn check_origin(settings: &Settings, asked: &Asked) -> Result<()> {
    match asked.header("origin").filter(|origin| !origin.is_empty()) {
        Some(origin) if !redirects::allowed(&settings.site_url, &settings.redirect_urls, origin) => {
            Err(AuthError::validation("unauthorized request origin"))
        }
        _ => Ok(()),
    }
}

fn no_request() -> AuthError {
    AuthError::new(404, "oauth_authorization_not_found", "authorization not found")
}

/// A request to sign in which still waits for the user : one whose time is over is none.
async fn request_of(context: &Context, id: &str, over: &str) -> Result<Value> {
    let found = context
        .sql_json(
            "WITH over AS (UPDATE auth.oauth_authorizations SET status = 'expired' \
               WHERE authorization_id = $1::text AND status = 'pending' AND expires_at <= now()) \
             SELECT json_build_object('client_id', client_id, 'user_id', user_id, 'redirect_uri', redirect_uri, \
             'scope', scope, 'state', coalesce(state, ''), 'pending', status = 'pending')::text \
             FROM auth.oauth_authorizations WHERE authorization_id = $1::text AND expires_at > now()",
            &[Some(id.to_owned())],
        )
        .await
        .map_err(database("error finding authorization"))?
        .ok_or_else(no_request)?;
    if found.get("pending") != Some(&Value::Bool(true)) {
        return Err(AuthError::validation(over));
    }
    Ok(found)
}

/// Approves a request of a user, and gives its code ; `None` when it was answered meanwhile. `keep_consent` : what the
/// user said yes to is kept, so that they are not asked again for the same program and scopes.
async fn approve(context: &Context, id: &str, user_id: &str, keep_consent: bool) -> Result<Option<String>> {
    let code = uuid::Uuid::new_v4().to_string();
    let approved = context
        .sql(
            "WITH approved AS (UPDATE auth.oauth_authorizations SET status = 'approved', approved_at = now(), \
               authorization_code = $3::text WHERE authorization_id = $1::text AND user_id = $2::uuid AND status = 'pending' \
               RETURNING user_id, client_id, scope), \
             consent AS (INSERT INTO auth.oauth_consents (id, user_id, client_id, scopes, granted_at) \
               SELECT gen_random_uuid(), user_id, client_id, regexp_replace(trim(scope), ' +', ' ', 'g'), now() FROM approved \
               WHERE $4::text = 'yes' \
               ON CONFLICT (user_id, client_id) DO UPDATE SET scopes = excluded.scopes, granted_at = now(), revoked_at = NULL) \
             SELECT client_id::text FROM approved",
            &[
                Some(id.to_owned()),
                Some(user_id.to_owned()),
                Some(code.clone()),
                Some(if keep_consent { "yes" } else { "no" }.to_owned()),
            ],
        )
        .await
        .map_err(database("error approving authorization"))?;
    Ok((!approved.rows.is_empty()).then_some(code))
}

/// `GET /oauth/authorizations/{id}` : what the page of the project shows the user. The first user who opens it is the
/// one it is for ; when they said yes to the program before, for the same scopes, the browser goes on at once.
async fn asked_of_the_user(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    id: &str,
    user: &Value,
) -> Result<Reply> {
    check_origin(settings, asked)?;
    let user_id = field(user, "id").unwrap_or_default();
    let request = request_of(context, id, "authorization request cannot be processed").await?;
    let client_id = field(&request, "client_id").unwrap_or_default().to_owned();
    let mut taken = false;
    if field(&request, "user_id").is_none() {
        let mine = context
            .sql(
                "UPDATE auth.oauth_authorizations SET user_id = $2::uuid \
                 WHERE authorization_id = $1::text AND user_id IS NULL AND status = 'pending' RETURNING '1'",
                &[Some(id.to_owned()), Some(user_id.to_owned())],
            )
            .await
            .map_err(database("error finding authorization"))?;
        taken = !mine.rows.is_empty();
        if !taken {
            return Err(no_request());
        }
    } else if field(&request, "user_id") != Some(user_id) {
        return Err(no_request());
    }
    let scope = field(&request, "scope").unwrap_or_default();
    if taken {
        let consent = context
            .sql(
                "SELECT scopes FROM auth.oauth_consents WHERE user_id = $1::uuid AND client_id = $2::uuid AND revoked_at IS NULL",
                &[Some(user_id.to_owned()), Some(client_id.clone())],
            )
            .await
            .map_err(database("error finding active OAuth consent"))?;
        let given = consent.rows.first().and_then(|row| row.first().cloned().flatten()).unwrap_or_default();
        let given = scopes_of(&given);
        if !given.is_empty() && scopes_of(scope).iter().all(|scope| given.contains(scope)) {
            let code = approve(context, id, user_id, false).await?.ok_or_else(no_request)?;
            let (address, state) = (field(&request, "redirect_uri"), field(&request, "state"));
            let url = sent_back_with_code(address.unwrap_or_default(), &code, state.unwrap_or_default());
            return Ok(ok(&json!({ "redirect_url": url })));
        }
    }
    let client = client_of(context, &client_id).await?.ok_or_else(no_request)?;
    Ok(ok(&json!({
        "authorization_id": id,
        "redirect_uri": field(&request, "redirect_uri"),
        "client": shown(&client),
        "user": { "id": user_id, "email": field(user, "email").unwrap_or_default() },
        "scope": scope,
    })))
}

/// A program as the user is shown it.
fn shown(client: &Value) -> Value {
    let mut out = Map::new();
    for (name, of) in [("id", "client_id"), ("name", "client_name"), ("uri", "client_uri"), ("logo_uri", "logo_uri")] {
        if let Some(value) = field(client, of) {
            out.insert(name.to_owned(), json!(value));
        }
    }
    Value::Object(out)
}

/// `POST /oauth/authorizations/{id}/consent` : the user said yes (`approve`) or no (`deny`).
async fn decide(context: &Context, settings: &Settings, asked: &Asked, id: &str, user: &Value) -> Result<Reply> {
    check_origin(settings, asked)?;
    let body: Value =
        serde_json::from_slice(&asked.body).map_err(|_| AuthError::new(400, "bad_json", "invalid JSON body"))?;
    let action = body.get("action").and_then(Value::as_str).unwrap_or_default();
    if action != "approve" && action != "deny" {
        return Err(AuthError::validation("action must be 'approve' or 'deny'"));
    }
    let user_id = field(user, "id").unwrap_or_default();
    let over = || AuthError::validation("authorization request is no longer pending");
    let request = request_of(context, id, &over().message).await?;
    if field(&request, "user_id") != Some(user_id) {
        return Err(no_request());
    }
    let address = field(&request, "redirect_uri").unwrap_or_default();
    let state = field(&request, "state").unwrap_or_default();
    let url = if action == "approve" {
        let code = approve(context, id, user_id, true).await?.ok_or_else(over)?;
        sent_back_with_code(address, &code, state)
    } else {
        let denied = context
            .sql(
                "UPDATE auth.oauth_authorizations SET status = 'denied' \
                 WHERE authorization_id = $1::text AND user_id = $2::uuid AND status = 'pending' RETURNING '1'",
                &[Some(id.to_owned()), Some(user_id.to_owned())],
            )
            .await
            .map_err(database("error denying authorization"))?;
        if denied.rows.is_empty() {
            return Err(over());
        }
        sent_back(address, "access_denied", "User denied the request", state)
    };
    Ok(ok(&json!({ "redirect_url": url })))
}

// ------------------------------------------------------------------------------------------------------------ the tokens

/// The fields of a request to `/oauth/token` : a form, or JSON.
struct Fields {
    values: BTreeMap<String, String>,
    of_json: bool,
}

impl Fields {
    fn of(asked: &Asked) -> std::result::Result<Self, &'static str> {
        let kind = asked.header("content-type").unwrap_or_default();
        if kind.contains("application/json") {
            let Ok(Value::Object(body)) = serde_json::from_slice(&asked.body) else {
                return Err("failed to parse JSON body");
            };
            let mut values = BTreeMap::new();
            for (name, value) in body {
                match value {
                    Value::String(text) => drop(values.insert(name, text)),
                    Value::Null => {}
                    _ => return Err("failed to parse JSON body"),
                }
            }
            return Ok(Self { values, of_json: true });
        }
        let mut values = BTreeMap::new();
        let form = if kind.contains("application/x-www-form-urlencoded") {
            String::from_utf8_lossy(&asked.body).into_owned()
        } else {
            String::new()
        };
        // The body first, then the address.
        for text in [form.as_str(), asked.query.as_str()] {
            for (name, value) in am_supabase::rest::parse::pairs(text) {
                values.entry(name).or_insert(value);
            }
        }
        Ok(Self { values, of_json: false })
    }

    fn get(&self, name: &str) -> &str {
        self.values.get(name).map(String::as_str).unwrap_or_default()
    }
}

/// The program which calls `/oauth/token` : its id and its secret come in `Authorization: Basic` or in the body, the way it
/// registered.
async fn program_of(
    context: &Context,
    asked: &Asked,
    fields: &std::result::Result<Fields, &'static str>,
) -> Result<Value> {
    let invalid = |why: String| AuthError::new(400, "invalid_credentials", why);
    let wrong = |why: &str| invalid(format!("Invalid client credentials: {why}"));
    let (id, secret, method) =
        if let Some(basic) = asked.header("authorization").and_then(|value| value.strip_prefix("Basic ")) {
            let decoded = base64::engine::general_purpose::STANDARD.decode(basic.trim());
            let decoded = decoded.map_err(|_| wrong("invalid basic auth encoding"))?;
            let decoded = String::from_utf8_lossy(&decoded).into_owned();
            let (id, secret) = decoded.split_once(':').ok_or_else(|| wrong("invalid basic auth format"))?;
            (id.to_owned(), secret.to_owned(), "client_secret_basic")
        } else {
            let fields = fields.as_ref().map_err(|why| wrong(why))?;
            let (id, secret) = (fields.get("client_id").to_owned(), fields.get("client_secret").to_owned());
            if id.is_empty() {
                return Err(wrong("client_id is required"));
            }
            let method = if secret.is_empty() { "none" } else { "client_secret_post" };
            (id, secret, method)
        };
    if uuid::Uuid::parse_str(&id).is_err() {
        return Err(invalid("Invalid client_id format".to_owned()));
    }
    let client = client_of(context, &id).await?.ok_or_else(|| invalid("Invalid client credentials".to_owned()))?;
    let registered = field(&client, "token_endpoint_auth_method").unwrap_or_default();
    if registered != method {
        return Err(invalid(format!(
            "invalid authentication method: client is registered for '{registered}' but '{method}' was used"
        )));
    }
    if field(&client, "client_type") == Some("public") {
        return Ok(client);
    }
    if secret.is_empty() {
        return Err(invalid("confidential clients must provide client_secret".to_owned()));
    }
    let kept = field(&client, "_secret").unwrap_or_default();
    if kept.is_empty() || !am_crypto::hash::same_secret(kept.as_bytes(), kept_of(&secret).as_bytes()) {
        return Err(invalid("invalid client credentials".to_owned()));
    }
    Ok(client)
}

/// `POST /oauth/token` : a code for tokens, or a refresh token for new ones.
async fn token(context: &Context, settings: &Settings, asked: &Asked, now: i64) -> Result<Reply> {
    let fields = Fields::of(asked);
    let client = program_of(context, asked, &fields).await?;
    let fields = fields.map_err(|_| AuthError::oauth("invalid_request", "Invalid JSON body"))?;
    let grant = fields.get("grant_type");
    if grant.is_empty() {
        return Err(AuthError::oauth("invalid_request", "grant_type is required"));
    }
    if !listed(&client, "grant_types").iter().any(|taken| taken.trim() == grant) {
        let why = format!("Client is not allowed to use grant type: {grant}");
        return Err(AuthError::oauth("unsupported_grant_type", why));
    }
    let client_id = field(&client, "client_id").unwrap_or_default();
    if grant == "refresh_token" {
        let refresh = fields.get("refresh_token");
        if refresh.is_empty() {
            let why = "refresh_token is required for refresh_token grant";
            return Err(AuthError::oauth("invalid_request", why));
        }
        let signed = sessions::refresh_grant(context, settings, asked, refresh, Some(client_id), now).await?;
        return Ok(for_a_program(signed, None));
    }
    exchange(context, settings, asked, client_id, &fields, now).await
}

/// The answer of a sign-in as a program gets it : the tokens, and nothing of the user.
fn for_a_program(mut signed: Reply, id_token: Option<String>) -> Reply {
    let body: Value = serde_json::from_slice(&signed.body).unwrap_or(Value::Null);
    let mut out = Map::new();
    for name in ["access_token", "expires_in", "refresh_token", "token_type"] {
        out.insert(name.to_owned(), body.get(name).cloned().unwrap_or(Value::Null));
    }
    if let Some(id_token) = id_token {
        out.insert("id_token".to_owned(), json!(id_token));
    }
    out.sort_keys();
    signed.body = Bytes::from(Value::Object(out).to_string());
    signed
}

/// Whether the verifier of a program is the one of the challenge it began with, else why not.
fn check_verifier(challenge: &str, method: &str, verifier: &str) -> std::result::Result<(), &'static str> {
    if challenge.is_empty() {
        return Ok(());
    }
    if verifier.is_empty() {
        return Err("code_verifier is required when PKCE challenge is present");
    }
    let computed = if method == "plain" { verifier.to_owned() } else { kept_of(verifier) };
    if am_crypto::hash::same_secret(challenge.as_bytes(), computed.as_bytes()) {
        Ok(())
    } else {
        Err("code challenge does not match previously saved code verifier")
    }
}

/// `grant_type=authorization_code` : the code of a request the user approved, once.
async fn exchange(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    client_id: &str,
    fields: &Fields,
    now: i64,
) -> Result<Reply> {
    let invalid = |why: &str| AuthError::oauth("invalid_grant", why);
    let code = fields.get("code");
    if code.is_empty() {
        return Err(AuthError::oauth("invalid_request", "code is required for authorization_code grant"));
    }
    let request = context
        .sql_json(
            "SELECT json_build_object('id', id, 'client_id', client_id, 'user_id', user_id, 'redirect_uri', redirect_uri, \
             'scope', scope, 'resource', coalesce(resource, ''), 'challenge', coalesce(code_challenge, ''), \
             'method', code_challenge_method, 'nonce', coalesce(nonce, ''), 'over', expires_at <= now())::text \
             FROM auth.oauth_authorizations WHERE authorization_code = $1::text AND status = 'approved'",
            &[Some(code.to_owned())],
        )
        .await
        .map_err(database("Error finding authorization code"))?
        .ok_or_else(|| invalid("Invalid authorization code"))?;
    let of = |name: &str| field(&request, name).unwrap_or_default();
    if request.get("over") == Some(&Value::Bool(true)) {
        return Err(invalid("Authorization code has expired"));
    }
    if of("client_id") != client_id {
        return Err(invalid("Authorization code was not issued for this client"));
    }
    // GoTrue reads the resource of a JSON body only.
    let resource = if fields.of_json { fields.get("resource") } else { "" };
    if !resource.is_empty() && resource != of("resource") {
        return Err(invalid("Authorization code resource does not match the resource parameter"));
    }
    let address = fields.get("redirect_uri");
    if !address.is_empty() && address != of("redirect_uri") {
        return Err(invalid("Invalid redirect_uri"));
    }
    check_verifier(of("challenge"), of("method"), fields.get("code_verifier"))
        .map_err(|why| invalid(&format!("PKCE verification failed: {why}")))?;
    let user_id = field(&request, "user_id").ok_or_else(|| invalid("Authorization code has no associated user"))?;
    let gone = || invalid("User not found for authorization code");
    let user = users::raw_user(context, user_id).await?.ok_or_else(gone)?;
    if user.get("_banned").and_then(Value::as_bool).unwrap_or(false) {
        return Err(AuthError::oauth("access_denied", "User is banned"));
    }
    // A code is good once : of two requests at once, one takes it.
    let taken = context
        .sql("DELETE FROM auth.oauth_authorizations WHERE id = $1::uuid RETURNING '1'", &[Some(of("id").to_owned())])
        .await
        .map_err(database("Error exchanging authorization code"))?;
    if taken.rows.is_empty() {
        return Err(invalid("Invalid authorization code"));
    }
    let scope = of("scope");
    let signed = sessions::issue_to_program(context, settings, asked, user_id, METHOD, client_id, scope, now).await?;
    let about = json!({ "client_id": client_id, "provider_type": "oauth_provider_authorization_code" });
    audit::note(context, settings, &[Entry::of(&Actor::user(&user), audit::LOGIN, about)]).await;
    if !scopes_of(scope).contains(&"openid") {
        return Ok(for_a_program(signed, None));
    }
    let user = users::raw_user(context, user_id).await?.ok_or_else(gone)?;
    let claims = id_claims(&settings.token_issuer, &user, client_id, of("nonce"), &scopes_of(scope), now);
    let id_token = context
        .keys
        .signing
        .sign(&claims)
        .map_err(|error| AuthError::unexpected(format!("Error generating ID token: {error}")))?;
    Ok(for_a_program(signed, Some(id_token)))
}

/// A time of a user, in seconds.
fn epoch(user: &Value, name: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(field(user, name)?).ok().map(|time| time.timestamp()).filter(|time| *time > 0)
}

/// What the profile of a user says : the name, the picture, the name they are called by.
fn profile(user: &Value) -> Vec<(&'static str, Value)> {
    let said = |names: [&str; 2]| {
        let metadata = user.get("user_metadata")?;
        names.into_iter().find_map(|name| field(metadata, name)).map(str::to_owned)
    };
    let name = said(["name", "name"]).or_else(|| field(user, "email").map(str::to_owned));
    let mut out = Vec::new();
    for (key, value) in [
        ("name", name),
        ("picture", said(["picture", "avatar_url"])),
        ("preferred_username", said(["preferred_username", "username"])),
    ] {
        out.extend(value.map(|value| (key, json!(value))));
    }
    out.extend(epoch(user, "updated_at").map(|time| ("updated_at", json!(time))));
    out
}

/// The claims of an ID token (OpenID Connect) : what the scopes of the program let it know.
fn id_claims(
    issuer: &str,
    user: &Value,
    client_id: &str,
    nonce: &str,
    scopes: &[&str],
    now: i64,
) -> Map<String, Value> {
    let (email, phone) = (scopes.contains(&"email"), scopes.contains(&"phone"));
    let mut claims = Map::new();
    let mut put = |name: &str, value: Value| claims.insert(name.to_owned(), value);
    put("iss", json!(issuer));
    put("sub", json!(field(user, "id").unwrap_or_default()));
    put("aud", json!(client_id));
    put("exp", json!(now + 3600));
    put("iat", json!(now));
    if !nonce.is_empty() {
        put("nonce", json!(nonce));
    }
    put("auth_time", json!(epoch(user, "last_sign_in_at").unwrap_or(now)));
    if let Some(address) = field(user, "email").filter(|_| email) {
        put("email", json!(address));
    }
    put("email_verified", json!(email && field(user, "email_confirmed_at").is_some()));
    if let Some(number) = field(user, "phone").filter(|_| phone) {
        put("phone_number", json!(number));
    }
    put("phone_number_verified", json!(phone && field(user, "phone_confirmed_at").is_some()));
    if scopes.contains(&"profile") {
        for (name, value) in profile(user) {
            put(name, value);
        }
    }
    put("client_id", json!(client_id));
    claims
}

/// `GET /oauth/userinfo` : the user of a token, as far as the scopes of its session go.
async fn userinfo(context: &Context, caller: &Caller) -> Result<Reply> {
    let (user, session) = users::signed_in(context, caller).await?;
    let mut out = Map::new();
    out.insert("sub".to_owned(), json!(field(&user, "id").unwrap_or_default()));
    let scopes = session.map(|session| session.scopes).unwrap_or_default();
    let scopes = scopes_of(&scopes);
    if scopes.contains(&"email") {
        out.extend(field(&user, "email").map(|email| ("email".to_owned(), json!(email))));
        out.extend(field(&user, "email_confirmed_at").map(|_| ("email_verified".to_owned(), json!(true))));
    }
    if scopes.contains(&"profile") {
        out.extend(profile(&user).into_iter().map(|(name, value)| (name.to_owned(), value)));
        out.insert("user_metadata".to_owned(), user.get("user_metadata").cloned().unwrap_or_else(|| json!({})));
    }
    if scopes.contains(&"phone") {
        out.extend(field(&user, "phone").map(|phone| ("phone".to_owned(), json!(phone))));
        out.extend(field(&user, "phone_confirmed_at").map(|_| ("phone_verified".to_owned(), json!(true))));
    }
    Ok(ok(&Value::Object(out)))
}

// ----------------------------------------------------------------------------------- what a user allowed, and takes back

/// `/user/oauth/grants` : the programs a user said yes to (`GET`), and one they take it back from (`DELETE ?client_id=`),
/// whose sessions end.
pub(super) async fn grants(context: &Context, settings: &Settings, asked: &Asked, caller: &Caller) -> Result<Reply> {
    let user = users::signed_in_user(context, caller).await?;
    if !settings.oauth_server.enabled {
        return Err(disabled());
    }
    let user_id = Some(field(&user, "id").unwrap_or_default().to_owned());
    if asked.method == "GET" {
        let sql = format!(
            "SELECT coalesce(json_agg(json_build_object('client', {}, 'scopes', g.scopes, 'granted_at', {}) \
             ORDER BY g.granted_at DESC), '[]')::text FROM auth.oauth_consents g \
             JOIN auth.oauth_clients c ON c.id = g.client_id AND c.deleted_at IS NULL \
             WHERE g.user_id = $1::uuid AND g.revoked_at IS NULL",
            client_sql(),
            ts("g.granted_at")
        );
        let found = context.sql_json(&sql, &[user_id]).await.map_err(database("Error fetching OAuth grants"))?;
        let mut listed: Value = found
            .iter()
            .filter_map(Value::as_array)
            .flatten()
            .map(|grant| {
                json!({
                    "client": shown(&grant["client"]),
                    "scopes": scopes_of(field(grant, "scopes").unwrap_or_default()),
                    "granted_at": grant["granted_at"],
                })
            })
            .collect();
        users::go_times(&mut listed);
        return Ok(ok(&listed));
    }
    let query = super::query_of(asked);
    let client_id = query.get("client_id").filter(|id| !id.is_empty());
    let client_id = client_id.ok_or_else(|| AuthError::validation("client_id query parameter is required"))?;
    if uuid::Uuid::parse_str(client_id).is_err() {
        return Err(AuthError::validation("invalid client_id format"));
    }
    let revoked = context
        .sql(
            "WITH revoked AS (UPDATE auth.oauth_consents SET revoked_at = now() \
               WHERE user_id = $1::uuid AND client_id = $2::uuid AND revoked_at IS NULL RETURNING user_id, client_id), \
             ended AS (DELETE FROM auth.sessions s USING revoked r WHERE s.user_id = r.user_id AND s.oauth_client_id = r.client_id) \
             SELECT client_id::text FROM revoked",
            &[user_id, Some(client_id.clone())],
        )
        .await
        .map_err(database("Error revoking grant"))?;
    if revoked.rows.is_empty() {
        return Err(AuthError::new(404, "oauth_consent_not_found", "No active grant found for this client"));
    }
    let about = json!({ "action": "revoke_oauth_grant", "oauth_client_id": client_id });
    audit::note(context, settings, &[Entry::of(&Actor::user(&user), audit::TOKEN_REVOKED, about)]).await;
    Ok(Reply { status: 204, headers: Vec::new(), body: Bytes::new() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_a_program_may_have_its_users_sent_back_to() {
        for taken in [
            "https://claude.ai/api/mcp/auth_callback",
            "http://localhost:33418/callback",
            "http://127.0.0.1/cb?x=1",
            "http://[::1]:8080/cb",
            "cursor://anysphere.cursor-mcp/oauth/callback",
        ] {
            assert_eq!(check_redirect(taken), Ok(()), "{taken}");
        }
        for (refused, why) in [
            ("", "redirect URI cannot be empty"),
            ("nowhere", "must have scheme and host"),
            ("com.example.app:/cb", "must have scheme and host"),
            ("http://example.com/cb", "HTTP scheme only allowed for localhost"),
            ("http://localhost.example.com/cb", "HTTP scheme only allowed for localhost"),
            ("http://localhost@example.com/cb", "HTTP scheme only allowed for localhost"),
            ("javascript://x/%0aalert(1)", "scheme 'javascript' is not allowed for security reasons"),
            ("DATA://text/html", "scheme 'data' is not allowed for security reasons"),
            ("https://example.com/cb#x", "fragment not allowed in redirect URI"),
            ("https://example.com/\ncb", "invalid URL format"),
        ] {
            assert_eq!(check_redirect(refused), Err(why.to_owned()), "{refused}");
        }
    }

    #[test]
    fn a_program_is_what_it_says() {
        let of = |kind: Option<&str>, method: Option<&str>| {
            check(&Said {
                redirect_uris: Some(vec!["https://example.com/cb".to_owned()]),
                client_type: kind.map(str::to_owned),
                token_endpoint_auth_method: method.map(str::to_owned),
                ..Said::default()
            })
        };
        let is = |kind: &str, method: &str| Ok((kind.to_owned(), method.to_owned()));
        assert_eq!(of(None, None), is("confidential", "client_secret_basic"));
        assert_eq!(of(None, Some("none")), is("public", "none"));
        assert_eq!(of(Some("public"), None), is("public", "none"));
        assert_eq!(of(None, Some("client_secret_post")), is("confidential", "client_secret_post"));
        assert!(of(Some("public"), Some("client_secret_post")).is_err());
        assert!(of(Some("other"), None).is_err());
        assert!(of(None, Some("private_key_jwt")).is_err());
    }

    #[test]
    fn a_verifier_is_checked_as_it_was_challenged() {
        let verifier = "sample-pkce-code-verifier-not-real-0123456789-abcdefgh";
        assert_eq!(check_verifier(&kept_of(verifier), "s256", verifier), Ok(()));
        assert_eq!(check_verifier(verifier, "plain", verifier), Ok(()));
        assert!(check_verifier(&kept_of(verifier), "s256", "another").is_err());
        assert!(check_verifier(&kept_of(verifier), "s256", "").is_err());
    }

    #[test]
    fn an_address_registers_so_many_programs() {
        let (address, now) = ("192.0.2.77", Instant::now());
        assert!((0..MOST_REGISTRATIONS).all(|_| !too_many(address, now)));
        assert!(too_many(address, now), "one more than it may");
        assert!(!too_many("192.0.2.78", now), "another address");
        assert!(!too_many(address, now + REGISTRATIONS_IN), "later");
    }

    #[test]
    fn a_browser_goes_back_with_what_was_decided() {
        let address = "https://example.com/cb?a=1";
        let code = sent_back_with_code(address, "c", "s t");
        assert_eq!(code, "https://example.com/cb?a=1&code=c&state=s+t");
        let denied = sent_back(address, "access_denied", "User denied the request", "");
        assert_eq!(denied, "https://example.com/cb?a=1&error=access_denied&error_description=User+denied+the+request");
    }
}
