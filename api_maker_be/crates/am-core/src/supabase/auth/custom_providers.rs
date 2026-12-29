//! The providers a project makes itself (`/admin/custom-providers`, `auth.admin.customProviders` of supabase-js) : any
//! server which speaks OAuth 2.0 or OpenID Connect, kept in `auth.custom_oauth_providers`. Users sign in with one as with any
//! other provider, by its identifier (`signInWithOAuth({ provider: 'custom:mine' })`).
//!
//! What is asked of one, and in which order, is GoTrue's (`internal/api/custom_oauth_admin.go`). Its addresses are the ones of
//! public servers alone, over HTTPS : a key which may write here does not reach the network the server is in. A client which
//! signs its requests with a key (`private_key_jwt`) is refused with the words GoTrue has while that is off, as it is on
//! Supabase.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::providers::{self, Claims, Endpoints, Tokens, UserData, primary};
use super::{AuthError, Provider, Result, ok, params, users};
use crate::supabase::tokens::go_quote;
use crate::supabase::{Asked, Context, Reply};

/// What each identifier starts with.
pub(super) const PREFIX: &str = "custom:";

/// The parameters of a request to a provider which are the server's to write.
pub(super) const RESERVED: [&str; 9] = [
    "client_id",
    "client_secret",
    "redirect_uri",
    "response_type",
    "state",
    "code_challenge",
    "code_challenge_method",
    "code_verifier",
    "nonce",
];

/// What no provider may say of a user : it is the project's to decide.
const PROTECTED: [&str; 13] = [
    "id",
    "aud",
    "role",
    "app_metadata",
    "created_at",
    "updated_at",
    "confirmed_at",
    "email_confirmed_at",
    "phone_confirmed_at",
    "email_verified",
    "phone_verified",
    "banned_until",
    "is_super_admin",
];

/// The columns a provider is written with.
const COLUMNS: &str = "id, provider_type, identifier, name, client_id, client_secret, acceptable_client_ids, scopes, \
    pkce_enabled, attribute_mapping, authorization_params, enabled, email_optional, issuer, discovery_url, skip_nonce_check, \
    cached_discovery, discovery_cached_at, authorization_url, token_url, userinfo_url, jwks_uri, custom_claims_allowlist, \
    client_auth_method, client_assertion_audience";

/// A provider of the project's own : a row of `auth.custom_oauth_providers`, and what the API answers of it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Custom {
    id: String,
    provider_type: String,
    identifier: String,
    name: String,
    /// Its client.
    pub client_id: String,
    #[serde(skip_serializing)]
    client_secret: String,
    /// The clients of the project's apps, whose ID tokens are taken too.
    pub acceptable_client_ids: Vec<String>,
    scopes: Vec<String>,
    pkce_enabled: bool,
    attribute_mapping: Map<String, Value>,
    custom_claims_allowlist: Vec<String>,
    authorization_params: Map<String, Value>,
    /// Off : nobody signs in with it.
    pub enabled: bool,
    /// Its users may have no email.
    pub email_optional: bool,
    client_auth_method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    client_assertion_audience: Option<String>,
    /// Its issuer, for one of OpenID Connect.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issuer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    discovery_url: Option<String>,
    /// An ID token may come without the nonce of its request.
    pub skip_nonce_check: bool,
    #[serde(rename(serialize = "discovery_document"), skip_serializing_if = "Option::is_none")]
    cached_discovery: Option<Value>,
    #[serde(skip_serializing)]
    discovery_cached_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    authorization_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    token_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    userinfo_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    jwks_uri: Option<String>,
    created_at: String,
    updated_at: String,
}

/// The JSON of the row `p`, its times as GoTrue writes them.
fn row_sql() -> String {
    format!(
        "(to_jsonb(p) || jsonb_build_object('created_at', {}, 'updated_at', {}))::text",
        users::ts("p.created_at"),
        users::ts("p.updated_at")
    )
}

