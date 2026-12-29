//! The OAuth providers of Auth : where their sign-in pages are, how the code they give back is exchanged for their
//! tokens, and what their APIs say of the user. All of them are asked and read as GoTrue 2.200 asks and reads them
//! (`internal/api/provider`, a file for each) : the emails a user has (which one is verified, which one is the primary
//! one), and the claims its identity keeps (`identity_data`), the same keys left out when they have no value.
//!
//! A provider with an address of its own in the settings (`url`) is asked there : GitHub Enterprise, a GitLab of its
//! own, a realm of Keycloak, a tenant of Azure. X asks for PKCE, and Twitter speaks OAuth 1.0a ([`super::oauth1`]).

use serde_json::{Map, Value, json};

use super::Provider;
use super::external::{go_encode, go_escape};

/// How long a provider may take to answer.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(10);
/// The most bytes of an answer of a provider.
const MOST_BYTES: usize = 1024 * 1024;

/// An email of a user, as its provider says it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Email {
    /// The address.
    pub email: String,
    /// Whether the provider verified it.
    pub verified: bool,
    /// Whether it is the user's primary one.
    pub primary: bool,
}

/// The claims of an identity (`provider.Claims`) : what `identity_data` keeps.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Claims {
    /// `iss`.
    pub iss: String,
    /// `sub` : the id of the user at the provider.
    pub sub: String,
    /// `aud`.
    pub aud: Vec<String>,
    /// `iat`.
    pub iat: f64,
    /// `exp`.
    pub exp: f64,
    /// `name`.
    pub name: String,
    /// `family_name`.
    pub family_name: String,
    /// `given_name`.
    pub given_name: String,
    /// `middle_name`.
    pub middle_name: String,
    /// `nickname`.
    pub nickname: String,
    /// `preferred_username`.
    pub preferred_username: String,
    /// `profile`.
    pub profile: String,
    /// `picture`.
    pub picture: String,
    /// `website`.
    pub website: String,
    /// `gender`.
    pub gender: String,
    /// `birthdate`.
    pub birthdate: String,
    /// `zoneinfo`.
    pub zoneinfo: String,
    /// `locale`.
    pub locale: String,
    /// `updated_at` : a time as Go writes one.
    pub updated_at: String,
    /// `email`.
    pub email: String,
    /// `email_verified` : always kept.
    pub email_verified: bool,
    /// `phone`.
    pub phone: String,
    /// `phone_verified` : always kept.
    pub phone_verified: bool,
    /// `custom_claims` : what is the provider's own. An empty one is kept, unlike none.
    pub custom_claims: Option<Map<String, Value>>,
    /// `full_name`.
    pub full_name: String,
    /// `avatar_url`.
    pub avatar_url: String,
    /// `slug`.
    pub slug: String,
    /// `provider_id`.
    pub provider_id: String,
    /// `user_name`.
    pub user_name: String,
}

/// A number as Go writes one : no fraction where there is none.
fn go_number(number: f64) -> Value {
    if number.fract() == 0.0 && number.abs() < 1e15 { json!(number as i64) } else { json!(number) }
}

/// A time of a token (seconds, or a text) as Go writes a time.
fn time_of(value: Option<&Value>) -> String {
    let time = match value {
        Some(Value::Number(seconds)) => {
            seconds.as_f64().and_then(|seconds| chrono::DateTime::from_timestamp(seconds as i64, 0))
        }
        Some(Value::String(text)) => {
            chrono::DateTime::parse_from_rfc3339(text).ok().map(|time| time.with_timezone(&chrono::Utc))
        }
        _ => None,
    };
    time.map(|time| time.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true)).unwrap_or_default()
}

impl Claims {
    /// The claims as `identity_data` keeps them (`structs.Map`) : every key with a value, `email_verified` and
    /// `phone_verified` always.
    #[must_use]
    pub fn to_map(&self) -> Map<String, Value> {
        let mut map = Map::new();
        let texts = [
            ("iss", &self.iss),
            ("sub", &self.sub),
            ("name", &self.name),
            ("family_name", &self.family_name),
            ("given_name", &self.given_name),
            ("middle_name", &self.middle_name),
            ("nickname", &self.nickname),
            ("preferred_username", &self.preferred_username),
            ("profile", &self.profile),
            ("picture", &self.picture),
            ("website", &self.website),
            ("gender", &self.gender),
            ("birthdate", &self.birthdate),
            ("zoneinfo", &self.zoneinfo),
            ("locale", &self.locale),
            ("updated_at", &self.updated_at),
            ("phone", &self.phone),
            ("full_name", &self.full_name),
            ("avatar_url", &self.avatar_url),
            ("slug", &self.slug),
            ("provider_id", &self.provider_id),
            ("user_name", &self.user_name),
        ];
        for (name, value) in texts {
            if !value.is_empty() {
                map.insert(name.to_owned(), json!(value));
            }
        }
        // (Small letters, as `models.NewIdentity` writes it.)
        if !self.email.is_empty() {
            map.insert("email".to_owned(), json!(self.email.to_lowercase()));
        }
        if !self.aud.is_empty() {
            map.insert("aud".to_owned(), json!(self.aud));
        }
        if self.iat != 0.0 {
            map.insert("iat".to_owned(), go_number(self.iat));
        }
        if self.exp != 0.0 {
            map.insert("exp".to_owned(), go_number(self.exp));
        }
        map.insert("email_verified".to_owned(), json!(self.email_verified));
        map.insert("phone_verified".to_owned(), json!(self.phone_verified));
        if let Some(custom) = &self.custom_claims {
            map.insert("custom_claims".to_owned(), Value::Object(custom.clone()));
        }
        map
    }

    /// Whether claims have the kinds of values the struct has : Go reads no others into it.
    #[must_use]
    pub fn fits(claims: &Map<String, Value>) -> bool {
        claims.iter().all(|(name, value)| match name.as_str() {
            _ if value.is_null() => true,
            "aud" => {
                value.is_string() || value.as_array().is_some_and(|many| many.iter().all(serde_json::Value::is_string))
            }
            "iat" | "exp" => value.is_number(),
            "email_verified" | "phone_verified" => value.is_boolean(),
            "custom_claims" => value.is_object(),
            "updated_at" => value.is_number() || value.as_str().is_some_and(|_| !time_of(Some(value)).is_empty()),
            "iss" | "sub" | "name" | "family_name" | "given_name" | "middle_name" | "nickname"
            | "preferred_username" | "profile" | "picture" | "website" | "gender" | "birthdate" | "zoneinfo"
            | "locale" | "email" | "phone" | "full_name" | "avatar_url" | "slug" | "provider_id" | "user_name" => {
                value.is_string()
            }
            _ => true,
        })
    }

    /// The claims of a token, read as `token.Claims(&Claims{})` reads them : the keys the struct has.
    #[must_use]
    pub fn of_token(claims: &Map<String, Value>) -> Self {
        let text = |name: &str| match claims.get(name) {
            Some(Value::String(text)) => text.clone(),
            Some(Value::Number(number)) => number.to_string(),
            _ => String::new(),
        };
        let flag = |name: &str| match claims.get(name) {
            Some(Value::Bool(flag)) => *flag,
            Some(Value::String(text)) => text == "true",
            _ => false,
        };
        let number = |name: &str| claims.get(name).and_then(Value::as_f64).unwrap_or(0.0);
        Self {
            iss: text("iss"),
            sub: text("sub"),
            aud: crate::oidc::audiences_of(claims),
            iat: number("iat"),
            exp: number("exp"),
            name: text("name"),
            family_name: text("family_name"),
            given_name: text("given_name"),
            middle_name: text("middle_name"),
            nickname: text("nickname"),
            preferred_username: text("preferred_username"),
            profile: text("profile"),
            picture: text("picture"),
            website: text("website"),
            gender: text("gender"),
            birthdate: text("birthdate"),
            zoneinfo: text("zoneinfo"),
            locale: text("locale"),
            updated_at: time_of(claims.get("updated_at")),
            email: text("email"),
            email_verified: flag("email_verified"),
            phone: text("phone"),
            phone_verified: flag("phone_verified"),
            custom_claims: claims.get("custom_claims").and_then(Value::as_object).cloned(),
            full_name: text("full_name"),
            avatar_url: text("avatar_url"),
            slug: text("slug"),
            provider_id: text("provider_id"),
            user_name: text("user_name"),
        }
    }
}

