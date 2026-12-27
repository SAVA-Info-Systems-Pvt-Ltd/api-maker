//! The OAuth providers of Auth : where their sign-in pages are, how the code they give back is exchanged for their
//! tokens, and what their APIs say of the user, read as GoTrue reads it (`internal/api/provider`). The user is told as
//! GoTrue tells it : the emails it has (which one is verified, which one is the primary one), and the claims its
//! identity keeps (`identity_data`), the same keys left out when they have no value.
//!
//! A provider with an address of its own in the settings (`url`) is asked there : GitHub Enterprise, a GitLab of its
//! own, a realm of Keycloak, a tenant of Azure.

use serde_json::{Map, Value, json};

use super::Provider;

/// How long a provider may take to answer.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(20);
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
    /// `updated_at`.
    pub updated_at: String,
    /// `email`.
    pub email: String,
    /// `email_verified` : always kept.
    pub email_verified: bool,
    /// `phone`.
    pub phone: String,
    /// `phone_verified` : always kept.
    pub phone_verified: bool,
    /// `custom_claims` : what is the provider's own.
    pub custom_claims: Map<String, Value>,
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
            ("email", &self.email),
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
        if !self.aud.is_empty() {
            map.insert("aud".to_owned(), json!(self.aud));
        }
        if self.iat != 0.0 {
            map.insert("iat".to_owned(), json!(self.iat));
        }
        if self.exp != 0.0 {
            map.insert("exp".to_owned(), json!(self.exp));
        }
        map.insert("email_verified".to_owned(), json!(self.email_verified));
        map.insert("phone_verified".to_owned(), json!(self.phone_verified));
        if !self.custom_claims.is_empty() {
            map.insert("custom_claims".to_owned(), Value::Object(self.custom_claims.clone()));
        }
        map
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
            updated_at: text("updated_at"),
            email: text("email"),
            email_verified: flag("email_verified"),
            phone: text("phone"),
            phone_verified: flag("phone_verified"),
            custom_claims: claims.get("custom_claims").and_then(Value::as_object).cloned().unwrap_or_default(),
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

/// Where a provider is asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    /// Its sign-in page.
    pub authorize: String,
    /// Where a code is exchanged.
    pub token: String,
    /// Its API (or its issuer, for a provider of OpenID Connect).
    pub api: String,
    /// The scopes GoTrue always asks for.
    pub scopes: &'static [&'static str],
    /// The client says who it is in the header (`Basic`), not in the form.
    pub basic: bool,
}