/// A row which was read.
fn of_row(row: Value) -> Result<Custom> {
    serde_json::from_value(row).map_err(|error| AuthError::database("Error retrieving custom OAuth provider", &error))
}

impl Custom {
    /// The provider of an identifier, when there is one.
    ///
    /// # Errors
    ///
    /// When the database does not answer.
    pub async fn read(context: &Context, identifier: &str) -> Result<Option<Self>> {
        let sql = format!("SELECT {} FROM auth.custom_oauth_providers p WHERE p.identifier = $1::text", row_sql());
        context
            .sql_json(&sql, &[Some(identifier.to_owned())])
            .await
            .map_err(|error| AuthError::database("Error retrieving custom OAuth provider", &error))?
            .map(of_row)
            .transpose()
    }

    /// The provider somebody signs in with now.
    ///
    /// # Errors
    ///
    /// In GoTrue's words : none, one which is off, one whose secret can not be read here.
    pub async fn found(context: &Context, identifier: &str) -> std::result::Result<Self, String> {
        let found = Self::read(context, identifier).await.map_err(|error| error.message)?;
        let found = found.ok_or_else(|| format!("custom provider {identifier} not found"))?;
        if !found.enabled {
            return Err(format!("custom provider {identifier} is disabled"));
        }
        if found.client_auth_method == "private_key_jwt" {
            return Err(format!(
                "custom provider {identifier} uses private_key_jwt, but client assertions are not enabled"
            ));
        }
        // A project of Supabase's cloud may keep it encrypted with a key which stays there.
        let is_locked = serde_json::from_str::<Value>(&found.client_secret)
            .is_ok_and(|secret| secret.get("key_id").is_some() && secret.get("alg").is_some());
        if is_locked {
            return Err(format!(
                "error decrypting client secret for provider {identifier}: database decryption keys not configured"
            ));
        }
        Ok(found)
    }

    /// Whether it speaks OpenID Connect.
    #[must_use]
    pub fn is_oidc(&self) -> bool {
        self.provider_type == "oidc"
    }

    /// Where its discovery document is.
    fn discovery_address(&self) -> String {
        match self.discovery_url.as_deref().filter(|url| !url.is_empty()) {
            Some(url) => url.to_owned(),
            None => {
                let issuer = self.issuer.as_deref().unwrap_or_default();
                format!("{}/.well-known/openid-configuration", issuer.trim_end_matches('/'))
            }
        }
    }

    /// The client and the addresses of it. `scopes` : the ones of the request, with spaces between them ; they take the place
    /// of its own ones.
    ///
    /// # Errors
    ///
    /// Why its addresses are not known.
    pub async fn asked(&self, scopes: Option<&str>) -> std::result::Result<(Provider, Endpoints), String> {
        let mut scopes: Vec<String> = scopes.unwrap_or_default().split_whitespace().map(str::to_owned).collect();
        if scopes.is_empty() {
            scopes.clone_from(&self.scopes);
        }
        let missing = || format!("OAuth2 provider {} missing required endpoints", self.identifier);
        let (authorize, token, api) = if self.is_oidc() {
            if !scopes.iter().any(|scope| scope == "openid") {
                scopes.insert(0, "openid".to_owned());
            }
            let issuer =
                self.issuer.as_deref().ok_or_else(|| format!("OIDC provider {} missing issuer", self.identifier))?;
            let found = crate::oidc::discover_at(issuer, &self.discovery_address(), false).await;
            let found =
                found.map_err(|why| format!("error creating OIDC provider: failed to create OIDC provider: {why}"))?;
            (
                found.authorization_endpoint.clone().unwrap_or_default(),
                found.token_endpoint.clone().unwrap_or_default(),
                found.userinfo_endpoint.clone().unwrap_or_default(),
            )
        } else {
            let there = |url: &Option<String>| url.clone().ok_or_else(missing);
            (there(&self.authorization_url)?, there(&self.token_url)?, there(&self.userinfo_url)?)
        };
        let provider = Provider {
            client_ids: vec![self.client_id.clone()],
            secret: self.client_secret.clone(),
            redirect_uri: None,
            url: Some(authorize.clone()),
            skip_nonce_check: self.skip_nonce_check,
            email_optional: self.email_optional,
        };
        let endpoints = Endpoints { authorize, token, api, scopes, in_the_form: false, pkce: self.pkce_enabled };
        Ok((provider, endpoints))
    }