/// What a provider says of a user.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct UserData {
    /// Its emails.
    pub emails: Vec<Email>,
    /// The claims of its identity.
    pub claims: Claims,
}

impl UserData {
    /// The email and whether it is verified, in the claims : the primary one, else the last one (as GoTrue sets them).
    pub fn settle_email(&mut self) {
        self.claims.email_verified = false;
        for email in &self.emails {
            self.claims.email.clone_from(&email.email);
            self.claims.email_verified = email.verified;
            if email.primary {
                break;
            }
        }
    }
}

/// Where a provider is asked, and how.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    /// Its sign-in page.
    pub authorize: String,
    /// Where a code is exchanged.
    pub token: String,
    /// Its API (or its issuer, for a provider of OpenID Connect).
    pub api: String,
    /// The scopes asked for : its own ones, then the ones of the request.
    pub scopes: Vec<String>,
    /// The client says who it is in the form alone. Else in the header (`Basic`), and in the form when that is refused.
    pub in_the_form: bool,
    /// The provider asks for PKCE of its own : the code it gives is good with a verifier, which never leaves the server.
    pub pkce: bool,
}

/// An address given in the settings, else the default host (`chooseHost`).
fn host(base: Option<&str>, default: &str) -> String {
    match base.map(str::trim).filter(|base| !base.is_empty()) {
        Some(base) => base.strip_suffix('/').unwrap_or(base).to_owned(),
        None => format!("https://{default}"),
    }
}

/// The providers GoTrue signs in with, by their names in the settings.
const KNOWN: &[&str] = &[
    "apple",
    "azure",
    "bitbucket",
    "discord",
    "facebook",
    "figma",
    "fly",
    "github",
    "gitlab",
    "google",
    "kakao",
    "keycloak",
    "linkedin",
    "linkedin_oidc",
    "notion",
    "slack",
    "slack_oidc",
    "snapchat",
    "spotify",
    "twitch",
    "twitter",
    "vercel_marketplace",
    "workos",
    "x",
    "zoom",
];

/// Why a provider which is not among the ones which are on is none : one GoTrue knows is not enabled, any other could not
/// be found.
pub(super) fn missing(name: &str) -> String {
    if KNOWN.contains(&name) {
        "provider is not enabled".to_owned()
    } else {
        format!("Provider {name} could not be found")
    }
}

/// Where a provider is asked. `asked` : the scopes of the request (`scopes`, separated by commas), which some providers do
/// not take.
///
/// # Errors
///
/// In GoTrue's words : no such provider, settings which lack something.
pub fn endpoints(name: &str, provider: &Provider, asked: Option<&str>) -> Result<Endpoints, String> {
    let at = |default: &str| host(provider.url.as_deref(), default);
    let (authorize, token, api, own): (String, String, String, &[&str]) = match name {
        // (The addresses Apple's and Google's discovery documents say. A `url` of the settings is left alone, as there.)
        "apple" => (format!("{APPLE}/auth/authorize"), format!("{APPLE}/auth/token"), APPLE.into(), &["email", "name"]),
        "google" => (
            "https://accounts.google.com/o/oauth2/v2/auth".to_owned(),
            "https://oauth2.googleapis.com/token".to_owned(),
            GOOGLE.to_owned(),
            &["email", "profile"],
        ),
        "azure" => {
            let base = at("login.microsoftonline.com/common");
            (format!("{base}/oauth2/v2.0/authorize"), format!("{base}/oauth2/v2.0/token"), base, &["openid"])
        }
        "bitbucket" => {
            let base = at("bitbucket.org");
            let token = format!("{base}/site/oauth2/access_token");
            (format!("{base}/site/oauth2/authorize"), token, at("api.bitbucket.org") + "/2.0", &["account", "email"])
        }
        "discord" => {
            let api = at("discord.com") + "/api";
            (format!("{api}/oauth2/authorize"), format!("{api}/oauth2/token"), api, &["email", "identify"])
        }
        "facebook" => {
            let api = at("graph.facebook.com");
            (at("www.facebook.com") + "/dialog/oauth", format!("{api}/oauth/access_token"), api, &["email"])
        }
        "figma" => {
            let api = at("api.figma.com");
            (at("www.figma.com") + "/oauth", format!("{api}/v1/oauth/token"), api, &["current_user:read"])
        }
        "fly" => {
            let base = at("api.fly.io");
            (format!("{base}/oauth/authorize"), format!("{base}/oauth/token"), base, &["read"])
        }
        "github" => {
            let (base, mut api) = (at("github.com"), at("api.github.com"));
            if !api.ends_with("api.github.com") {
                api.push_str("/api/v3");
            }
            let token = format!("{base}/login/oauth/access_token");
            (format!("{base}/login/oauth/authorize"), token, api, &["user:email"])
        }
        "gitlab" => {
            let base = at("gitlab.com");
            (format!("{base}/oauth/authorize"), format!("{base}/oauth/token"), base, &["read_user"])
        }
        "kakao" => {
            let base = at("kauth.kakao.com");
            let scopes = &["account_email", "profile_image", "profile_nickname"];
            (format!("{base}/oauth/authorize"), format!("{base}/oauth/token"), at("kapi.kakao.com"), scopes)
        }
        "keycloak" => {
            let base = at("");
            let own = |path: &str| format!("{base}/protocol/openid-connect/{path}");
            (own("auth"), own("token"), base.clone(), &["profile", "email"])
        }
        "linkedin" | "linkedin_oidc" => {
            let base = at("api.linkedin.com");
            let scopes: &[&str] =
                if name == "linkedin" { &["r_emailaddress", "r_liteprofile"] } else { &["openid", "email", "profile"] };
            (format!("{base}/oauth/v2/authorization"), format!("{base}/oauth/v2/accessToken"), base, scopes)
        }
        "notion" => {
            let base = at("api.notion.com");
            (format!("{base}/v1/oauth/authorize"), format!("{base}/v1/oauth/token"), base, &[])
        }
        "slack" => {
            let base = at("slack.com");
            let scopes = &["profile", "email", "openid"];
            (format!("{base}/oauth/authorize"), format!("{base}/api/oauth.access"), format!("{base}/api"), scopes)
        }
        "slack_oidc" => {
            let base = at("slack.com");
            let token = format!("{base}/api/openid.connect.token");
            let scopes = &["profile", "email", "openid"];
            (format!("{base}/openid/connect/authorize"), token, format!("{base}/api"), scopes)
        }
        "snapchat" => {
            let base = at("accounts.snapchat.com");
            let scopes = &[
                "https://auth.snapchat.com/oauth2/api/user.external_id",
                "https://auth.snapchat.com/oauth2/api/user.display_name",
                "https://auth.snapchat.com/oauth2/api/user.bitmoji.avatar",
            ];
            let token = format!("{base}/accounts/oauth2/token");
            (format!("{base}/accounts/oauth2/auth"), token, at("kit.snapchat.com") + "/v1/me", scopes)
        }
        "spotify" => {
            let base = at("accounts.spotify.com");
            (format!("{base}/authorize"), format!("{base}/api/token"), at("api.spotify.com/v1"), &["user-read-email"])
        }
        "twitch" => {
            let base = at("id.twitch.tv");
            let scopes = &["user:read:email"];
            (format!("{base}/oauth2/authorize"), format!("{base}/oauth2/token"), at("api.twitch.tv"), scopes)
        }
        "twitter" => {
            let base = at("api.twitter.com");
            (format!("{base}/oauth/authenticate"), format!("{base}/oauth/access_token"), base, &[])
        }
        "vercel_marketplace" => {
            let base = at("api.vercel.com");
            (format!("{base}/oauth/v2/authorization"), format!("{base}/oauth/v2/accessToken"), base, &[])
        }
        "workos" => {
            let base = at("api.workos.com");
            (format!("{base}/sso/authorize"), format!("{base}/sso/token"), base, &[])
        }
        "x" => {
            let api = at("api.x.com");
            let scopes = &["users.email", "tweet.read", "users.read", "offline.access"];
            (at("x.com") + "/i/oauth2/authorize", format!("{api}/2/oauth2/token"), api, scopes)
        }
        "zoom" => {
            let base = at("zoom.us") + "/oauth";
            (format!("{base}/authorize"), format!("{base}/token"), at("api.zoom.us") + "/v2", &[])
        }
        other => return Err(missing(other)),
    };
    if provider.client().is_empty() {
        return Err("missing OAuth client ID".to_owned());
    }
    if provider.secret.is_empty() {
        return Err("missing OAuth secret".to_owned());
    }
    if name == "keycloak" && provider.url.as_deref().is_none_or(|url| url.trim().is_empty()) {
        return Err("unable to find URL for the Keycloak provider".to_owned());
    }
    let mut scopes: Vec<String> = own.iter().map(|scope| (*scope).to_owned()).collect();
    if let Some(asked) = asked.filter(|asked| !asked.is_empty())
        && !matches!(name, "apple" | "bitbucket" | "notion" | "twitter" | "workos" | "zoom")
    {
        scopes.extend(asked.split(',').map(str::to_owned));
    }
    // (Apple takes its client in the form alone, which GoTrue finds out by asking it twice.)
    Ok(Endpoints { authorize, token, api, scopes, in_the_form: matches!(name, "apple" | "kakao"), pkce: name == "x" })
}