/// An address given in the settings, else the default host (`chooseHost`).
fn host(base: Option<&String>, default: &str) -> String {
    match base.map(|base| base.trim()).filter(|base| !base.is_empty()) {
        Some(base) => base.trim_end_matches('/').to_owned(),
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

/// The error of a provider which is not among the ones which are on : one GoTrue knows is not enabled, any other is
/// none.
pub(super) fn missing(name: &str) -> super::AuthError {
    let why = if KNOWN.contains(&name) {
        "provider is not enabled".to_owned()
    } else {
        format!("Provider {name} could not be found")
    };
    super::AuthError::validation(format!("Unsupported provider: {why}"))
}

/// Where a provider is asked ; `None` for a provider this engine does not sign in with (Twitter's OAuth 1.0a).
#[must_use]
pub fn endpoints(name: &str, provider: &Provider) -> Option<Endpoints> {
    let url = provider.url.as_ref();
    let made = |authorize: String, token: String, api: String, scopes: &'static [&'static str]| Endpoints {
        authorize,
        token,
        api,
        scopes,
        basic: false,
    };
    Some(match name {
        "github" => {
            let auth = host(url, "github.com");
            let mut api = host(url, "api.github.com");
            if !api.ends_with("api.github.com") {
                api.push_str("/api/v3");
            }
            made(
                format!("{auth}/login/oauth/authorize"),
                format!("{auth}/login/oauth/access_token"),
                api,
                &["user:email"],
            )
        }
        // The authorization endpoint of Google's discovery document, which GoTrue reads.
        "google" => made(
            "https://accounts.google.com/o/oauth2/v2/auth".to_owned(),
            "https://oauth2.googleapis.com/token".to_owned(),
            "https://accounts.google.com".to_owned(),
            &["email", "profile"],
        ),
        "gitlab" => {
            let base = host(url, "gitlab.com");
            made(format!("{base}/oauth/authorize"), format!("{base}/oauth/token"), base, &["read_user"])
        }
        "bitbucket" => made(
            "https://bitbucket.org/site/oauth2/authorize".to_owned(),
            "https://bitbucket.org/site/oauth2/access_token".to_owned(),
            "https://api.bitbucket.org/2.0".to_owned(),
            &["account", "email"],
        ),
        "discord" => made(
            "https://discord.com/api/oauth2/authorize".to_owned(),
            "https://discord.com/api/oauth2/token".to_owned(),
            "https://discord.com/api".to_owned(),
            &["email", "identify"],
        ),
        "facebook" => made(
            "https://www.facebook.com/dialog/oauth".to_owned(),
            "https://graph.facebook.com/oauth/access_token".to_owned(),
            "https://graph.facebook.com".to_owned(),
            &["email"],
        ),
        "azure" => {
            let base = host(url, "login.microsoftonline.com/common");
            made(format!("{base}/oauth2/v2.0/authorize"), format!("{base}/oauth2/v2.0/token"), base, &["openid"])
        }
        "apple" => made(
            "https://appleid.apple.com/auth/authorize".to_owned(),
            "https://appleid.apple.com/auth/token".to_owned(),
            "https://appleid.apple.com".to_owned(),
            &["email", "name"],
        ),
        "linkedin_oidc" => made(
            "https://www.linkedin.com/oauth/v2/authorization".to_owned(),
            "https://www.linkedin.com/oauth/v2/accessToken".to_owned(),
            "https://api.linkedin.com".to_owned(),
            &["openid", "email", "profile"],
        ),
        "slack_oidc" => made(
            "https://slack.com/openid/connect/authorize".to_owned(),
            "https://slack.com/api/openid.connect.token".to_owned(),
            "https://slack.com/api".to_owned(),
            &["profile", "email", "openid"],
        ),
        "spotify" => made(
            "https://accounts.spotify.com/authorize".to_owned(),
            "https://accounts.spotify.com/api/token".to_owned(),
            "https://api.spotify.com/v1".to_owned(),
            &["user-read-email"],
        ),
        "twitch" => made(
            "https://id.twitch.tv/oauth2/authorize".to_owned(),
            "https://id.twitch.tv/oauth2/token".to_owned(),
            "https://api.twitch.tv".to_owned(),
            &["user:read:email"],
        ),
        "notion" => Endpoints {
            basic: true,
            ..made(
                "https://api.notion.com/v1/oauth/authorize".to_owned(),
                "https://api.notion.com/v1/oauth/token".to_owned(),
                "https://api.notion.com".to_owned(),
                &[],
            )
        },
        "zoom" => Endpoints {
            basic: true,
            ..made(
                "https://zoom.us/oauth/authorize".to_owned(),
                "https://zoom.us/oauth/token".to_owned(),
                "https://api.zoom.us/v2".to_owned(),
                &[],
            )
        },
        "figma" => made(
            "https://www.figma.com/oauth".to_owned(),
            "https://www.figma.com/api/oauth/token".to_owned(),
            "https://api.figma.com".to_owned(),
            &["files:read"],
        ),
        "keycloak" => {
            let base = url.map(|url| url.trim_end_matches('/').to_owned()).unwrap_or_default();
            made(
                format!("{base}/protocol/openid-connect/auth"),
                format!("{base}/protocol/openid-connect/token"),
                base,
                &["profile", "email"],
            )
        }
        "workos" => {
            let base = host(url, "api.workos.com");
            made(format!("{base}/sso/authorize"), format!("{base}/sso/token"), base, &[])
        }
        "kakao" => made(
            "https://kauth.kakao.com/oauth/authorize".to_owned(),
            "https://kauth.kakao.com/oauth/token".to_owned(),
            "https://kapi.kakao.com".to_owned(),
            &["account_email", "profile_image", "profile_nickname"],
        ),
        _ => return None,
    })
}

/// The scopes asked of a provider : its own, then the ones of the request (`scopes`, separated by commas), with
/// spaces between them.
#[must_use]
pub fn scopes(own: &[&str], asked: Option<&str>) -> String {
    let mut all: Vec<String> = own.iter().map(|scope| (*scope).to_owned()).collect();
    if let Some(asked) = asked.filter(|asked| !asked.is_empty()) {
        all.extend(asked.split(',').map(str::to_owned));
    }
    all.join(" ")
}

/// The tokens a provider gave for a code.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Tokens {
    /// `access_token`.
    pub access: String,
    /// `refresh_token`.
    pub refresh: String,
    /// `id_token`, for a provider of OpenID Connect.
    pub id_token: Option<String>,
    /// The whole answer (WorkOS gives the profile in it).
    pub answer: Map<String, Value>,
}