    /// Reads its discovery document now, and keeps what counts of it.
    async fn discover(&mut self) -> Result<()> {
        self.cached_discovery = Some(discovered(self).await?);
        self.discovery_cached_at = Some(chrono::Utc::now().to_rfc3339());
        Ok(())
    }

    /// What the project adds to the address of its sign-in page.
    pub fn authorization_params(&self) -> impl Iterator<Item = (&str, &str)> {
        self.authorization_params.iter().filter_map(|(name, value)| Some((name.as_str(), value.as_str()?)))
    }

    /// What it says of the user its tokens are of : its ID token, else its API.
    ///
    /// # Errors
    ///
    /// An ID token which is not good, an API which did not answer.
    pub async fn user_data(
        &self,
        endpoints: &Endpoints,
        tokens: &Tokens,
        now: i64,
    ) -> std::result::Result<UserData, String> {
        if let Some(token) = tokens.id_token.as_deref().filter(|_| self.is_oidc()) {
            let issuer = self.issuer.as_deref().unwrap_or_default();
            let discovery = crate::oidc::discover_at(issuer, &self.discovery_address(), false).await?;
            let audiences =
                std::iter::once(&self.client_id).chain(&self.acceptable_client_ids).cloned().collect::<Vec<_>>();
            let checks = crate::oidc::Checks {
                issuers: providers::issuers_of(&discovery.issuer),
                audiences,
                access_token: None,
                now,
            };
            let said = crate::oidc::verify(token, &discovery, &checks).await;
            let said = said.map_err(|error| format!("failed to verify ID token: {error}"))?;
            let mut data = providers::of_id_token(&said)?;
            data.claims = self.mapped(data.claims, &said);
            return Ok(data);
        }
        if endpoints.api.is_empty() {
            return Err("no ID token or userinfo endpoint available".to_owned());
        }
        let Value::Object(said) = providers::api_json(&endpoints.api, tokens, &[]).await? else {
            return Err(format!("{}: the answer is no JSON object", endpoints.api));
        };
        let claims = self.mapped(Claims::of_token(&said), &said);
        Ok(UserData { emails: primary(&claims.email, claims.email_verified), claims })
    }

    /// The claims of a user as the project wants them : the ones of the provider's own it lists are kept (`custom_claims`), and
    /// a claim takes the value of another one, or a value of the project (`attribute_mapping`).
    fn mapped(&self, mut claims: Claims, said: &Map<String, Value>) -> Claims {
        for name in &self.custom_claims_allowlist {
            if let Some(value) = said.get(name) {
                claims.custom_claims.get_or_insert_with(Map::new).insert(name.clone(), value.clone());
            }
        }
        if self.attribute_mapping.is_empty() {
            return claims;
        }
        let mut map = claims.to_map();
        map.retain(|name, value| {
            !matches!(name.as_str(), "email_verified" | "phone_verified") || *value == json!(true)
        });
        let known = map.clone();
        for (target, source) in &self.attribute_mapping {
            match source {
                Value::String(source) => {
                    if let Some(value) = known.get(source) {
                        map.insert(target.clone(), value.clone());
                    }
                }
                value => drop(map.insert(target.clone(), value.clone())),
            }
        }
        // A value of another kind than its claim is : nothing is mapped at all, as in GoTrue.
        if Claims::fits(&map) { Claims::of_token(&map) } else { claims }
    }
}