/// The tokens a provider gave for a code.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Tokens {
    /// `access_token`.
    pub access: String,
    /// `token_type` : how the access token is given to the API of the provider.
    pub kind: String,
    /// `refresh_token`.
    pub refresh: String,
    /// `id_token`, for a provider of OpenID Connect.
    pub id_token: Option<String>,
    /// The whole answer (WorkOS gives the profile in it).
    pub answer: Map<String, Value>,
}

impl Tokens {
    /// The `Authorization` the access token is given with (`Token.Type`).
    fn authorization(&self) -> String {
        let kind = match self.kind.to_ascii_lowercase().as_str() {
            "" | "bearer" => "Bearer",
            "mac" => "MAC",
            "basic" => "Basic",
            _ => &self.kind,
        };
        format!("{kind} {}", self.access)
    }
}

/// What a code is exchanged with.
#[derive(Debug, Clone, Copy)]
pub struct Exchange<'a> {
    /// The client.
    pub client: &'a str,
    /// Its secret.
    pub secret: &'a str,
    /// The code the provider gave.
    pub code: &'a str,
    /// The address it gave the code to.
    pub redirect_uri: &'a str,
    /// The verifier of PKCE, for a provider which asked for a challenge.
    pub verifier: Option<&'a str>,
}

/// An answer of a token endpoint : JSON, or the pairs of a form (GitHub, Facebook of old), told by its type.
fn answer_object(headers: &[(String, String)], body: &[u8]) -> Option<Map<String, Value>> {
    let content = headers.iter().find(|(name, _)| name == "content-type").map_or("", |(_, value)| value.as_str());
    let content = content.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    if !matches!(content.as_str(), "application/x-www-form-urlencoded" | "text/plain") {
        return serde_json::from_slice(body).ok();
    }
    let pairs = url::form_urlencoded::parse(body);
    Some(pairs.map(|(name, value)| (name.into_owned(), Value::String(value.into_owned()))).collect())
}

/// Exchanges the code a provider gave back for its tokens, as Go's `oauth2` does.
///
/// # Errors
///
/// What the provider answered instead.
pub async fn exchange(endpoints: &Endpoints, with: &Exchange<'_>) -> Result<Tokens, String> {
    if endpoints.in_the_form {
        return exchanged(endpoints, with, false).await;
    }
    match exchanged(endpoints, with, true).await {
        Ok(tokens) => Ok(tokens),
        // It may want to hear who asks in the form.
        Err(_) => exchanged(endpoints, with, false).await,
    }
}

async fn exchanged(endpoints: &Endpoints, with: &Exchange<'_>, in_the_header: bool) -> Result<Tokens, String> {
    use base64::Engine as _;
    let mut form = std::collections::BTreeMap::new();
    let mut give = |name: &str, value: &str| form.insert(name.to_owned(), value.to_owned());
    give("grant_type", "authorization_code");
    give("code", with.code);
    give("redirect_uri", with.redirect_uri);
    if let Some(verifier) = with.verifier {
        give("code_verifier", verifier);
    }
    let mut headers = vec![
        ("accept".to_owned(), "application/json".to_owned()),
        ("content-type".to_owned(), "application/x-www-form-urlencoded".to_owned()),
        ("user-agent".to_owned(), "api-maker".to_owned()),
    ];
    if in_the_header {
        let pair = format!("{}:{}", go_escape(with.client), go_escape(with.secret));
        let pair = base64::engine::general_purpose::STANDARD.encode(pair);
        headers.push(("authorization".to_owned(), format!("Basic {pair}")));
    } else {
        give("client_id", with.client);
        give("client_secret", with.secret);
    }
    let asked = crate::fetch::Asked {
        method: "POST".to_owned(),
        url: endpoints.token.clone(),
        headers,
        body: go_encode(&form).into_bytes(),
    };
    let answered = crate::fetch::once(asked, PATIENCE, MOST_BYTES).await.map_err(|error| error.to_string())?;
    let answer = answer_object(&answered.headers, &answered.body)
        .ok_or_else(|| format!("the provider answered {} without tokens", answered.status))?;
    let text = |name: &str| answer.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    if !(200..300).contains(&answered.status) || !text("error").is_empty() {
        let said = [text("error_description"), text("error")].into_iter().find(|said| !said.is_empty());
        let said = said.unwrap_or_else(|| "no tokens".to_owned());
        return Err(format!("oauth2: cannot fetch token: {} {said}", answered.status));
    }
    let access = text("access_token");
    if access.is_empty() {
        return Err("oauth2: server response missing access_token".to_owned());
    }
    Ok(Tokens {
        access,
        kind: text("token_type"),
        refresh: text("refresh_token"),
        id_token: Some(text("id_token")).filter(|id| !id.is_empty()),
        answer,
    })
}

/// A JSON answer of the API of a provider, asked with its access token.
///
/// # Errors
///
/// When it did not answer, or not with JSON.
pub(super) async fn api_json(url: &str, tokens: &Tokens, more: &[(&str, &str)]) -> Result<Value, String> {
    let mut headers = vec![
        ("accept".to_owned(), "application/json".to_owned()),
        ("user-agent".to_owned(), "api-maker".to_owned()),
        ("authorization".to_owned(), tokens.authorization()),
    ];
    for (name, value) in more {
        headers.retain(|(known, _)| known != name);
        headers.push(((*name).to_owned(), (*value).to_owned()));
    }
    let asked = crate::fetch::Asked { method: "GET".to_owned(), url: url.to_owned(), headers, body: Vec::new() };
    let answered = crate::fetch::once(asked, PATIENCE, MOST_BYTES).await.map_err(|error| error.to_string())?;
    if !(200..300).contains(&answered.status) {
        return Err(format!("{url} answered {}", answered.status));
    }
    serde_json::from_slice(&answered.body).map_err(|error| format!("{url}: {error}"))
}

/// A text of a JSON value by its path (`kakao_account.profile.nickname`) : a number reads as its digits.
fn text_at(value: &Value, path: &str) -> String {
    match path.split('.').try_fold(value, |found, part| found.get(part)) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    }
}

fn flag_at(value: &Value, path: &str) -> bool {
    match path.split('.').try_fold(value, |found, part| found.get(part)) {
        Some(Value::Bool(flag)) => *flag,
        Some(Value::String(text)) => text == "true" || text == "1",
        Some(Value::Number(number)) => number.as_i64().is_some_and(|number| number != 0),
        _ => false,
    }
}

/// Two names with a space between them, nothing around them.
fn whole_name(first: &str, last: &str) -> String {
    format!("{first} {last}").trim().to_owned()
}

/// One email, the primary one.
pub(super) fn primary(email: &str, verified: bool) -> Vec<Email> {
    if email.is_empty() { Vec::new() } else { vec![Email { email: email.to_owned(), verified, primary: true }] }
}