/// A text value of a form.
fn form_encode(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

/// A JSON answer, or a form of pairs (what GitHub answers without `Accept`), as a JSON object.
fn answer_object(body: &[u8]) -> Option<Map<String, Value>> {
    if let Ok(Value::Object(object)) = serde_json::from_slice::<Value>(body) {
        return Some(object);
    }
    let text = std::str::from_utf8(body).ok()?;
    let pairs: Map<String, Value> = url::form_urlencoded::parse(text.as_bytes())
        .map(|(name, value)| (name.into_owned(), Value::String(value.into_owned())))
        .collect();
    pairs.contains_key("access_token").then_some(pairs)
}

/// Exchanges the code a provider gave back for its tokens.
///
/// # Errors
///
/// What the provider answered instead.
pub async fn exchange(
    endpoints: &Endpoints,
    provider: &Provider,
    code: &str,
    redirect_uri: &str,
) -> Result<Tokens, String> {
    use base64::Engine as _;
    let mut form =
        format!("code={}&grant_type=authorization_code&redirect_uri={}", form_encode(code), form_encode(redirect_uri));
    let mut headers = vec![
        ("accept".to_owned(), "application/json".to_owned()),
        ("content-type".to_owned(), "application/x-www-form-urlencoded".to_owned()),
        ("user-agent".to_owned(), "api-maker".to_owned()),
    ];
    if endpoints.basic {
        let pair = format!("{}:{}", form_encode(&provider.client_id), form_encode(&provider.secret));
        headers.push((
            "authorization".to_owned(),
            format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(pair)),
        ));
    } else {
        form.push_str(&format!(
            "&client_id={}&client_secret={}",
            form_encode(&provider.client_id),
            form_encode(&provider.secret)
        ));
    }
    let asked = crate::fetch::Asked {
        method: "POST".to_owned(),
        url: endpoints.token.clone(),
        headers,
        body: form.into_bytes(),
    };
    let answered = crate::fetch::once(asked, PATIENCE, MOST_BYTES).await.map_err(|error| error.to_string())?;
    let answer = answer_object(&answered.body)
        .ok_or_else(|| format!("the provider answered {} without tokens", answered.status))?;
    if !(200..300).contains(&answered.status) || answer.contains_key("error") {
        let said = answer
            .get("error_description")
            .or_else(|| answer.get("error"))
            .and_then(Value::as_str)
            .unwrap_or("no tokens");
        return Err(format!("oauth2: cannot fetch token: {} {said}", answered.status));
    }
    let text = |name: &str| answer.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    let access = text("access_token");
    if access.is_empty() {
        return Err("oauth2: server response missing access_token".to_owned());
    }
    Ok(Tokens {
        access,
        refresh: text("refresh_token"),
        id_token: Some(text("id_token")).filter(|id| !id.is_empty()),
        answer,
    })
}

/// A JSON answer of the API of a provider, asked with its access token.
async fn api_json(url: &str, access: &str, more: &[(&str, String)]) -> Result<Value, String> {
    let mut headers = vec![
        ("authorization".to_owned(), format!("Bearer {access}")),
        ("accept".to_owned(), "application/json".to_owned()),
        ("user-agent".to_owned(), "api-maker".to_owned()),
    ];
    headers.extend(more.iter().map(|(name, value)| ((*name).to_owned(), value.clone())));
    let asked = crate::fetch::Asked { method: "GET".to_owned(), url: url.to_owned(), headers, body: Vec::new() };
    let answered = crate::fetch::once(asked, PATIENCE, MOST_BYTES).await.map_err(|error| error.to_string())?;
    if !(200..300).contains(&answered.status) {
        return Err(format!("{url} answered {}", answered.status));
    }
    serde_json::from_slice(&answered.body).map_err(|error| format!("{url}: {error}"))
}

/// A text of a JSON value by its path (`kakao_account.profile.nickname`) : a number reads as its digits.
fn text_at(value: &Value, path: &str) -> String {
    let mut found = value;
    for part in path.split('.') {
        match found.get(part) {
            Some(next) => found = next,
            None => return String::new(),
        }
    }
    match found {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    }
}

fn flag_at(value: &Value, path: &str) -> bool {
    let mut found = value;
    for part in path.split('.') {
        match found.get(part) {
            Some(next) => found = next,
            None => return false,
        }
    }
    match found {
        Value::Bool(flag) => *flag,
        Value::String(text) => text == "true" || text == "1",
        Value::Number(number) => number.as_i64().is_some_and(|number| number != 0),
        _ => false,
    }
}