/// `400` for an identifier which is none.
fn check_identifier(identifier: &str) -> Result<()> {
    if identifier.is_empty() {
        return Err(AuthError::validation("identifier is required"));
    }
    if !identifier.starts_with(PREFIX) {
        let said = format!("identifier must start with 'custom:' prefix, e.g. 'custom:{identifier}'");
        return Err(AuthError::validation(said));
    }
    Ok(())
}

fn not_found() -> AuthError {
    AuthError::new(404, "custom_provider_not_found", "Custom OAuth provider not found")
}

/// The body of a request which makes or changes a provider.
struct Given(Map<String, Value>);

impl Given {
    /// A text which is there and not empty.
    fn text(&self, name: &str) -> Option<&str> {
        self.0.get(name).and_then(Value::as_str).filter(|text| !text.is_empty())
    }

    /// A text which is there, empty or not.
    fn any_text(&self, name: &str) -> Option<String> {
        self.0.get(name).and_then(Value::as_str).map(str::to_owned)
    }

    fn texts(&self, name: &str) -> Option<Vec<String>> {
        let texts = self.0.get(name)?.as_array()?;
        Some(texts.iter().filter_map(Value::as_str).map(str::to_owned).collect())
    }

    fn flag(&self, name: &str) -> Option<bool> {
        self.0.get(name).and_then(Value::as_bool)
    }

    fn object(&self, name: &str) -> Option<Map<String, Value>> {
        self.0.get(name).and_then(Value::as_object).cloned()
    }

    fn needed(&self, name: &str) -> Result<&str> {
        self.text(name).ok_or_else(|| AuthError::validation(format!("{name} is required")))
    }

    /// The parameters, the mapping and the claims it gives.
    fn check_maps(&self) -> Result<()> {
        for (name, value) in self.object("authorization_params").iter().flatten() {
            if RESERVED.contains(&name.as_str()) {
                return Err(AuthError::validation(format!("Cannot override reserved OAuth parameter: {name}")));
            }
            if !value.is_string() {
                let said = format!("Authorization parameter {} must be a string", go_quote(name));
                return Err(AuthError::validation(said));
            }
        }
        for name in self.object("attribute_mapping").iter().flat_map(Map::keys) {
            if PROTECTED.contains(&name.as_str()) {
                return Err(AuthError::validation(format!("Cannot map to protected system field: {name}")));
            }
        }
        if self.texts("custom_claims_allowlist").iter().flatten().any(|claim| claim.trim().is_empty()) {
            return Err(AuthError::validation("custom_claims_allowlist entries must be non-empty strings"));
        }
        Ok(())
    }

    /// How the client says who it is : with its secret, the one way there is here. `has_one` : the provider has a secret.
    fn check_client(&self, has_one: bool) -> Result<()> {
        let method = self.text("client_auth_method");
        if method.is_some_and(|method| !matches!(method, "client_secret" | "private_key_jwt")) {
            let said = "client_auth_method must be either 'client_secret' or 'private_key_jwt'";
            return Err(AuthError::validation(said));
        }
        if method == Some("private_key_jwt") || self.0.contains_key("client_assertion_audience") {
            return Err(AuthError::validation("private_key_jwt client authentication is not enabled"));
        }
        if !has_one {
            self.needed("client_secret")?;
        }
        Ok(())
    }