/// What a provider says of the user its tokens are of.
///
/// # Errors
///
/// When its API did not answer, or said nothing GoTrue signs in with.
pub async fn user_data(
    name: &str,
    endpoints: &Endpoints,
    provider: &Provider,
    tokens: &Tokens,
    now: i64,
) -> Result<UserData, String> {
    let api = endpoints.api.as_str();
    let bearer = format!("Bearer {}", tokens.access);
    match name {
        "apple" | "google" | "azure" | "linkedin_oidc" | "vercel_marketplace" => {
            of_issuer(name, provider, tokens, now).await
        }
        "github" => {
            let user = api_json(&format!("{api}/user"), tokens, &[]).await?;
            Ok(of_github(&user, &api_json(&format!("{api}/user/emails"), tokens, &[]).await?, api))
        }
        "gitlab" => {
            let user = api_json(&format!("{api}/api/v4/user"), tokens, &[]).await?;
            Ok(of_gitlab(&user, &api_json(&format!("{api}/api/v4/user/emails"), tokens, &[]).await?, api))
        }
        "bitbucket" => {
            let user = api_json(&format!("{api}/user"), tokens, &[]).await?;
            Ok(of_bitbucket(&user, &api_json(&format!("{api}/user/emails"), tokens, &[]).await?, api))
        }
        "discord" => of_discord(&api_json(&format!("{api}/users/@me"), tokens, &[]).await?, api),
        "facebook" => {
            use hmac::{KeyInit as _, Mac as _};
            let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(provider.secret.as_bytes())
                .map_err(|error| error.to_string())?;
            mac.update(tokens.access.as_bytes());
            let proof = hex::encode(mac.finalize().into_bytes());
            let profile = format!("{api}/me?fields=email,first_name,last_name,name,picture");
            let user = api_json(&format!("{profile}&appsecret_proof={proof}"), tokens, &[]).await?;
            Ok(of_facebook(&user, &profile))
        }
        "figma" => Ok(of_figma(&api_json(&format!("{api}/v1/me"), tokens, &[]).await?, api)),
        "fly" => Ok(of_fly(&api_json(&format!("{api}/oauth/token/info"), tokens, &[]).await?, api)),
        "kakao" => Ok(of_kakao(&api_json(&format!("{api}/v2/user/me"), tokens, &[]).await?, api)),
        "keycloak" => {
            Ok(of_keycloak(&api_json(&format!("{api}/protocol/openid-connect/userinfo"), tokens, &[]).await?, api))
        }
        "linkedin" => {
            let me = "/v2/me?projection=(id,firstName,lastName,profilePicture(displayImage~:playableStreams))";
            let emails = "/v2/emailAddress?q=members&projection=(elements*(handle~))";
            let user = api_json(&format!("{api}{me}"), tokens, &[]).await?;
            of_linkedin(&user, &api_json(&format!("{api}{emails}"), tokens, &[]).await?, api)
        }
        "notion" => {
            let headers = [("notion-version", "2021-08-16"), ("authorization", bearer.as_str())];
            Ok(of_notion(&api_json(&format!("{api}/v1/users/me"), tokens, &headers).await?, api))
        }
        "slack" | "slack_oidc" => {
            let user = api_json(&format!("{api}/openid.connect.userInfo"), tokens, &[]).await?;
            Ok(of_slack(&user, api, name == "slack"))
        }
        "snapchat" => {
            let query = go_escape("{me { externalId displayName bitmoji { avatar id } email } }");
            Ok(of_snapchat(&api_json(&format!("{api}?query={query}"), tokens, &[]).await?))
        }
        "spotify" => Ok(of_spotify(&api_json(&format!("{api}/me"), tokens, &[]).await?, api)),
        "twitch" => {
            let headers = [("client-id", provider.client()), ("authorization", bearer.as_str())];
            of_twitch(&api_json(&format!("{api}/helix/users"), tokens, &headers).await?, api)
        }
        "workos" => Ok(of_workos(tokens.answer.get("profile").unwrap_or(&Value::Null), api)),
        "x" => {
            let fields = "id,name,username,confirmed_email,profile_image_url,url,created_at";
            Ok(of_x(&api_json(&format!("{api}/2/users/me?user.fields={fields}"), tokens, &[]).await?, api))
        }
        "zoom" => Ok(of_zoom(&api_json(&format!("{api}/users/me"), tokens, &[]).await?, api)),
        _ => Err(missing(name)),
    }
}

/// The user of a provider which says who somebody is in an ID token, checked with the keys of its issuer.
async fn of_issuer(name: &str, provider: &Provider, tokens: &Tokens, now: i64) -> Result<UserData, String> {
    let Some(token) = tokens.id_token.as_deref() else {
        return match name {
            // (Apple says it once, and LinkedIn when it was asked for. Nobody signs in without an email anyway.)
            "apple" | "linkedin_oidc" => Ok(UserData::default()),
            "google" => {
                let from = "https://www.googleapis.com/userinfo/v2/me";
                Ok(of_google(&api_json(from, tokens, &[]).await?, from))
            }
            _ => Err(format!("{name}: no OIDC ID token present in response")),
        };
    };
    let issuer = match name {
        "azure" => issuer_of_azure(token, provider)?,
        "google" => GOOGLE.to_owned(),
        "linkedin_oidc" => LINKEDIN.to_owned(),
        "vercel_marketplace" => VERCEL.to_owned(),
        _ => APPLE.to_owned(),
    };
    let discovery = crate::oidc::discover(&issuer).await?;
    let checks = crate::oidc::Checks {
        // Apple's tokens come from two issuers, which sign with the same keys.
        issuers: if name == "apple" { Vec::new() } else { issuers_of(&discovery.issuer) },
        audiences: vec![provider.client().to_owned()],
        access_token: Some(tokens.access.clone()),
        now,
    };
    let claims = crate::oidc::verify(token, &discovery, &checks).await.map_err(|error| error.to_string())?;
    of_id_token(&claims)
}

/// What the `iss` of the tokens of an issuer may be : itself, and what Google writes too.
pub(super) fn issuers_of(issuer: &str) -> Vec<String> {
    let mut issuers = vec![issuer.to_owned()];
    if issuer == GOOGLE {
        issuers.push("accounts.google.com".to_owned());
    }
    issuers
}

/// The issuer of an ID token of Azure : the one the settings name with their `url` (a tenant), else the token's own.
fn issuer_of_azure(token: &str, provider: &Provider) -> Result<String, String> {
    let (_, claims) = am_crypto::jws::read_unchecked(token).ok_or("azure: invalid ID token")?;
    let issuer = claims.get("iss").and_then(Value::as_str).unwrap_or_default().to_owned();
    let base = provider.url.as_deref().map(str::trim).filter(|url| !url.is_empty());
    let expected = base.map(|url| format!("{}/v2.0", url.strip_suffix('/').unwrap_or(url))).filter(|expected| {
        let any = ["common", "organizations"].map(|any| format!("https://login.microsoftonline.com/{any}/v2.0"));
        (is_azure(expected) || is_azure_ciam(expected)) && !any.contains(expected)
    });
    match expected {
        Some(expected) if is_azure_ciam(&expected) && !is_azure(&issuer) && !is_azure_ciam(&issuer) => {
            Err(format!("azure: ID token issuer not valid {issuer:?}"))
        }
        Some(expected) if expected != issuer => {
            Err(format!("azure: ID token issuer {issuer:?} does not match expected issuer {expected:?}"))
        }
        _ => Ok(issuer),
    }
}

/// A tenant of an issuer : `<tenant>/v2.0`, a slash at the end or not.
fn is_tenant(rest: &str) -> bool {
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    rest.strip_suffix("/v2.0").is_some_and(|tenant| !tenant.is_empty() && !tenant.contains('/'))
}

/// Azure's issuers : `https://login.microsoftonline.com/{tenant}/v2.0`.
pub(super) fn is_azure(issuer: &str) -> bool {
    issuer.strip_prefix("https://login.microsoftonline.com/").is_some_and(is_tenant)
}

/// The issuers of Azure for customers : `https://{name}.ciamlogin.com/{tenant}/v2.0`.
fn is_azure_ciam(issuer: &str) -> bool {
    let Some((name, rest)) = issuer.strip_prefix("https://").and_then(|rest| rest.split_once(".ciamlogin.com/")) else {
        return false;
    };
    let letters = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-';
    !name.is_empty() && name.bytes().all(letters) && is_tenant(rest)
}

/// Google's own API, for an answer without an ID token.
fn of_google(user: &Value, from: &str) -> UserData {
    let (id, name, email) = (text_at(user, "id"), text_at(user, "name"), text_at(user, "email"));
    let picture = text_at(user, "picture");
    UserData {
        emails: primary(&email, flag_at(user, "verified_email") || flag_at(user, "email_verified")),
        claims: Claims {
            iss: from.to_owned(),
            sub: id.clone(),
            name: name.clone(),
            picture: picture.clone(),
            avatar_url: picture,
            full_name: name,
            provider_id: id,
            ..Claims::default()
        },
    }
}