/// One email, the primary one.
fn primary(email: &str, verified: bool) -> Vec<Email> {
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
) -> Result<UserData, String> {
    let api = endpoints.api.as_str();
    let access = tokens.access.as_str();
    match name {
        "github" => {
            let user = api_json(&format!("{api}/user"), access, &[]).await?;
            let emails = api_json(&format!("{api}/user/emails"), access, &[]).await?;
            Ok(of_github(&user, &emails, api))
        }
        "gitlab" => {
            let user = api_json(&format!("{api}/api/v4/user"), access, &[]).await?;
            let emails = api_json(&format!("{api}/api/v4/user/emails"), access, &[]).await.unwrap_or(Value::Null);
            Ok(of_gitlab(&user, &emails, api))
        }
        "bitbucket" => {
            let user = api_json(&format!("{api}/user"), access, &[]).await?;
            let emails = api_json(&format!("{api}/user/emails"), access, &[]).await?;
            of_bitbucket(&user, &emails, api)
        }
        "discord" => of_discord(&api_json(&format!("{api}/users/@me"), access, &[]).await?, api),
        "facebook" => {
            use hmac::{KeyInit as _, Mac as _};
            let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(provider.secret.as_bytes())
                .map_err(|error| error.to_string())?;
            mac.update(access.as_bytes());
            let proof = hex::encode(mac.finalize().into_bytes());
            let profile = format!("{api}/me?fields=email,first_name,last_name,name,picture");
            let user = api_json(&format!("{profile}&appsecret_proof={proof}"), access, &[]).await?;
            Ok(of_facebook(&user, &profile))
        }
        "spotify" => Ok(of_spotify(&api_json(&format!("{api}/me"), access, &[]).await?, api)),
        "twitch" => {
            let users =
                api_json(&format!("{api}/helix/users"), access, &[("client-id", provider.client_id.clone())]).await?;
            of_twitch(&users, api)
        }
        "notion" => {
            let user =
                api_json(&format!("{api}/v1/users/me"), access, &[("notion-version", "2021-08-16".to_owned())]).await?;
            Ok(of_notion(&user, api))
        }
        "zoom" => Ok(of_zoom(&api_json(&format!("{api}/users/me"), access, &[]).await?, api)),
        "figma" => Ok(of_figma(&api_json(&format!("{api}/v1/me"), access, &[]).await?, api)),
        "keycloak" => {
            let user = api_json(&format!("{api}/protocol/openid-connect/userinfo"), access, &[]).await?;
            Ok(of_keycloak(&user, api))
        }
        "linkedin_oidc" => Ok(of_linkedin(&api_json(&format!("{api}/v2/userinfo"), access, &[]).await?)),
        "slack_oidc" => Ok(of_slack(&api_json(&format!("{api}/openid.connect.userInfo"), access, &[]).await?, api)),
        "kakao" => Ok(of_kakao(&api_json(&format!("{api}/v2/user/me"), access, &[]).await?, api)),
        "workos" => Ok(of_workos(tokens.answer.get("profile").unwrap_or(&Value::Null), api)),
        "google" | "azure" | "apple" => {
            // The ID token came straight from the provider's token endpoint, over TLS : OpenID Connect allows taking it
            // without checking its signature (Core 3.1.3.7, 6). Its audience is checked.
            let token =
                tokens.id_token.as_deref().ok_or_else(|| format!("{name}: no OIDC ID token present in response"))?;
            let (_, claims) =
                am_crypto::jws::read_unchecked(token).ok_or_else(|| format!("{name}: the ID token is malformed"))?;
            let audiences = crate::oidc::audiences_of(&claims);
            let clients: Vec<&str> = provider.client_id.split(',').map(str::trim).collect();
            if !audiences.iter().any(|audience| clients.contains(&audience.as_str())) {
                return Err(format!("{name}: the ID token is for another client"));
            }
            of_id_token(name, &claims)
        }
        _ => Err(format!("Unsupported provider: {name}")),
    }
}