    /// Writes what it gives into a provider : what it leaves out stays.
    fn write_into(&self, custom: &mut Custom) {
        fn put<T>(into: &mut T, given: Option<T>) {
            if let Some(given) = given {
                *into = given;
            }
        }
        let text = |name: &str| self.text(name).map(str::to_owned);
        put(&mut custom.name, text("name"));
        put(&mut custom.client_id, text("client_id"));
        put(&mut custom.client_secret, text("client_secret"));
        put(&mut custom.acceptable_client_ids, self.texts("acceptable_client_ids"));
        put(&mut custom.scopes, self.texts("scopes"));
        put(&mut custom.pkce_enabled, self.flag("pkce_enabled"));
        put(&mut custom.attribute_mapping, self.object("attribute_mapping"));
        put(&mut custom.custom_claims_allowlist, self.texts("custom_claims_allowlist"));
        put(&mut custom.authorization_params, self.object("authorization_params"));
        put(&mut custom.enabled, self.flag("enabled"));
        put(&mut custom.email_optional, self.flag("email_optional"));
        if custom.is_oidc() {
            put(&mut custom.issuer, text("issuer").map(Some));
            put(&mut custom.discovery_url, text("discovery_url").map(Some));
            put(&mut custom.skip_nonce_check, self.flag("skip_nonce_check"));
            if !custom.scopes.iter().any(|scope| scope == "openid") {
                custom.scopes.insert(0, "openid".to_owned());
            }
        } else {
            put(&mut custom.authorization_url, text("authorization_url").map(Some));
            put(&mut custom.token_url, text("token_url").map(Some));
            put(&mut custom.userinfo_url, text("userinfo_url").map(Some));
            put(&mut custom.jwks_uri, text("jwks_uri").map(Some));
        }
    }

    /// The addresses it gives a provider of a type, in the order GoTrue looks at them.
    async fn check_addresses(&self, is_oidc: bool) -> Result<()> {
        let names: &[&str] = if is_oidc {
            &["issuer", "discovery_url"]
        } else {
            &["authorization_url", "token_url", "userinfo_url", "jwks_uri"]
        };
        for address in names.iter().filter_map(|name| self.text(name)) {
            check_address(address).await?;
        }
        Ok(())
    }
}

/// The scheme and the host of an address as Go reads it, `None` for what is none.
fn scheme_and_host(address: &str) -> Option<(String, String)> {
    if address.bytes().any(|byte| byte < 0x20 || byte == 0x7f) {
        return None;
    }
    let address = address.split('#').next().unwrap_or_default();
    let is_scheme = |text: &str| {
        text.starts_with(|first: char| first.is_ascii_alphabetic())
            && text.chars().all(|letter| letter.is_ascii_alphanumeric() || matches!(letter, '+' | '-' | '.'))
    };
    let Some((scheme, rest)) = address.split_once(':').filter(|(scheme, _)| is_scheme(scheme)) else {
        // No scheme : a path, whose first part has no colon.
        let first = address.split('/').next().unwrap_or_default();
        return (!first.contains(':')).then(Default::default);
    };
    let scheme = scheme.to_ascii_lowercase();
    let Some(rest) = rest.strip_prefix("//") else { return Some((scheme, String::new())) };
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at(end);
    let host = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
    let (host, port) = match host.strip_prefix('[') {
        Some(host) => host.split_once(']')?,
        None => host.split_at(host.find(':').unwrap_or(host.len())),
    };
    let is_port =
        port.is_empty() || port.strip_prefix(':').is_some_and(|port| port.bytes().all(|b| b.is_ascii_digit()));
    let is_written = |text: &str| {
        text.split('%')
            .skip(1)
            .all(|part| part.len() >= 2 && part.is_char_boundary(2) && hex::decode(&part[..2]).is_ok())
    };
    let is_host = !host.contains([' ', '\\', '^', '`', '{', '|', '}', '%']);
    let path = path.split('?').next().unwrap_or_default();
    (is_port && is_host && is_written(path)).then(|| (scheme, host.to_owned()))
}