/// GitHub (`/user`, `/user/emails`).
#[must_use]
pub fn of_github(user: &Value, emails: &Value, api: &str) -> UserData {
    let (id, login, name) = (text_at(user, "id"), text_at(user, "login"), text_at(user, "name"));
    UserData {
        emails: listed(emails.as_array(), |email| Email {
            email: text_at(email, "email"),
            verified: flag_at(email, "verified"),
            primary: flag_at(email, "primary"),
        }),
        claims: Claims {
            iss: api.to_owned(),
            sub: id.clone(),
            name: name.clone(),
            preferred_username: login.clone(),
            avatar_url: text_at(user, "avatar_url"),
            full_name: name,
            provider_id: id,
            user_name: login,
            ..Claims::default()
        },
    }
}

/// The emails of a list, the empty ones left out.
fn listed(emails: Option<&Vec<Value>>, read: impl Fn(&Value) -> Email) -> Vec<Email> {
    emails.into_iter().flatten().map(read).filter(|email| !email.email.is_empty()).collect()
}

/// GitLab (`/api/v4/user`, `/api/v4/user/emails`) : the other emails it lists are not said verified.
#[must_use]
pub fn of_gitlab(user: &Value, emails: &Value, base: &str) -> UserData {
    let other = |email: &Value| Email { email: text_at(email, "email"), verified: false, primary: false };
    let mut found = listed(emails.as_array(), other);
    found.extend(primary(&text_at(user, "email"), !text_at(user, "confirmed_at").is_empty()));
    let (id, name, avatar) = (text_at(user, "id"), text_at(user, "name"), text_at(user, "avatar_url"));
    UserData { emails: found, claims: named(base, id, name, avatar) }
}

/// What most providers say : who somebody is, their name and their picture.
fn named(issuer: &str, id: String, name: String, picture: String) -> Claims {
    Claims {
        iss: issuer.to_owned(),
        sub: id.clone(),
        name: name.clone(),
        picture: picture.clone(),
        avatar_url: picture,
        full_name: name,
        provider_id: id,
        ..Claims::default()
    }
}

/// Bitbucket (`/user`, `/user/emails`).
#[must_use]
pub fn of_bitbucket(user: &Value, emails: &Value, api: &str) -> UserData {
    let emails = listed(emails.get("values").and_then(Value::as_array), |email| Email {
        email: text_at(email, "email"),
        verified: flag_at(email, "is_confirmed"),
        primary: flag_at(email, "is_primary"),
    });
    let (id, name) = (text_at(user, "uuid"), text_at(user, "display_name"));
    UserData { emails, claims: named(api, id, name, text_at(user, "avatar.href")) }
}

/// Discord (`/users/@me`).
///
/// # Errors
///
/// A user without a picture whose number (`discriminator`) is none.
pub fn of_discord(user: &Value, api: &str) -> Result<UserData, String> {
    let (id, avatar) = (text_at(user, "id"), text_at(user, "avatar"));
    let (username, discriminator) = (text_at(user, "username"), text_at(user, "discriminator"));
    let picture = if avatar.is_empty() {
        let number = discriminator.parse::<i64>().map_err(|error| error.to_string())?;
        format!("https://cdn.discordapp.com/embed/avatars/{}.png", number % 5)
    } else {
        let extension = if avatar.starts_with("a_") { "gif" } else { "png" };
        format!("https://cdn.discordapp.com/avatars/{id}/{avatar}.{extension}")
    };
    let claims = named(api, id, username.clone(), picture);
    Ok(UserData {
        emails: primary(&text_at(user, "email"), flag_at(user, "verified")),
        claims: Claims {
            name: format!("{username}#{discriminator}"),
            custom_claims: custom(json!({ "global_name": text_at(user, "global_name") })),
            ..claims
        },
    })
}

/// The claims which are a provider's own, written here.
fn custom(claims: Value) -> Option<Map<String, Value>> {
    if let Value::Object(claims) = claims { Some(claims) } else { None }
}

/// Facebook (`/me?fields=…`) : its emails are verified.
#[must_use]
pub fn of_facebook(user: &Value, profile: &str) -> UserData {
    let full = whole_name(&text_at(user, "first_name"), &text_at(user, "last_name"));
    let alias = text_at(user, "name");
    let claims = named(profile, text_at(user, "id"), full, text_at(user, "picture.data.url"));
    UserData {
        emails: primary(&text_at(user, "email"), true),
        claims: Claims { nickname: alias.clone(), slug: alias, ..claims },
    }
}

/// Figma (`/v1/me`) : its emails are verified.
#[must_use]
pub fn of_figma(user: &Value, api: &str) -> UserData {
    let claims = named(api, text_at(user, "id"), text_at(user, "handle"), text_at(user, "img_url"));
    UserData { emails: primary(&text_at(user, "email"), true), claims: Claims { picture: String::new(), ..claims } }
}

/// Fly (`/oauth/token/info`) : its emails are verified.
#[must_use]
pub fn of_fly(user: &Value, api: &str) -> UserData {
    let id = text_at(user, "user_id");
    let given = |name: &str| user.get(name).cloned().unwrap_or(Value::Null);
    let organization = |one: &Value| json!({ "id": text_at(one, "id"), "role": text_at(one, "role") });
    let organizations = user.get("organizations").and_then(Value::as_array);
    UserData {
        emails: primary(&text_at(user, "email"), true),
        claims: Claims {
            iss: api.to_owned(),
            sub: id.clone(),
            full_name: text_at(user, "user_name"),
            provider_id: id,
            custom_claims: custom(json!({
                "resource_owner_id": text_at(user, "resource_owner_id"),
                "organizations": organizations.map(|all| all.iter().map(organization).collect::<Vec<_>>()),
                "application": given("application"),
                "scope": given("scope"),
                "created_at": user.get("created_at").and_then(Value::as_i64).unwrap_or(0),
            })),
            ..Claims::default()
        },
    }
}

/// Kakao (`/v2/user/me`) : an email is verified when it is valid and verified.
#[must_use]
pub fn of_kakao(user: &Value, api: &str) -> UserData {
    let name = text_at(user, "kakao_account.profile.nickname");
    let verified = flag_at(user, "kakao_account.is_email_verified") && flag_at(user, "kakao_account.is_email_valid");
    let picture = text_at(user, "kakao_account.profile.profile_image_url");
    let claims = named(api, text_at(user, "id"), name.clone(), picture);
    UserData {
        emails: primary(&text_at(user, "kakao_account.email"), verified),
        claims: Claims { picture: String::new(), preferred_username: name.clone(), user_name: name, ..claims },
    }
}

/// Keycloak (`/protocol/openid-connect/userinfo`) : what else the realm says of a user is kept as it is
/// (`custom_claims`).
#[must_use]
pub fn of_keycloak(user: &Value, base: &str) -> UserData {
    let text = |name: &str| user.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    let mut other = user.as_object().cloned().unwrap_or_default();
    other.retain(|name, _| !matches!(name.as_str(), "name" | "sub" | "email" | "email_verified"));
    let verified = user.get("email_verified").and_then(Value::as_bool).unwrap_or(false);
    UserData {
        emails: primary(&text("email"), verified),
        claims: Claims { custom_claims: Some(other), ..named(base, text("sub"), text("name"), String::new()) },
    }
}

/// LinkedIn of old (`/v2/me`, `/v2/emailAddress`) : its emails are verified.
///
/// # Errors
///
/// A user without a name in their own language.
pub fn of_linkedin(user: &Value, emails: &Value, api: &str) -> Result<UserData, String> {
    let name = |which: &str| {
        let said = user.get(which).unwrap_or(&Value::Null);
        let locale =
            format!("{}_{}", text_at(said, "preferredLocale.language"), text_at(said, "preferredLocale.country"));
        let localized = said.get("localized").and_then(|names| names.get(&locale)).and_then(Value::as_str);
        localized.map(str::to_owned).ok_or_else(|| format!("linkedin: no {which} in {locale}"))
    };
    let picture = user.pointer("/profilePicture/displayImage~/elements/0/identifiers/0/identifier");
    let email = emails.pointer("/elements/0/handle~/emailAddress").and_then(Value::as_str).unwrap_or_default();
    let picture = picture.and_then(Value::as_str).unwrap_or_default().to_owned();
    let full = whole_name(&name("firstName")?, &name("lastName")?);
    Ok(UserData { emails: primary(email, true), claims: named(api, text_at(user, "id"), full, picture) })
}