/// GitHub (`/user`, `/user/emails`).
#[must_use]
pub fn of_github(user: &Value, emails: &Value, api: &str) -> UserData {
    let id = text_at(user, "id");
    let login = text_at(user, "login");
    let name = text_at(user, "name");
    let listed = emails.as_array().cloned().unwrap_or_default();
    UserData {
        emails: listed
            .iter()
            .filter(|email| !text_at(email, "email").is_empty())
            .map(|email| Email {
                email: text_at(email, "email"),
                verified: flag_at(email, "verified"),
                primary: flag_at(email, "primary"),
            })
            .collect(),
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

/// GitLab (`/api/v4/user`, `/api/v4/user/emails`) : the other emails it lists are not said verified.
#[must_use]
pub fn of_gitlab(user: &Value, emails: &Value, base: &str) -> UserData {
    let mut found: Vec<Email> = emails
        .as_array()
        .map(|listed| {
            listed
                .iter()
                .filter(|email| !text_at(email, "email").is_empty())
                .map(|email| Email { email: text_at(email, "email"), verified: false, primary: false })
                .collect()
        })
        .unwrap_or_default();
    let own = text_at(user, "email");
    if !own.is_empty() {
        found.push(Email { email: own, verified: !text_at(user, "confirmed_at").is_empty(), primary: true });
    }
    let id = text_at(user, "id");
    let name = text_at(user, "name");
    let avatar = text_at(user, "avatar_url");
    UserData {
        emails: found,
        claims: Claims {
            iss: base.to_owned(),
            sub: id.clone(),
            name: name.clone(),
            picture: avatar.clone(),
            avatar_url: avatar,
            full_name: name,
            provider_id: id,
            ..Claims::default()
        },
    }
}

/// Bitbucket (`/user`, `/user/emails`).
///
/// # Errors
///
/// A user without an email.
pub fn of_bitbucket(user: &Value, emails: &Value, api: &str) -> Result<UserData, String> {
    let found: Vec<Email> = emails
        .get("values")
        .and_then(Value::as_array)
        .map(|listed| {
            listed
                .iter()
                .filter(|email| !text_at(email, "email").is_empty())
                .map(|email| Email {
                    email: text_at(email, "email"),
                    verified: flag_at(email, "is_confirmed"),
                    primary: flag_at(email, "is_primary"),
                })
                .collect()
        })
        .unwrap_or_default();
    if found.is_empty() {
        return Err("unable to find email with Bitbucket provider".to_owned());
    }
    let id = text_at(user, "uuid");
    let name = text_at(user, "display_name");
    let avatar = text_at(user, "links.avatar.href");
    Ok(UserData {
        emails: found,
        claims: Claims {
            iss: api.to_owned(),
            sub: id.clone(),
            name: name.clone(),
            picture: avatar.clone(),
            avatar_url: avatar,
            full_name: name,
            provider_id: id,
            ..Claims::default()
        },
    })
}

/// Discord (`/users/@me`).
///
/// # Errors
///
/// A user without an email.
pub fn of_discord(user: &Value, api: &str) -> Result<UserData, String> {
    let email = text_at(user, "email");
    if email.is_empty() {
        return Err("unable to find email with Discord provider".to_owned());
    }
    let id = text_at(user, "id");
    let avatar = text_at(user, "avatar");
    let discriminator = text_at(user, "discriminator");
    let extension = if avatar.starts_with("a_") { "gif" } else { "png" };
    let picture = if avatar.is_empty() {
        discriminator
            .parse::<u64>()
            .map(|number| format!("https://cdn.discordapp.com/embed/avatars/{}.{extension}", number % 5))
            .unwrap_or_default()
    } else {
        format!("https://cdn.discordapp.com/avatars/{id}/{avatar}.{extension}")
    };
    let verified = flag_at(user, "verified");
    let username = text_at(user, "username");
    let mut custom = Map::new();
    custom.insert("global_name".to_owned(), json!(text_at(user, "global_name")));
    Ok(UserData {
        emails: primary(&email, verified),
        claims: Claims {
            iss: api.to_owned(),
            sub: id.clone(),
            name: format!("{username}#{discriminator}"),
            picture: picture.clone(),
            email,
            email_verified: verified,
            custom_claims: custom,
            avatar_url: picture,
            full_name: username,
            provider_id: id,
            ..Claims::default()
        },
    })
}

/// Facebook (`/me?fields=…`) : its emails are verified.
#[must_use]
pub fn of_facebook(user: &Value, profile: &str) -> UserData {
    let id = text_at(user, "id");
    let full = format!("{} {}", text_at(user, "first_name"), text_at(user, "last_name")).trim().to_owned();
    let alias = text_at(user, "name");
    let picture = text_at(user, "picture.data.url");
    UserData {
        emails: primary(&text_at(user, "email"), true),
        claims: Claims {
            iss: profile.to_owned(),
            sub: id.clone(),
            name: full.clone(),
            nickname: alias.clone(),
            picture: picture.clone(),
            slug: alias,
            avatar_url: picture,
            full_name: full,
            provider_id: id,
            ..Claims::default()
        },
    }
}

/// Spotify (`/me`) : its largest image ; its emails are not said verified.
#[must_use]
pub fn of_spotify(user: &Value, api: &str) -> UserData {
    let id = text_at(user, "id");
    let name = text_at(user, "display_name");
    let email = text_at(user, "email");
    let mut avatar = String::new();
    let mut largest = -1_i64;
    for image in user.get("images").and_then(Value::as_array).cloned().unwrap_or_default() {
        let area = image.get("height").and_then(Value::as_i64).unwrap_or(0)
            * image.get("width").and_then(Value::as_i64).unwrap_or(0);
        if area > largest {
            largest = area;
            avatar = text_at(&image, "url");
        }
    }
    UserData {
        emails: primary(&email, false),
        claims: Claims {
            iss: api.to_owned(),
            sub: id.clone(),
            name: name.clone(),
            picture: avatar.clone(),
            email,
            avatar_url: avatar,
            full_name: name,
            provider_id: id,
            ..Claims::default()
        },
    }
}

/// Twitch (`/helix/users`) : its emails are verified.
///
/// # Errors
///
/// No user in the answer.
pub fn of_twitch(users: &Value, api: &str) -> Result<UserData, String> {
    let user = users
        .get("data")
        .and_then(Value::as_array)
        .and_then(|listed| listed.first())
        .ok_or_else(|| "unable to find user with Twitch provider".to_owned())?;
    let id = text_at(user, "id");
    let login = text_at(user, "login");
    let image = text_at(user, "profile_image_url");
    let mut custom = Map::new();
    custom.insert("broadcaster_type".to_owned(), json!(text_at(user, "broadcaster_type")));
    custom.insert("description".to_owned(), json!(text_at(user, "description")));
    custom.insert("type".to_owned(), json!(text_at(user, "type")));
    custom.insert("offline_image_url".to_owned(), json!(text_at(user, "offline_image_url")));
    custom.insert("view_count".to_owned(), user.get("view_count").cloned().unwrap_or(json!(0)));
    Ok(UserData {
        emails: primary(&text_at(user, "email"), true),
        claims: Claims {
            iss: api.to_owned(),
            sub: id.clone(),
            name: login.clone(),
            picture: image.clone(),
            custom_claims: custom,
            slug: text_at(user, "display_name"),
            avatar_url: image,
            full_name: login,
            provider_id: id,
            ..Claims::default()
        },
    })
}

/// Notion (`/v1/users/me`) : the owner of the integration.
#[must_use]
pub fn of_notion(user: &Value, api: &str) -> UserData {
    let id = text_at(user, "bot.owner.user.id");
    let name = text_at(user, "bot.owner.user.name");
    let avatar = text_at(user, "bot.owner.user.avatar_url");
    UserData {
        emails: primary(&text_at(user, "bot.owner.user.person.email"), true),
        claims: Claims {
            iss: api.to_owned(),
            sub: id.clone(),
            name: name.clone(),
            picture: avatar.clone(),
            avatar_url: avatar,
            full_name: name,
            provider_id: id,
            ..Claims::default()
        },
    }
}

/// Zoom (`/users/me`) : an email is verified unless the user signed up by email and did not confirm it.
#[must_use]
pub fn of_zoom(user: &Value, api: &str) -> UserData {
    let id = text_at(user, "id");
    let full = format!("{} {}", text_at(user, "first_name"), text_at(user, "last_name")).trim().to_owned();
    let avatar = text_at(user, "pic_url");
    let verified = text_at(user, "login_type") != "100" || flag_at(user, "verified");
    UserData {
        emails: primary(&text_at(user, "email"), verified),
        claims: Claims {
            iss: api.to_owned(),
            sub: id.clone(),
            name: full.clone(),
            picture: avatar.clone(),
            avatar_url: avatar,
            full_name: full,
            provider_id: id,
            ..Claims::default()
        },
    }
}

/// Figma (`/v1/me`) : its emails are verified.
#[must_use]
pub fn of_figma(user: &Value, api: &str) -> UserData {
    let id = text_at(user, "id");
    let name = text_at(user, "handle");
    let email = text_at(user, "email");
    UserData {
        emails: primary(&email, true),
        claims: Claims {
            iss: api.to_owned(),
            sub: id.clone(),
            name: name.clone(),
            email_verified: !email.is_empty(),
            email,
            avatar_url: text_at(user, "img_url"),
            full_name: name,
            provider_id: id,
            ..Claims::default()
        },
    }
}

/// Keycloak (`/protocol/openid-connect/userinfo`).
#[must_use]
pub fn of_keycloak(user: &Value, base: &str) -> UserData {
    let id = text_at(user, "sub");
    let name = text_at(user, "name");
    let email = text_at(user, "email");
    let verified = flag_at(user, "email_verified");
    UserData {
        emails: primary(&email, verified),
        claims: Claims {
            iss: base.to_owned(),
            sub: id.clone(),
            name: name.clone(),
            email,
            email_verified: verified,
            full_name: name,
            provider_id: id,
            ..Claims::default()
        },
    }
}

/// LinkedIn with OpenID Connect (`/v2/userinfo`).
#[must_use]
pub fn of_linkedin(user: &Value) -> UserData {
    let id = text_at(user, "sub");
    let full = format!("{} {}", text_at(user, "given_name"), text_at(user, "family_name")).trim().to_owned();
    let picture = text_at(user, "picture");
    let email = text_at(user, "email");
    let verified = flag_at(user, "email_verified");
    UserData {
        emails: primary(&email, verified),
        claims: Claims {
            iss: "https://www.linkedin.com/oauth".to_owned(),
            sub: id.clone(),
            name: full.clone(),
            picture: picture.clone(),
            email,
            email_verified: verified,
            avatar_url: picture,
            full_name: full,
            provider_id: id,
            ..Claims::default()
        },
    }
}

/// Slack with OpenID Connect (`/openid.connect.userInfo`) : its emails are verified.
#[must_use]
pub fn of_slack(user: &Value, api: &str) -> UserData {
    let id = user.get("https://slack.com/user_id").and_then(Value::as_str).unwrap_or_default().to_owned();
    let name = text_at(user, "name");
    let picture = text_at(user, "picture");
    let mut custom = Map::new();
    custom.insert(
        "https://slack.com/team_id".to_owned(),
        json!(user.get("https://slack.com/team_id").and_then(Value::as_str).unwrap_or_default()),
    );
    UserData {
        emails: primary(&text_at(user, "email"), true),
        claims: Claims {
            iss: api.to_owned(),
            sub: id.clone(),
            name: name.clone(),
            picture: picture.clone(),
            custom_claims: custom,
            avatar_url: picture,
            full_name: name,
            provider_id: id,
            ..Claims::default()
        },
    }
}

/// Kakao (`/v2/user/me`) : an email is verified when it is valid and verified.
#[must_use]
pub fn of_kakao(user: &Value, api: &str) -> UserData {
    let id = text_at(user, "id");
    let name = text_at(user, "kakao_account.profile.nickname");
    let verified = flag_at(user, "kakao_account.is_email_verified") && flag_at(user, "kakao_account.is_email_valid");
    UserData {
        emails: primary(&text_at(user, "kakao_account.email"), verified),
        claims: Claims {
            iss: api.to_owned(),
            sub: id.clone(),
            name: name.clone(),
            preferred_username: name.clone(),
            avatar_url: text_at(user, "kakao_account.profile.profile_image_url"),
            full_name: name.clone(),
            provider_id: id,
            user_name: name,
            ..Claims::default()
        },
    }
}

/// WorkOS : the profile its token endpoint gives ; its emails are verified.
#[must_use]
pub fn of_workos(profile: &Value, api: &str) -> UserData {
    let id = text_at(profile, "id");
    let full = format!("{} {}", text_at(profile, "first_name"), text_at(profile, "last_name")).trim().to_owned();
    let mut custom = Map::new();
    custom.insert("connection_id".to_owned(), json!(text_at(profile, "connection_id")));
    custom.insert("organization_id".to_owned(), json!(text_at(profile, "organization_id")));
    UserData {
        emails: primary(&text_at(profile, "email"), true),
        claims: Claims {
            iss: api.to_owned(),
            sub: id.clone(),
            name: full.clone(),
            custom_claims: custom,
            full_name: full,
            provider_id: id,
            ..Claims::default()
        },
    }
}

/// The user of an ID token, as GoTrue reads the tokens of each provider (`ParseIDToken`).
///
/// # Errors
///
/// A token of an issuer read the generic way, without an email.
pub fn of_id_token(provider: &str, claims: &Map<String, Value>) -> Result<UserData, String> {
    let text = |name: &str| match claims.get(name) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    };
    let issuer = text("iss");
    let subject = text("sub");
    match provider {
        "google" => {
            let email = text("email");
            let verified = claims
                .get("email_verified")
                .is_some_and(|value| value.as_bool().unwrap_or(false) || value.as_str() == Some("true"))
                || claims.get("verified_email").and_then(Value::as_bool).unwrap_or(false);
            let name = text("name");
            let picture = text("picture");
            let mut custom = Map::new();
            if !text("hd").is_empty() {
                custom.insert("hd".to_owned(), json!(text("hd")));
            }
            Ok(UserData {
                emails: primary(&email, verified),
                claims: Claims {
                    iss: issuer,
                    sub: subject.clone(),
                    name: name.clone(),
                    picture: picture.clone(),
                    custom_claims: custom,
                    avatar_url: picture,
                    full_name: name,
                    provider_id: subject,
                    ..Claims::default()
                },
            })
        }
        "apple" => {
            let mut custom = Map::new();
            if let Some(private) = claims.get("is_private_email") {
                let private = private.as_bool().unwrap_or_else(|| private.as_str() == Some("true"));
                custom.insert("is_private_email".to_owned(), json!(private));
            }
            if let Some(auth_time) = claims.get("auth_time") {
                custom.insert("auth_time".to_owned(), auth_time.clone());
            }
            Ok(UserData {
                emails: vec![Email { email: text("email"), verified: true, primary: true }],
                claims: Claims {
                    iss: issuer,
                    sub: subject.clone(),
                    custom_claims: custom,
                    provider_id: subject,
                    ..Claims::default()
                },
            })
        }
        "azure" => {
            let email = text("email");
            // `xms_edov` : whether the domain of the email is verified by its owner ; without it, an email is.
            let verified = match claims.get("xms_edov") {
                None | Some(Value::Null) => !email.is_empty(),
                Some(Value::Bool(flag)) => *flag && !email.is_empty(),
                Some(Value::String(text)) => (text == "1" || text == "true") && !email.is_empty(),
                Some(_) => false,
            };
            let mut custom = Map::new();
            if let Some(tenant) = claims.get("tid") {
                custom.insert("tid".to_owned(), tenant.clone());
            }
            Ok(UserData {
                emails: primary(&email, verified),
                claims: Claims {
                    iss: issuer,
                    sub: subject.clone(),
                    name: text("name"),
                    preferred_username: text("preferred_username"),
                    custom_claims: custom,
                    provider_id: subject,
                    ..Claims::default()
                },
            })
        }
        _ => {
            let read = Claims::of_token(claims);
            if read.email.is_empty() {
                return Err(format!(
                    "provider: Generic OIDC ID token from issuer \"{issuer}\" must contain an email address"
                ));
            }
            Ok(UserData { emails: primary(&read.email, read.email_verified), claims: read })
        }
    }
}

/// Apple says the name of a user once, on its first sign-in, in the form of its callback (`user`).
pub fn apple_user_named(user: &str, data: &mut UserData) {
    let Ok(said) = serde_json::from_str::<Value>(user) else { return };
    let full = format!("{} {}", text_at(&said, "name.firstName"), text_at(&said, "name.lastName")).trim().to_owned();
    if !full.is_empty() {
        data.claims.name.clone_from(&full);
        data.claims.full_name = full;
    }
    let email = text_at(&said, "email");
    if !email.is_empty() && data.emails.iter().all(|known| known.email != email) {
        data.emails.push(Email { email, verified: true, primary: data.emails.is_empty() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider(url: Option<&str>) -> Provider {
        Provider {
            client_id: "id".to_owned(),
            secret: "secret".to_owned(),
            redirect_uri: None,
            url: url.map(str::to_owned),
            skip_nonce_check: false,
            email_optional: false,
        }
    }

    #[test]
    fn a_provider_which_is_off_is_told_from_one_there_is_not() {
        assert_eq!(missing("google").message, "Unsupported provider: provider is not enabled");
        assert_eq!(missing("x").message, "Unsupported provider: provider is not enabled");
        assert_eq!(missing("nobody").message, "Unsupported provider: Provider nobody could not be found");
    }

    #[test]
    fn providers_are_asked_where_gotrue_asks_them() {
        let github = endpoints("github", &provider(None)).unwrap();
        assert_eq!(github.authorize, "https://github.com/login/oauth/authorize");
        assert_eq!(github.token, "https://github.com/login/oauth/access_token");
        assert_eq!(github.api, "https://api.github.com");
        let enterprise = endpoints("github", &provider(Some("https://git.corp.test/"))).unwrap();
        assert_eq!(enterprise.authorize, "https://git.corp.test/login/oauth/authorize");
        assert_eq!(enterprise.api, "https://git.corp.test/api/v3");
        let keycloak = endpoints("keycloak", &provider(Some("https://id.test/realms/r"))).unwrap();
        assert_eq!(keycloak.token, "https://id.test/realms/r/protocol/openid-connect/token");
        assert!(endpoints("notion", &provider(None)).unwrap().basic);
        assert!(endpoints("twitter", &provider(None)).is_none());
        assert_eq!(scopes(&["user:email"], Some("repo,gist")), "user:email repo gist");
        assert_eq!(scopes(&[], None), "");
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
        assert!(of_discord(&json!({ "id": "1" }), "x").is_err(), "an email is needed");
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
        );
        assert_eq!(slack.claims.custom_claims.get("https://slack.com/team_id"), Some(&json!("T1")));
        let twitch =
            of_twitch(&json!({ "data": [{ "id": "t", "login": "tw", "email": "t@t.test", "view_count": 3 }] }), "x")
                .unwrap();
        assert_eq!(twitch.claims.custom_claims.get("view_count"), Some(&json!(3)));
        assert!(of_bitbucket(&json!({ "uuid": "{b}" }), &json!({ "values": [] }), "x").is_err());
    }

    #[test]
    fn id_tokens_are_read_as_their_provider_writes_them() {
        let claims = |value: Value| value.as_object().cloned().unwrap();
        let apple = of_id_token(
            "apple",
            &claims(json!({ "iss": "https://appleid.apple.com", "sub": "001.a", "email": "x@privaterelay.appleid.com", "email_verified": "true", "is_private_email": "true", "auth_time": 1 })),
        )
        .unwrap();
        assert!(apple.emails[0].verified);
        assert_eq!(apple.claims.custom_claims.get("is_private_email"), Some(&json!(true)));
        let azure = of_id_token(
            "azure",
            &claims(json!({ "iss": "https://login.microsoftonline.com/t/v2.0", "sub": "az", "email": "a@corp.test", "xms_edov": "0", "tid": "t" })),
        )
        .unwrap();
        assert!(!azure.emails[0].verified, "the domain of the email is not verified");
        let google = of_id_token(
            "google",
            &claims(json!({ "iss": "https://accounts.google.com", "sub": "g", "email": "g@gmail.test", "email_verified": true, "name": "G", "picture": "p", "hd": "corp.test" })),
        )
        .unwrap();
        let map = google.claims.to_map();
        assert_eq!(map.get("custom_claims"), Some(&json!({ "hd": "corp.test" })));
        assert_eq!(map.get("provider_id"), Some(&json!("g")));
        let generic = of_id_token("keycloak", &claims(json!({ "iss": "https://id.test", "sub": "k", "aud": "c", "exp": 5, "email": "k@id.test", "email_verified": true }))).unwrap();
        assert_eq!(generic.claims.to_map().get("aud"), Some(&json!(["c"])));
        assert!(of_id_token("keycloak", &claims(json!({ "iss": "https://id.test", "sub": "k" }))).is_err());
        let mut named = apple;
        apple_user_named(r#"{"name":{"firstName":"Ann","lastName":"Apple"}}"#, &mut named);
        assert_eq!(named.claims.full_name, "Ann Apple");
    }
}