/// An address a provider may have : over HTTPS, of a host whose every address is public (`ValidateOAuthURL`).
async fn check_address(address: &str) -> Result<()> {
    let (scheme, host) = scheme_and_host(address).ok_or_else(|| AuthError::validation("Invalid URL format"))?;
    if scheme != "https" {
        return Err(AuthError::validation("URL must use HTTPS"));
    }
    if host.is_empty() {
        return Err(AuthError::validation("URL must have a valid hostname"));
    }
    let name = host.to_lowercase();
    if matches!(name.as_str(), "localhost" | "127.0.0.1" | "::1" | "0.0.0.0" | "::") || name.ends_with(".localhost") {
        return Err(AuthError::validation("URL cannot point to localhost or loopback addresses"));
    }
    let found = tokio::net::lookup_host((name.as_str(), 443)).await;
    let found: Vec<_> = found.map(Iterator::collect).unwrap_or_default();
    if found.is_empty() {
        return Err(AuthError::validation("Unable to resolve hostname"));
    }
    match found.iter().find_map(|address| not_public(address.ip().to_canonical())) {
        Some(kind) => Err(AuthError::validation(format!("URL cannot resolve to {kind}"))),
        None => Ok(()),
    }
}

/// What an address is which no provider may have.
fn not_public(ip: std::net::IpAddr) -> Option<&'static str> {
    use std::net::IpAddr;
    let (private, near) = match ip {
        IpAddr::V4(ip) => (ip.is_private(), ip.is_link_local() || (ip.octets()[..3] == [224, 0, 0])),
        IpAddr::V6(ip) => {
            let multicast_near = ip.segments()[0] & 0xff0f == 0xff02;
            (ip.is_unique_local(), ip.is_unicast_link_local() || multicast_near)
        }
    };
    if ip.is_loopback() {
        Some("loopback addresses")
    } else if private {
        Some("private network addresses")
    } else if near {
        Some("link-local addresses")
    } else if ip.is_multicast() {
        Some("multicast addresses")
    } else if ip.is_unspecified() {
        Some("unspecified addresses")
    } else {
        None
    }
}

/// The discovery document of a provider, read now, and what of it is kept.
async fn discovered(custom: &Custom) -> Result<Value> {
    let address = custom.discovery_address();
    let issuer = custom.issuer.as_deref().unwrap_or_default();
    let found = crate::oidc::discover_at(issuer, &address, true)
        .await
        .map_err(|why| AuthError::validation(format!("OIDC discovery from {} failed: {why}", go_quote(&address))))?;
    let there = |endpoint: &Option<String>| endpoint.as_deref().is_some_and(|endpoint| !endpoint.is_empty());
    let lacks: Vec<&str> = [
        ("authorization_endpoint", there(&found.authorization_endpoint)),
        ("token_endpoint", there(&found.token_endpoint)),
        ("jwks_uri", !found.jwks_uri.is_empty()),
    ]
    .into_iter()
    .filter_map(|(name, is_there)| (!is_there).then_some(name))
    .collect();
    if !lacks.is_empty() {
        let said = format!("OIDC discovery document is missing required fields: {}", lacks.join(", "));
        return Err(AuthError::validation(said));
    }
    let mut kept = json!({
        "issuer": found.issuer,
        "authorization_endpoint": found.authorization_endpoint,
        "token_endpoint": found.token_endpoint,
        "jwks_uri": found.jwks_uri,
    });
    for name in [
        "userinfo_endpoint",
        "scopes_supported",
        "response_types_supported",
        "grant_types_supported",
        "subject_types_supported",
    ] {
        let value = found.document.get(name).filter(|value| {
            value.as_str().is_some_and(|text| !text.is_empty()) || value.as_array().is_some_and(|all| !all.is_empty())
        });
        if let Some(value) = value {
            kept[name] = value.clone();
        }
    }
    Ok(kept)
}

/// A provider as the API answers it.
fn shown(custom: &Custom) -> Value {
    let mut body = serde_json::to_value(custom).unwrap_or(Value::Null);
    body["attribute_mapping"].sort_all_objects();
    body["authorization_params"].sort_all_objects();
    users::go_times(&mut body["created_at"]);
    users::go_times(&mut body["updated_at"]);
    body
}