/// Notion (`/v1/users/me`) : the owner of the integration.
#[must_use]
pub fn of_notion(user: &Value, api: &str) -> UserData {
    let text = |name: &str| text_at(user, &format!("bot.owner.user.{name}"));
    UserData {
        emails: primary(&text("person.email"), true),
        claims: named(api, text("id"), text("name"), text("avatar_url")),
    }
}

/// Slack (`/openid.connect.userInfo`). `of_old` : of its first way of signing in, which says no email verified or not : each
/// one counts as verified.
#[must_use]
pub fn of_slack(user: &Value, api: &str, of_old: bool) -> UserData {
    let own = |name: &str| user.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    let claims = named(api, own("https://slack.com/user_id"), text_at(user, "name"), text_at(user, "picture"));
    UserData {
        emails: primary(&text_at(user, "email"), of_old || flag_at(user, "email_verified")),
        claims: Claims {
            custom_claims: custom(json!({ "https://slack.com/team_id": own("https://slack.com/team_id") })),
            ..claims
        },
    }
}

/// Snapchat (`/v1/me`) : its emails are verified.
#[must_use]
pub fn of_snapchat(user: &Value) -> UserData {
    let text = |name: &str| text_at(user, &format!("data.me.{name}"));
    let name = text("displayName");
    UserData {
        emails: primary(&text("email"), true),
        claims: Claims { slug: name.clone(), ..named(SNAPCHAT, text("externalId"), name, text("bitmoji.avatar")) },
    }
}

/// Spotify (`/me`) : its largest image ; its emails are not said verified.
#[must_use]
pub fn of_spotify(user: &Value, api: &str) -> UserData {
    let size = |image: &Value| {
        let side = |name: &str| image.get(name).and_then(Value::as_i64).unwrap_or(0);
        side("height") * side("width")
    };
    let mut largest: Option<&Value> = None;
    for image in user.get("images").and_then(Value::as_array).into_iter().flatten() {
        if largest.is_none_or(|known| size(image) > size(known)) {
            largest = Some(image);
        }
    }
    let picture = largest.map(|image| text_at(image, "url")).unwrap_or_default();
    UserData {
        emails: primary(&text_at(user, "email"), false),
        claims: named(api, text_at(user, "id"), text_at(user, "display_name"), picture),
    }
}

/// Twitch (`/helix/users`) : its emails are verified.
///
/// # Errors
///
/// No user in the answer.
pub fn of_twitch(users: &Value, api: &str) -> Result<UserData, String> {
    let user = users.pointer("/data/0").ok_or("unable to find user with twitch provider")?;
    let text = |name: &str| text_at(user, name);
    let claims = named(api, text("id"), text("login"), text("profile_image_url"));
    Ok(UserData {
        emails: primary(&text("email"), true),
        claims: Claims {
            nickname: text("display_name"),
            slug: text("display_name"),
            custom_claims: custom(json!({
                "broadcaster_type": text("broadcaster_type"),
                "description": text("description"),
                "type": text("type"),
                "offline_image_url": text("offline_image_url"),
                "view_count": user.get("view_count").and_then(Value::as_i64).unwrap_or(0),
            })),
            ..claims
        },
    })
}

/// Twitter (`/1.1/account/verify_credentials.json`) : its emails are verified.
#[must_use]
pub fn of_twitter(user: &Value, from: &str) -> UserData {
    let login = text_at(user, "screen_name");
    let claims = named(from, text_at(user, "id_str"), text_at(user, "name"), text_at(user, "profile_image_url_https"));
    UserData {
        emails: primary(&text_at(user, "email"), true),
        claims: Claims { preferred_username: login.clone(), user_name: login, ..claims },
    }
}

/// WorkOS : the profile its token endpoint gives ; its emails are verified.
#[must_use]
pub fn of_workos(profile: &Value, api: &str) -> UserData {
    let text = |name: &str| text_at(profile, name);
    let full = whole_name(&text("first_name"), &text("last_name"));
    UserData {
        emails: primary(&text("email"), true),
        claims: Claims {
            custom_claims: custom(
                json!({ "connection_id": text("connection_id"), "organization_id": text("organization_id") }),
            ),
            ..named(api, text("id"), full, String::new())
        },
    }
}

/// X (`/2/users/me`) : it says confirmed emails alone.
#[must_use]
pub fn of_x(answer: &Value, api: &str) -> UserData {
    let text = |name: &str| text_at(answer, &format!("data.{name}"));
    let login = text("username");
    UserData {
        emails: primary(&text("confirmed_email"), true),
        claims: Claims {
            preferred_username: login.clone(),
            profile: format!("https://x.com/{login}"),
            website: text("url"),
            user_name: login,
            custom_claims: custom(json!({ "created_at": text("created_at") })),
            ..named(api, text("id"), text("name"), text("profile_image_url"))
        },
    }
}

/// Zoom (`/users/me`) : an email is verified unless the user signed up by email and did not confirm it.
#[must_use]
pub fn of_zoom(user: &Value, api: &str) -> UserData {
    let full = whole_name(&text_at(user, "first_name"), &text_at(user, "last_name"));
    let verified = text_at(user, "login_type") != "100" || flag_at(user, "verified");
    UserData {
        emails: primary(&text_at(user, "email"), verified),
        claims: named(api, text_at(user, "id"), full, text_at(user, "pic_url")),
    }
}

/// The issuer of Apple's ID tokens.
pub(super) const APPLE: &str = "https://appleid.apple.com";
/// The other issuer of Apple's ID tokens.
pub(super) const OTHER_APPLE: &str = "https://account.apple.com";
/// The issuer of Google's ID tokens.
pub(super) const GOOGLE: &str = "https://accounts.google.com";
/// The issuer of Facebook's ID tokens (Limited Login).
pub(super) const FACEBOOK: &str = "https://www.facebook.com";
/// The issuer of Kakao's ID tokens.
pub(super) const KAKAO: &str = "https://kauth.kakao.com";
/// The issuer of LinkedIn's ID tokens.
pub(super) const LINKEDIN: &str = "https://www.linkedin.com/oauth";
/// The issuer of Snapchat's ID tokens.
pub(super) const SNAPCHAT: &str = "https://accounts.snapchat.com/accounts/oauth2/token";
/// The issuer of the ID tokens of Vercel's marketplace.
pub(super) const VERCEL: &str = "https://marketplace.vercel.com";

/// What every ID token of Azure says, and no claim of a user is.
const NOT_OF_AZURE: &[&str] = &[
    "aud",
    "iss",
    "iat",
    "nbf",
    "exp",
    "c_hash",
    "at_hash",
    "aio",
    "nonce",
    "rh",
    "uti",
    "jti",
    "ver",
    "sub",
    "name",
    "preferred_username",
];

/// The user of an ID token, as GoTrue reads the tokens of each issuer (`ParseIDToken`).
///
/// # Errors
///
/// A token of LinkedIn which does not say whether its email is verified.
pub fn of_id_token(claims: &Map<String, Value>) -> Result<UserData, String> {
    let whole = Value::Object(claims.clone());
    let text = |name: &str| match claims.get(name) {
        Some(Value::String(text)) => text.clone(),
        _ => String::new(),
    };
    let (issuer, subject, email) = (text("iss"), text("sub"), text("email"));
    let own = Claims { iss: issuer.clone(), sub: subject.clone(), provider_id: subject.clone(), ..Claims::default() };
    Ok(match issuer.as_str() {
        GOOGLE => {
            let hosted = Some(text("hd")).filter(|domain| !domain.is_empty());
            UserData {
                emails: primary(&email, flag_at(&whole, "email_verified") || flag_at(&whole, "verified_email")),
                claims: Claims {
                    custom_claims: hosted.and_then(|domain| custom(json!({ "hd": domain }))),
                    ..named(&issuer, subject, text("name"), text("picture"))
                },
            }
        }
        LINKEDIN => {
            let verified = match claims.get("email_verified") {
                Some(Value::Bool(verified)) => *verified,
                Some(Value::String(said)) if matches!(said.as_str(), "true" | "TRUE" | "True" | "1" | "t" | "T") => {
                    true
                }
                Some(Value::String(said)) if matches!(said.as_str(), "false" | "FALSE" | "False" | "0" | "f" | "F") => {
                    false
                }
                _ => return Err("linkedin: the ID token does not say whether its email is verified".to_owned()),
            };
            UserData {
                emails: primary(&email, verified),
                claims: Claims {
                    name: whole_name(&text("given_name"), &text("family_name")),
                    given_name: text("given_name"),
                    family_name: text("family_name"),
                    locale: text("locale"),
                    picture: text("picture"),
                    ..own
                },
            }
        }
        KAKAO => UserData {
            emails: primary(&email, true),
            claims: Claims {
                name: text("nickname"),
                preferred_username: text("nickname"),
                picture: text("picture"),
                ..own
            },
        },
        VERCEL => {
            let user = Some(text("global_user_id")).filter(|id| !id.is_empty());
            let subject = user.map_or(subject, |id| format!("global_user_id:{id}"));
            UserData {
                emails: vec![Email { email: text("user_email"), verified: true, primary: true }],
                claims: Claims {
                    sub: subject.clone(),
                    provider_id: subject,
                    name: text("user_name"),
                    picture: text("user_avatar_url"),
                    ..own
                },
            }
        }
        FACEBOOK => UserData {
            emails: primary(&email, true),
            claims: Claims { name: text("name"), picture: text("picture"), ..own },
        },
        SNAPCHAT => UserData { emails: primary(&email, true), claims: Claims::of_token(claims) },
        APPLE | OTHER_APPLE => {
            let mut other = Map::new();
            if claims.get("is_private_email").is_some_and(|private| !private.is_null()) {
                other.insert("is_private_email".to_owned(), json!(flag_at(&whole, "is_private_email")));
            }
            if let Some(time) = claims.get("auth_time").filter(|time| time.is_number()) {
                other.insert("auth_time".to_owned(), time.clone());
            }
            if !text("transfer_sub").is_empty() {
                other.insert("transfer_sub".to_owned(), json!(text("transfer_sub")));
            }
            UserData {
                emails: vec![Email { email, verified: true, primary: true }],
                claims: Claims { custom_claims: Some(other).filter(|other| !other.is_empty()), ..own },
            }
        }
        _ if is_azure(&issuer) => {
            // `xms_edov` : whether the owner of the domain of the email verified it ; without it, an email is verified.
            let verified = match claims.get("xms_edov") {
                None | Some(Value::Null) => true,
                Some(Value::Bool(verified)) => *verified,
                Some(Value::String(said)) => said == "1" || said == "true",
                Some(_) => false,
            };
            let mut other = claims.clone();
            other.retain(|name, _| !NOT_OF_AZURE.contains(&name.as_str()));
            UserData {
                emails: primary(&email, verified),
                claims: Claims {
                    preferred_username: text("preferred_username"),
                    full_name: text("name"),
                    custom_claims: Some(other),
                    ..own
                },
            }
        }
        _ => {
            let read = Claims::of_token(claims);
            UserData { emails: primary(&read.email, read.email_verified), claims: read }
        }
    })
}