/// Writes a provider, and gives it back as it is kept. `sql` : with `$1`, its columns as JSON.
async fn written(context: &Context, custom: &Custom, sql: &str, refused: &str) -> Result<Custom> {
    let mut row = serde_json::to_value(custom).unwrap_or(Value::Null);
    // (What the API answers under another name, or not at all.)
    row["client_secret"] = json!(custom.client_secret);
    row["cached_discovery"] = json!(custom.cached_discovery);
    row["discovery_cached_at"] = json!(custom.discovery_cached_at);
    row["created_at"] = Value::Null;
    row["updated_at"] = Value::Null;
    let made = context.sql_json(sql, &[Some(row.to_string())]).await;
    of_row(made.map_err(|error| AuthError::database(refused, &error))?.ok_or_else(not_found)?)
}

/// `/admin/custom-providers`, `/admin/custom-providers/{identifier}` : what is under the first one is `identifier`.
///
/// # Errors
///
/// What a provider may not be, one which is there already, or not there.
pub(super) async fn admin(context: &Context, asked: &Asked, identifier: Option<&str>) -> Result<Reply> {
    match (asked.method.as_str(), identifier) {
        ("GET", None) => list(context, asked).await,
        ("POST", None) => create(context, asked).await,
        ("GET", Some(identifier)) => {
            check_identifier(identifier)?;
            Ok(ok(&shown(&Custom::read(context, identifier).await?.ok_or_else(not_found)?)))
        }
        ("PUT", Some(identifier)) => update(context, asked, identifier).await,
        ("DELETE", Some(identifier)) => delete(context, identifier).await,
        _ => Ok(super::no_method()),
    }
}

async fn list(context: &Context, asked: &Asked) -> Result<Reply> {
    let query = super::query_of(asked);
    let kind = query.get("type").filter(|kind| !kind.is_empty());
    if kind.is_some_and(|kind| !matches!(kind.as_str(), "oauth2" | "oidc")) {
        return Err(AuthError::validation("type must be either 'oauth2' or 'oidc'"));
    }
    let sql = format!(
        "SELECT coalesce(json_agg({}::jsonb ORDER BY CASE WHEN $1::text IS NULL THEN p.created_at END DESC, p.created_at), '[]')::text \
         FROM auth.custom_oauth_providers p \
         WHERE $1::text IS NULL OR p.provider_type = $1::text",
        row_sql()
    );
    let refused = "Error retrieving custom OAuth providers";
    let rows = context.sql_json(&sql, &[kind.cloned()]).await.map_err(|error| AuthError::database(refused, &error))?;
    let rows = rows.and_then(|rows| rows.as_array().cloned()).unwrap_or_default();
    let listed = rows.into_iter().map(|row| Ok(shown(&of_row(row)?))).collect::<Result<Vec<Value>>>()?;
    Ok(ok(&json!({ "providers": listed })))
}