/// Apple says the name of a user once, on its first sign-in, in the form of its callback (`user`).
///
/// # Errors
///
/// A text which is no JSON.
pub fn apple_user_named(user: &str, data: &mut UserData) -> Result<(), String> {
    let said: Value = serde_json::from_str(user).map_err(|error| error.to_string())?;
    let full = whole_name(&text_at(&said, "name.firstName"), &text_at(&said, "name.lastName"));
    data.claims.name.clone_from(&full);
    data.claims.full_name = full;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider(url: Option<&str>) -> Provider {
        Provider {
            client_ids: vec!["id".to_owned()],
            secret: "secret".to_owned(),
            redirect_uri: None,
            url: url.map(str::to_owned),
            skip_nonce_check: false,
            email_optional: false,
        }
    }

    #[test]
    fn a_provider_which_is_off_is_told_from_one_there_is_not() {
        assert_eq!(missing("google"), "provider is not enabled");
        assert_eq!(missing("x"), "provider is not enabled");
        assert_eq!(missing("nobody"), "Provider nobody could not be found");
    }

    #[test]
    fn providers_are_asked_where_gotrue_asks_them() {
        let github = endpoints("github", &provider(None), Some("repo,gist")).unwrap();
        assert_eq!(github.authorize, "https://github.com/login/oauth/authorize");
        assert_eq!(github.token, "https://github.com/login/oauth/access_token");
        assert_eq!(github.api, "https://api.github.com");
        assert_eq!(github.scopes, ["user:email", "repo", "gist"]);
        let enterprise = endpoints("github", &provider(Some("https://git.corp.test/")), None).unwrap();
        assert_eq!(enterprise.authorize, "https://git.corp.test/login/oauth/authorize");
        assert_eq!(enterprise.api, "https://git.corp.test/api/v3");
        assert_eq!(enterprise.scopes, ["user:email"]);
        let keycloak = endpoints("keycloak", &provider(Some("https://id.test/realms/r")), None).unwrap();
        assert_eq!(keycloak.token, "https://id.test/realms/r/protocol/openid-connect/token");
        assert!(endpoints("keycloak", &provider(None), None).unwrap_err().contains("unable to find URL"));
        assert_eq!(endpoints("notion", &provider(None), Some("a")).unwrap().scopes, [""; 0], "it takes none");
        assert!(endpoints("x", &provider(None), None).unwrap().pkce);
        for name in KNOWN {
            let found = endpoints(name, &provider(Some("https://one.test")), None).unwrap();
            let own = ["apple", "google"].contains(name);
            assert_eq!(found.authorize.starts_with("https://one.test/"), !own, "{name} : {}", found.authorize);
        }
        let mut nobody = provider(None);
        nobody.client_ids.clear();
        assert_eq!(endpoints("github", &nobody, None).unwrap_err(), "missing OAuth client ID");
    }

    #[test]
    fn azure_is_told_by_its_issuer() {
        assert!(is_azure("https://login.microsoftonline.com/9188040d-6c67-4c5b-b112-36a304b66dad/v2.0"));
        assert!(!is_azure("https://login.microsoftonline.com.evil.test/t/v2.0"));
        assert!(is_azure_ciam("https://my-app.ciamlogin.com/tenant/v2.0/"));
        assert!(
            !is_azure_ciam("https://.ciamlogin.com/tenant/v2.0") && !is_azure_ciam("https://a.b.ciamlogin.com/t/v2.0")
        );
        let token = |issuer: &str| {
            use base64::Engine as _;
            let part = |value: Value| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(value.to_string());
            format!("{}.{}.x", part(json!({ "alg": "RS256" })), part(json!({ "iss": issuer })))
        };
        let of = |url: Option<&str>, issuer: &str| issuer_of_azure(&token(issuer), &provider(url));
        let (own, other) =
            ["one", "two"].map(|tenant| format!("https://login.microsoftonline.com/{tenant}/v2.0")).into();
        assert_eq!(of(None, &other), Ok(other.clone()), "any tenant");
        assert_eq!(of(Some("https://login.microsoftonline.com/common"), &other), Ok(other.clone()));
        assert_eq!(of(Some("https://login.microsoftonline.com/one/"), &own), Ok(own.clone()));
        assert!(of(Some("https://login.microsoftonline.com/one"), &other).unwrap_err().contains("does not match"));
    }

    #[test]
    fn github_says_its_emails_and_which_is_primary() {
        let user =
            json!({ "id": 583231, "login": "octocat", "name": "The Octocat", "avatar_url": "https://a.test/o.png" });
        let emails = json!([
            { "email": "octo@work.test", "verified": true, "primary": false },
            { "email": "octocat@github.test", "verified": true, "primary": true },
            { "email": "", "verified": false, "primary": false }
        ]);
        let mut data = of_github(&user, &emails, "https://api.github.com");
        assert_eq!(data.emails.len(), 2);
        data.settle_email();
        let map = data.claims.to_map();
        assert_eq!(
            Value::Object(map),
            json!({
                "iss": "https://api.github.com", "sub": "583231", "name": "The Octocat", "preferred_username": "octocat",
                "full_name": "The Octocat", "avatar_url": "https://a.test/o.png", "provider_id": "583231",
                "user_name": "octocat", "email": "octocat@github.test", "email_verified": true, "phone_verified": false
            })
        );
    }

    #[test]
    fn every_provider_is_read_as_gotrue_reads_it() {
        let gitlab = of_gitlab(
            &json!({ "id": 7, "name": "G", "email": "g@lab.test", "confirmed_at": "2024-01-01", "avatar_url": "p" }),
            &json!([{ "id": 1, "email": "other@lab.test" }]),
            "https://gitlab.com",
        );
        assert_eq!(gitlab.emails[1], Email { email: "g@lab.test".to_owned(), verified: true, primary: true });
        assert!(!gitlab.emails[0].verified);
        let discord = of_discord(
            &json!({ "id": "80351110224678912", "username": "Nelly", "discriminator": "1337", "avatar": "a_8342729096ea3675442027381ff50dfe", "email": "nelly@discord.test", "verified": true, "global_name": "N" }),
            "https://discord.com/api",
        )
        .unwrap();
        assert_eq!(discord.claims.name, "Nelly#1337");
        assert_eq!(
            discord.claims.picture,
            "https://cdn.discordapp.com/avatars/80351110224678912/a_8342729096ea3675442027381ff50dfe.gif"
        );
        assert!(of_discord(&json!({ "id": "1" }), "x").is_err(), "no picture, and no number to choose one by");
        let plain = of_discord(&json!({ "id": "1", "username": "n", "discriminator": "0" }), "x").unwrap();
        assert_eq!(plain.claims.picture, "https://cdn.discordapp.com/embed/avatars/0.png");
        assert!(plain.emails.is_empty());
        let facebook = of_facebook(
            &json!({ "id": "10", "first_name": "Fae", "last_name": "Book", "name": "fae.b", "email": "f@b.test", "picture": { "data": { "url": "u" } } }),
            "https://graph.facebook.com/me?fields=email,first_name,last_name,name,picture",
        );
        assert_eq!(facebook.claims.full_name, "Fae Book");
        assert_eq!(facebook.claims.slug, "fae.b");
        assert!(facebook.emails[0].verified);
        let spotify = of_spotify(
            &json!({ "id": "s", "display_name": "S", "email": "s@s.test", "images": [{ "url": "small", "height": 64, "width": 64 }, { "url": "big", "height": 300, "width": 300 }] }),
            "https://api.spotify.com/v1",
        );
        assert_eq!(spotify.claims.avatar_url, "big");
        assert!(!spotify.emails[0].verified, "Spotify does not say");
        let zoom = of_zoom(&json!({ "id": "z", "email": "z@z.test", "login_type": "100", "verified": 0 }), "x");
        assert!(!zoom.emails[0].verified, "signed up by email, not confirmed");
        let kakao = of_kakao(
            &json!({ "id": 12, "kakao_account": { "email": "k@k.test", "is_email_valid": true, "is_email_verified": true, "profile": { "nickname": "K" } } }),
            "https://kapi.kakao.com",
        );
        assert!(kakao.emails[0].verified);
        assert_eq!(kakao.claims.sub, "12");
        let slack = of_slack(
            &json!({ "https://slack.com/user_id": "U1", "https://slack.com/team_id": "T1", "email": "s@l.test", "name": "Sl" }),
            "https://slack.com/api",
            false,
        );
        assert!(!slack.emails[0].verified, "Slack says when one is");
        assert_eq!(slack.claims.custom_claims.unwrap()["https://slack.com/team_id"], "T1");
        let twitch =
            of_twitch(&json!({ "data": [{ "id": "t", "login": "tw", "email": "t@t.test", "view_count": 3 }] }), "x")
                .unwrap();
        assert_eq!(twitch.claims.custom_claims.unwrap()["view_count"], 3);
        assert!(of_bitbucket(&json!({ "uuid": "{b}" }), &json!({ "values": [] }), "x").emails.is_empty());
        let keycloak = |user: Value| of_keycloak(&user, "https://id.test/realms/r").claims.to_map();
        assert_eq!(keycloak(json!({ "sub": "k", "groups": ["a"] }))["custom_claims"], json!({ "groups": ["a"] }));
        assert_eq!(keycloak(json!({ "sub": "k" }))["custom_claims"], json!({}), "kept empty too");
    }

    #[test]
    fn id_tokens_are_read_as_their_provider_writes_them() {
        let read = |claims: Value| of_id_token(claims.as_object().unwrap());
        let apple =
            read(json!({ "iss": "https://appleid.apple.com", "sub": "001.a", "email": "x@privaterelay.appleid.com",
            "email_verified": "true", "is_private_email": "true", "auth_time": 1, "transfer_sub": "t" }))
            .unwrap();
        assert!(apple.emails[0].verified);
        let said = json!({ "is_private_email": true, "auth_time": 1, "transfer_sub": "t" });
        assert_eq!(apple.claims.custom_claims.as_ref(), said.as_object());
        let azure =
            read(json!({ "iss": "https://login.microsoftonline.com/t/v2.0", "sub": "az", "email": "a@corp.test",
            "xms_edov": "0", "tid": "t", "name": "A", "oid": "o", "nonce": "n", "groups": ["g"] }))
            .unwrap();
        assert!(!azure.emails[0].verified, "the domain of the email is not verified");
        let map = azure.claims.to_map();
        assert_eq!((map.get("name"), map.get("full_name")), (None, Some(&json!("A"))));
        let own = json!({ "email": "a@corp.test", "xms_edov": "0", "tid": "t", "oid": "o", "groups": ["g"] });
        assert_eq!(map["custom_claims"], own, "every other claim");
        let google = read(json!({ "iss": "https://accounts.google.com", "sub": "g", "email": "g@gmail.test",
            "email_verified": true, "name": "G", "picture": "p", "hd": "corp.test" }))
        .unwrap();
        let map = google.claims.to_map();
        assert_eq!(map.get("custom_claims"), Some(&json!({ "hd": "corp.test" })));
        assert_eq!(map.get("provider_id"), Some(&json!("g")));
        let linkedin = |verified: Value| {
            read(
                json!({ "iss": "https://www.linkedin.com/oauth", "sub": "l", "email": "l@l.test", "email_verified": verified,
                "given_name": "Lin", "family_name": "Ked", "locale": "en_US" }),
            )
        };
        let named = linkedin(json!("true")).unwrap();
        assert!(named.emails[0].verified);
        assert_eq!((named.claims.name.as_str(), named.claims.locale.as_str()), ("Lin Ked", "en_US"));
        assert!(linkedin(Value::Null).is_err(), "it says whether the email is verified");
        let vercel =
            read(json!({ "iss": VERCEL, "sub": "s", "global_user_id": "7", "user_email": "v@v.test" })).unwrap();
        assert_eq!((vercel.claims.sub.as_str(), vercel.emails[0].email.as_str()), ("global_user_id:7", "v@v.test"));
        // Any other issuer : the claims as they are, times and numbers as Go writes them.
        let generic =
            read(json!({ "iss": "https://id.test", "sub": "k", "aud": "c", "exp": 5, "iat": 4.5, "email": "k@id.test",
            "email_verified": true, "updated_at": 1_700_000_000, "team": "x" }))
            .unwrap();
        let map = Value::Object(generic.claims.to_map());
        assert_eq!(
            map.to_string(),
            Value::to_string(&json!({ "iss": "https://id.test", "sub": "k", "updated_at": "2023-11-14T22:13:20Z",
                "email": "k@id.test", "aud": ["c"], "iat": 4.5, "exp": 5, "email_verified": true, "phone_verified": false }))
        );
        assert!(read(json!({ "iss": "https://id.test", "sub": "k" })).unwrap().emails.is_empty());
        let mut named = apple;
        apple_user_named(r#"{"name":{"firstName":"Ann","lastName":"Apple"}}"#, &mut named).unwrap();
        assert_eq!(named.claims.full_name, "Ann Apple");
        assert!(apple_user_named("Ann", &mut named).is_err());
    }

    #[test]
    fn claims_of_another_kind_do_not_fit() {
        let fits = |claims: Value| Claims::fits(claims.as_object().unwrap());
        assert!(fits(
            json!({ "sub": "a", "aud": ["b"], "iat": 1, "email_verified": true, "updated_at": "2024-01-01T00:00:00Z",
            "custom_claims": {}, "other": [1], "name": null })
        ));
        for wrong in [
            json!({ "sub": 1 }),
            json!({ "aud": [1] }),
            json!({ "email_verified": "true" }),
            json!({ "updated_at": "x" }),
        ] {
            assert!(!fits(wrong.clone()), "{wrong}");
        }
    }
}