async fn create(context: &Context, asked: &Asked) -> Result<Reply> {
    let given = Given(params::of(asked, &params::CUSTOM_PROVIDER)?);
    let kind = given.text("provider_type").unwrap_or_default();
    if !matches!(kind, "oauth2" | "oidc") {
        return Err(AuthError::validation("provider_type must be either 'oauth2' or 'oidc'"));
    }
    let is_oidc = kind == "oidc";
    let identifier = given.text("identifier").unwrap_or_default();
    check_identifier(identifier)?;
    given.needed("name")?;
    given.needed("client_id")?;
    let (needed, whose): (&[&str], _) =
        if is_oidc { (&["issuer"], "OIDC") } else { (&["authorization_url", "token_url", "userinfo_url"], "OAuth2") };
    if let Some(name) = needed.iter().find(|name| given.text(name).is_none()) {
        return Err(AuthError::validation(format!("{name} is required for {whose} providers")));
    }
    given.check_client(false)?;
    given.check_maps()?;
    given.check_addresses(is_oidc).await?;
    if Custom::read(context, identifier).await?.is_some() {
        let said = "A custom OAuth provider with this identifier already exists";
        return Err(AuthError::new(400, "conflict", said));
    }
    let mut custom = Custom {
        id: uuid::Uuid::new_v4().to_string(),
        provider_type: kind.to_owned(),
        identifier: identifier.to_owned(),
        pkce_enabled: true,
        enabled: true,
        client_auth_method: "client_secret".to_owned(),
        // (These two are kept as they are given, empty or not.)
        discovery_url: given.any_text("discovery_url").filter(|_| is_oidc),
        jwks_uri: given.any_text("jwks_uri").filter(|_| !is_oidc),
        ..Custom::default()
    };
    given.write_into(&mut custom);
    if is_oidc {
        custom.discover().await?;
    }
    let sql = format!(
        "WITH made AS (INSERT INTO auth.custom_oauth_providers ({COLUMNS}, created_at, updated_at) SELECT {COLUMNS}, now(), now() \
         FROM jsonb_populate_record(NULL::auth.custom_oauth_providers, $1::jsonb) RETURNING *) SELECT {} FROM made p",
        row_sql()
    );
    let made = written(context, &custom, &sql, "Error creating custom OAuth provider").await?;
    Ok(Reply { status: 201, ..ok(&shown(&made)) })
}

async fn update(context: &Context, asked: &Asked, identifier: &str) -> Result<Reply> {
    check_identifier(identifier)?;
    let given = Given(params::of(asked, &params::CUSTOM_PROVIDER)?);
    given.check_maps()?;
    let mut custom = Custom::read(context, identifier).await?.ok_or_else(not_found)?;
    // One which came with a database of Supabase may sign with a key : it stays so until it is told otherwise.
    let signs = custom.client_auth_method == "private_key_jwt" && given.text("client_auth_method").is_none();
    if signs && given.text("client_secret").is_some() {
        let said = "client_secret must not be set when client_auth_method is 'private_key_jwt'";
        return Err(AuthError::validation(said));
    }
    given.check_client(signs || custom.client_auth_method == "client_secret")?;
    let before = custom.discovery_address();
    given.check_addresses(custom.is_oidc()).await?;
    given.write_into(&mut custom);
    if !signs {
        custom.client_auth_method = "client_secret".to_owned();
        custom.client_assertion_audience = None;
    }
    if custom.is_oidc() && (given.text("issuer").is_some() || given.0.contains_key("discovery_url")) {
        custom.discover().await?;
        if before != custom.discovery_address() {
            crate::oidc::forget(&before);
        }
    }
    let sql = format!(
        "WITH given AS (SELECT * FROM jsonb_populate_record(NULL::auth.custom_oauth_providers, $1::jsonb)), \
         made AS (UPDATE auth.custom_oauth_providers own SET ({COLUMNS}, updated_at) = (SELECT {COLUMNS}, now() FROM given) \
         FROM given g WHERE own.id = g.id RETURNING own.*) SELECT {} FROM made p",
        row_sql()
    );
    Ok(ok(&shown(&written(context, &custom, &sql, "Error updating custom OAuth provider").await?)))
}

async fn delete(context: &Context, identifier: &str) -> Result<Reply> {
    check_identifier(identifier)?;
    let gone = context
        .sql(
            "DELETE FROM auth.custom_oauth_providers WHERE identifier = $1::text RETURNING id::text",
            &[Some(identifier.to_owned())],
        )
        .await
        .map_err(|error| AuthError::database("Error deleting custom OAuth provider", &error))?;
    if gone.rows.is_empty() {
        return Err(not_found());
    }
    Ok(Reply { status: 204, headers: Vec::new(), body: bytes::Bytes::new() })
}

#[cfg(test)]
#[path = "custom_providers_tests.rs"]
mod tests;
