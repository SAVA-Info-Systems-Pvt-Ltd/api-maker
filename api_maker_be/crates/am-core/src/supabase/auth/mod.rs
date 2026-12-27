//! `/auth/v1` : Supabase Auth (GoTrue), on GoTrue's own tables of the project's database (`auth.users`,
//! `auth.identities`, `auth.sessions`, `auth.refresh_tokens`, `auth.mfa_*`, `auth.one_time_tokens`, `auth.flow_state`).
//! An existing Supabase database signs its users in at once : passwords are the bcrypt hashes GoTrue wrote.
//!
//! The answers are GoTrue's (2.200) : the same keys in the same cases (a user just made has no `confirmed_at`, that
//! column is made by the database), the same errors with their codes (`x-sb-error-code`, API version `2024-01-01`),
//! the same claims in the access tokens, signed with the project's key of P-256. The hooks of the settings are called at
//! the steps they name ([`hooks`]) : the project's own mail and SMS providers are two of them.

pub mod admin;
pub mod external;
pub mod hooks;
pub mod mail;
pub mod mfa;
pub mod oauth_server;
pub mod own_providers;
pub mod passkeys;
pub mod providers;
pub mod redirects;
pub mod sessions;
pub mod sms;
pub mod sso;
pub mod users;

use std::collections::BTreeMap;

use bytes::Bytes;
use serde_json::{Map, Value, json};

use super::keys::{Caller, KeyKind};
use super::{Asked, Context, Reply};

/// The version of the API whose errors are `{ code, message }`.
pub const API_VERSION: &str = "2024-01-01";

/// An error of `/auth/v1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthError {
    /// The status.
    pub status: u16,
    /// `invalid_credentials`, `user_not_found`…
    pub code: String,
    /// What went wrong, in GoTrue's words.
    pub message: String,
    /// An error of OAuth (`OAuthError`) : answered `{ error, error_description }`, whatever the version.
    pub oauth: bool,
    /// An error of a hook of the project : answered without the header which names the errors of Auth.
    pub unnamed: bool,
}

impl AuthError {
    /// An error.
    #[must_use]
    pub fn new(status: u16, code: &str, message: impl Into<String>) -> Self {
        Self { status, code: code.to_owned(), message: message.into(), oauth: false, unnamed: false }
    }

    /// An error of OAuth : `400 { error, error_description }` (`invalid request`, `invalid nonce`…).
    #[must_use]
    pub fn oauth(error: &str, description: impl Into<String>) -> Self {
        Self { status: 400, code: error.to_owned(), message: description.into(), oauth: true, unnamed: false }
    }

    /// `400 validation_failed`.
    #[must_use]
    pub fn validation(message: impl Into<String>) -> Self {
        Self::new(400, "validation_failed", message)
    }

    /// `500 unexpected_failure` : the database did not answer as it should.
    #[must_use]
    pub fn unexpected(message: impl Into<String>) -> Self {
        Self::new(500, "unexpected_failure", message)
    }

    /// `500 unexpected_failure` for something the database refused : the caller is told `what`, as GoTrue tells it, and
    /// the log says why (what a trigger raised, a constraint and its values are the project's own).
    #[must_use]
    pub fn database(what: &str, why: &dyn std::fmt::Display) -> Self {
        tracing::error!(%why, "{what}");
        Self::unexpected(what)
    }

    /// The answer : `{ code, message }` with the API version, or the older `{ code, error_code, msg }` for a client
    /// which does not say the version.
    #[must_use]
    pub fn reply(&self, versioned: bool) -> Reply {
        if self.oauth {
            let mut reply = Reply::json(self.status, &json!({ "error": self.code, "error_description": self.message }));
            reply.headers = vec![("content-type".to_owned(), "application/json".to_owned())];
            return reply;
        }
        let body = if versioned {
            json!({ "code": self.code, "message": self.message })
        } else {
            json!({ "code": self.status, "error_code": self.code, "msg": self.message })
        };
        let mut reply = Reply::json(self.status, &body);
        reply.headers = vec![("content-type".to_owned(), "application/json".to_owned())];
        if !self.unnamed {
            reply.headers.push(("x-sb-error-code".to_owned(), self.code.clone()));
        }
        if versioned {
            reply.headers.push(("x-supabase-api-version".to_owned(), API_VERSION.to_owned()));
        }
        reply
    }
}

/// What a step of `/auth/v1` gives.
pub type Result<T> = std::result::Result<T, AuthError>;

/// What a project says of Auth : `[auth]` of its settings, with GoTrue's defaults. Read once ([`Settings::of`]).
#[derive(Debug)]
pub struct OfProject {
    /// `site_url`.
    pub site_url: String,
    /// `additional_redirect_urls`.
    pub redirect_urls: Vec<String>,
    /// `jwt_expiry`, in seconds.
    pub jwt_expiry: i64,
    /// `enable_signup`.
    pub signup: bool,
    /// `enable_anonymous_sign_ins`.
    pub anonymous: bool,
    /// `[auth.email] enabled`.
    pub email: bool,
    /// `[auth.email] enable_confirmations` : off is GoTrue's `mailer_autoconfirm`.
    pub email_confirmations: bool,
    /// `[auth.email] otp_length`.
    pub otp_length: usize,
    /// `[auth.email] otp_expiry`, in seconds.
    pub otp_expiry: i64,
    /// `[auth.email] max_frequency`, in seconds.
    pub email_frequency: i64,
    /// `[auth.email] double_confirm_changes` : a change of email is confirmed on the old address and on the new one.
    pub double_confirm: bool,
    /// `minimum_password_length`.
    pub password_length: usize,
    /// `enable_refresh_token_rotation`.
    pub rotation: bool,
    /// `refresh_token_reuse_interval`, in seconds.
    pub reuse_interval: i64,
    /// `[auth.sms] enabled` (`enable_signup` before the CLI 3).
    pub sms: bool,
    /// `[auth.sms] enable_confirmations` off : phone numbers are confirmed by their code alone.
    pub sms_autoconfirm: bool,
    /// The SMS provider which is on (`twilio`…), when one is.
    pub sms_provider: Option<String>,
    /// `[auth.sms.test_otp]` : numbers and their fixed codes.
    pub test_otp: BTreeMap<String, String>,
    /// `GOTRUE_SMS_OTP_EXP`.
    pub sms_otp_expiry: i64,
    /// `[auth.sms] template` : the text of an SMS.
    pub sms_template: String,
    /// `[auth.sms] max_frequency`, in seconds.
    pub sms_frequency: i64,
    /// `[auth.mfa.totp] enroll_enabled`.
    pub totp_enroll: bool,
    /// `[auth.mfa.totp] verify_enabled`.
    pub totp_verify: bool,
    /// `[auth.mfa] max_enrolled_factors`.
    pub max_factors: i64,
    /// The hooks (`[auth.hook.<name>]`).
    pub hooks: hooks::Hooks,
    /// The project runs on a developer's machine ([`am_supabase::config::Project::is_local`]).
    pub local: bool,
    /// The OAuth providers which are on, by name : (client id, secret, redirect URI, scopes).
    pub providers: BTreeMap<String, Provider>,
    /// The address of `/auth/v1` from outside : the issuer of the tokens.
    pub issuer: String,
    /// Who mails come from.
    pub mail_from: (String, String),
    /// `enable_manual_linking` : users link and unlink their identities themselves.
    pub manual_linking: bool,
    /// `[auth.passkey] enabled` : passkeys sign users in.
    pub passkeys: bool,
    /// `[auth.webauthn]` : who passkeys and WebAuthn factors are made for.
    pub webauthn: WebAuthn,
    /// `[auth.mfa.web_authn] enroll_enabled`.
    pub webauthn_enroll: bool,
    /// `[auth.mfa.web_authn] verify_enabled`.
    pub webauthn_verify: bool,
    /// `[auth.saml] enabled` : sign-in with SAML identity providers (`/sso`). A setting of API Maker
    /// (`api_maker/config.toml`) : Supabase's CLI runs no SAML.
    pub saml: bool,
    /// `[auth.oauth_server]` : other programs sign the project's users in.
    pub oauth_server: oauth_server::OAuthServer,
}

/// The relying party of passkeys and WebAuthn factors (`[auth.webauthn]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebAuthn {
    /// `rp_id` : the domain passkeys are bound to.
    pub rp_id: String,
    /// `rp_display_name`.
    pub rp_display_name: String,
    /// `rp_origins` : the pages which may use them.
    pub rp_origins: Vec<String>,
}

/// An OAuth provider which is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provider {
    /// `client_id`.
    pub client_id: String,
    /// `secret`.
    pub secret: String,
    /// `redirect_uri`, when it is not the project's `/auth/v1/callback`.
    pub redirect_uri: Option<String>,
    /// `url` of a self-hosted provider (GitLab, Keycloak, WorkOS).
    pub url: Option<String>,
    /// `skip_nonce_check` : an ID token may come without the nonce of its request (iOS).
    pub skip_nonce_check: bool,
    /// `email_optional` : the provider may not say an email.
    pub email_optional: bool,
}

/// The providers GoTrue lists in `/settings`, in its order.
const PROVIDERS: [&str; 23] = [
    "apple",
    "azure",
    "bitbucket",
    "discord",
    "facebook",
    "snapchat",
    "figma",
    "fly",
    "github",
    "gitlab",
    "google",
    "keycloak",
    "kakao",
    "linkedin",
    "linkedin_oidc",
    "notion",
    "spotify",
    "slack",
    "slack_oidc",
    "workos",
    "twitch",
    "twitter",
    "zoom",
];

/// Seconds of a duration as Supabase's settings write it : `1s`, `60s`, `5m`, `1h`, or a number.
pub(crate) fn seconds_of(text: Option<&str>, default: i64) -> i64 {
    let Some(text) = text.map(str::trim).filter(|text| !text.is_empty()) else { return default };
    let (number, unit) = text.split_at(text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len()));
    let Ok(number) = number.parse::<i64>() else { return default };
    match unit {
        "" | "s" => number,
        "m" => number * 60,
        "h" => number * 3600,
        "ms" => number / 1000,
        _ => default,
    }
}

/// The settings of Auth for one request.
#[derive(Debug, Clone)]
pub struct Settings {
    of_project: std::sync::Arc<OfProject>,
    /// Who the request comes from, for the hooks.
    pub asked_from: String,
}

impl Settings {
    /// The settings of a project.
    #[must_use]
    pub fn of(context: &Context) -> Self {
        let read = || std::sync::Arc::new(OfProject::read(context));
        Self { of_project: std::sync::Arc::clone(context.auth.get_or_init(read)), asked_from: String::new() }
    }

    /// The flow a request asked for : PKCE when it gives a code challenge.
    #[must_use]
    pub fn pkce(challenge: Option<&String>) -> bool {
        challenge.is_some_and(|challenge| !challenge.is_empty())
    }
}

impl std::ops::Deref for Settings {
    type Target = OfProject;

    fn deref(&self) -> &OfProject {
        &self.of_project
    }
}

impl OfProject {
    /// What the files of a project say of Auth.
    fn read(context: &Context) -> Self {
        let project = &context.project;
        let flag = |path: &str, default: bool| project.flag(path).unwrap_or(default);
        let number = |path: &str, default: i64| project.number(path).unwrap_or(default);
        let mut test_otp = BTreeMap::new();
        if let Some(table) = project.table("auth.sms.test_otp") {
            for (number, code) in table {
                if let Some(code) = code.as_str() {
                    test_otp.insert(number.trim_start_matches('+').to_owned(), code.to_owned());
                }
            }
        }
        let sms_provider = ["twilio", "twilio_verify", "messagebird", "textlocal", "vonage"]
            .into_iter()
            .find(|name| project.flag(&format!("auth.sms.{name}.enabled")).unwrap_or(false))
            .map(str::to_owned);
        let mut providers = BTreeMap::new();
        if let Some(table) = project.table("auth.external") {
            for (name, settings) in table {
                let Some(settings) = settings.as_table() else { continue };
                let flag = |key: &str| settings.get(key).and_then(am_supabase::config::yes_or_no).unwrap_or(false);
                if !flag("enabled") {
                    continue;
                }
                let text = |key: &str| {
                    settings
                        .get(key)
                        .and_then(am_supabase::toml::Value::as_str)
                        .map(str::to_owned)
                        .filter(|value| !value.is_empty())
                };
                providers.insert(
                    name.clone(),
                    Provider {
                        client_id: text("client_id").unwrap_or_default(),
                        secret: text("secret").unwrap_or_default(),
                        redirect_uri: text("redirect_uri"),
                        url: text("url"),
                        skip_nonce_check: flag("skip_nonce_check"),
                        email_optional: flag("email_optional"),
                    },
                );
            }
        }
        let site_url =
            project.text("auth.site_url").unwrap_or("http://localhost:3000").trim_end_matches('/').to_owned();
        let webauthn = WebAuthn::of(project, &site_url);
        Self {
            site_url,
            redirect_urls: project.texts("auth.additional_redirect_urls"),
            jwt_expiry: number("auth.jwt_expiry", 3600),
            signup: flag("auth.enable_signup", true) && flag("auth.email.enable_signup", true),
            anonymous: flag("auth.enable_anonymous_sign_ins", false),
            email: flag("auth.email.enabled", true),
            email_confirmations: flag("auth.email.enable_confirmations", false),
            otp_length: usize::try_from(number("auth.email.otp_length", 6)).unwrap_or(6).clamp(6, 10),
            otp_expiry: number("auth.email.otp_expiry", 3600),
            email_frequency: seconds_of(project.text("auth.email.max_frequency"), 1),
            double_confirm: flag("auth.email.double_confirm_changes", true),
            password_length: usize::try_from(number("auth.minimum_password_length", 6)).unwrap_or(6),
            rotation: flag("auth.enable_refresh_token_rotation", true),
            reuse_interval: number("auth.refresh_token_reuse_interval", 10),
            sms: project.flag("auth.sms.enabled").unwrap_or_else(|| flag("auth.sms.enable_signup", false)),
            sms_autoconfirm: !flag("auth.sms.enable_confirmations", false),
            sms_provider,
            test_otp,
            sms_otp_expiry: 6000,
            sms_template: project.text("auth.sms.template").unwrap_or("Your code is {{ .Code }}").to_owned(),
            sms_frequency: seconds_of(project.text("auth.sms.max_frequency"), 5),
            totp_enroll: flag("auth.mfa.totp.enroll_enabled", true),
            totp_verify: flag("auth.mfa.totp.verify_enabled", true),
            max_factors: number("auth.mfa.max_enrolled_factors", 10),
            hooks: hooks::Hooks::of(project),
            local: project.is_local(),
            providers,
            issuer: format!("{}/auth/v1", context.project.external_url),
            mail_from: (
                project.text("auth.email.smtp.sender_name").unwrap_or("Admin").to_owned(),
                project.text("auth.email.smtp.admin_email").unwrap_or("admin@email.com").to_owned(),
            ),
            manual_linking: flag("auth.enable_manual_linking", false),
            passkeys: flag("auth.passkey.enabled", false),
            webauthn,
            webauthn_enroll: flag("auth.mfa.web_authn.enroll_enabled", false),
            webauthn_verify: flag("auth.mfa.web_authn.verify_enabled", false),
            saml: flag("auth.saml.enabled", false),
            oauth_server: oauth_server::OAuthServer::of(project),
        }
    }

    /// Whether phone sign-in is on : SMS on, and something to send them with. On a developer's machine the catcher is
    /// enough ; a provider of Supabase's settings (`[auth.sms.twilio]`) says the project signs people in by phone, the
    /// `send_sms` hook sends their codes.
    #[must_use]
    pub fn phone(&self) -> bool {
        self.sms
            && (self.local || self.sms_provider.is_some() || !matches!(self.hooks.get(hooks::Name::SendSms), Ok(None)))
    }

    /// A redirect a caller asked for, when it is allowed ([`redirects::allowed`]), else the site.
    #[must_use]
    pub fn redirect(&self, asked: Option<&str>) -> String {
        let Some(asked) = asked.map(str::trim).filter(|asked| !asked.is_empty()) else { return self.site_url.clone() };
        if redirects::allowed(&self.site_url, &self.redirect_urls, asked) {
            asked.to_owned()
        } else {
            self.site_url.clone()
        }
    }
}

impl WebAuthn {
    /// `[auth.webauthn]`, else the host of the site and the site itself.
    fn of(project: &am_supabase::config::Project, site_url: &str) -> Self {
        let host = url::Url::parse(site_url)
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned))
            .unwrap_or_else(|| "localhost".to_owned());
        let origins = match project.table("auth.webauthn").and_then(|table| table.get("rp_origins")) {
            Some(am_supabase::toml::Value::Array(listed)) => {
                listed.iter().filter_map(am_supabase::toml::Value::as_str).map(str::to_owned).collect()
            }
            Some(am_supabase::toml::Value::String(text)) => {
                text.split(',').map(str::trim).filter(|origin| !origin.is_empty()).map(str::to_owned).collect()
            }
            _ => Vec::new(),
        };
        Self {
            rp_id: project.text("auth.webauthn.rp_id").map_or(host, str::to_owned),
            rp_display_name: project.text("auth.webauthn.rp_display_name").unwrap_or("Supabase").to_owned(),
            rp_origins: if origins.is_empty() { vec![site_url.to_owned()] } else { origins },
        }
    }
}

/// A body of a request, as a JSON object (an empty one for no body).
fn body_of(asked: &Asked) -> Result<Map<String, Value>> {
    if asked.body.iter().all(u8::is_ascii_whitespace) {
        return Ok(Map::new());
    }
    match serde_json::from_slice::<Value>(&asked.body) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(AuthError::new(400, "bad_json", "Could not parse request body as JSON: the body is no object")),
        Err(error) => Err(AuthError::new(400, "bad_json", format!("Could not parse request body as JSON: {error}"))),
    }
}

/// A text field of a body.
fn text<'a>(body: &'a Map<String, Value>, name: &str) -> Option<&'a str> {
    body.get(name).and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty())
}

/// The parameters of the query string, decoded.
fn query_of(asked: &Asked) -> BTreeMap<String, String> {
    am_supabase::rest::parse::pairs(&asked.query).into_iter().collect()
}

/// Where the link of a mail goes back to, when the settings allow it : supabase-js says it in the URL of the request
/// (`redirectTo`, `emailRedirectTo`), a server may in the body.
fn redirect_of(settings: &Settings, query: &BTreeMap<String, String>, body: &Map<String, Value>) -> String {
    settings.redirect(query.get("redirect_to").map(String::as_str).or_else(|| text(body, "redirect_to")))
}

/// A JSON answer of GoTrue (`application/json`, no charset).
fn ok(body: &Value) -> Reply {
    let mut reply = Reply::json(200, body);
    reply.headers = vec![("content-type".to_owned(), "application/json".to_owned())];
    reply
}

/// The address a request comes from : the first one of `x-forwarded-for` behind a proxy.
fn address_of(asked: &Asked) -> String {
    asked
        .header("x-forwarded-for")
        .and_then(|listed| listed.split(',').next())
        .map(str::trim)
        .filter(|address| !address.is_empty())
        .map_or_else(|| asked.remote.to_string(), str::to_owned)
}

/// The caller of a request : its key, and its user token when it carries one.
fn caller_of(context: &Context, asked: &Asked, now: i64) -> Result<Caller> {
    context.keys.caller_own(asked.header("apikey"), asked.header("authorization"), now).map_err(|error| {
        if error.code.is_empty() {
            AuthError::new(401, "no_api_key", error.message)
        } else {
            AuthError::new(
                403,
                "bad_jwt",
                format!("invalid JWT: unable to parse or verify signature, {}", error.message),
            )
        }
    })
}

/// The caller must be the service role (a secret key, or a JWT of role `service_role`).
fn admin_only(caller: &Caller) -> Result<()> {
    if oauth_server::is_of_a_program(caller) {
        return Err(oauth_server::not_for_programs());
    }
    if caller.role == "service_role" || (caller.key == KeyKind::Secret && caller.user_token.is_none()) {
        Ok(())
    } else {
        Err(AuthError::new(403, "not_admin", "User not allowed"))
    }
}

/// Answers a request of `/auth/v1`.
pub async fn handle(context: &Context, asked: &Asked, now: i64) -> Reply {
    let versioned = asked.header("x-supabase-api-version").is_some_and(|version| version >= API_VERSION);
    match route(context, asked, now).await {
        Ok(reply) => reply,
        Err(error) => error.reply(versioned),
    }
}

#[am_boxed::boxed]
async fn route(context: &Context, asked: &Asked, now: i64) -> Result<Reply> {
    let path = asked.path.strip_prefix("/auth/v1").unwrap_or(&asked.path).trim_end_matches('/');
    let settings = Settings { asked_from: address_of(asked), ..Settings::of(context) };
    let method = asked.method.as_str();
    // What needs no key at all : the health, the settings, the keys, the links of the mails.
    match (method, path) {
        ("GET", "/health") => {
            return Ok(ok(
                &json!({ "version": "v2.200.0", "name": "GoTrue", "description": "GoTrue is a user registration and authentication API" }),
            ));
        }
        ("GET", "/settings") => return Ok(ok(&settings_of(&settings))),
        ("GET", "/.well-known/jwks.json") => {
            let mut reply = ok(&context.keys.jwks());
            reply.headers.push(("cache-control".to_owned(), "public, max-age=600".to_owned()));
            return Ok(reply);
        }
        ("GET", "/authorize") => return external::authorize(context, &settings, asked, None, now).await,
        ("GET", "/verify") => return sessions::verify_link(context, &settings, asked, now).await,
        // Where the providers send the browser back : no key comes with it.
        ("GET" | "POST", "/callback") => return external::callback(context, &settings, asked, now).await,
        ("GET", "/sso/saml/metadata") => return sso::metadata(context, &settings, asked).await,
        ("POST", "/sso/saml/acs") => return sso::acs(context, &settings, asked, now).await,
        ("GET", "/.well-known/openid-configuration" | oauth_server::OPENID_AT_THE_ROOT) => {
            return oauth_server::metadata(&settings, false);
        }
        ("GET", "/.well-known/oauth-authorization-server" | oauth_server::OAUTH_AT_THE_ROOT) => {
            return oauth_server::metadata(&settings, true);
        }
        _ => {}
    }
    // The programs which sign users in have no key of the project.
    if let Some(rest) = path.strip_prefix("/oauth/") {
        return oauth_server::route(context, &settings, asked, rest, now).await;
    }
    let caller = caller_of(context, asked, now)?;
    if path == "/user/oauth/grants" && matches!(method, "GET" | "DELETE") {
        return oauth_server::grants(context, &settings, asked, &caller).await;
    }
    if let Some(rest) = path.strip_prefix("/admin/oauth/") {
        admin_only(&caller)?;
        return oauth_server::admin(context, &settings, asked, rest).await;
    }
    let body = if matches!(method, "POST" | "PUT" | "PATCH" | "DELETE") { body_of(asked)? } else { Map::new() };
    let query = query_of(asked);
    match (method, path) {
        ("POST", "/signup") => users::signup(context, &settings, asked, &body, &query, now).await,
        ("POST", "/token") if query.get("grant_type").map(String::as_str) == Some("id_token") => {
            external::id_token(context, &settings, asked, &caller, &body, now).await
        }
        ("POST", "/token") => sessions::token(context, &settings, asked, &body, &query, now).await,
        ("GET", "/user/identities/authorize") => {
            external::link_authorize(context, &settings, asked, &caller, now).await
        }
        ("POST", "/sso") => sso::start(context, &settings, &body, now).await,
        ("POST", "/logout") => sessions::logout(context, &caller, &query).await,
        ("GET", "/user") => users::get_user(context, &caller).await,
        ("PUT", "/user") => users::update_user(context, &settings, &caller, &body, &query, now).await,
        ("GET", "/reauthenticate") => users::reauthenticate(context, &settings, &caller, now).await,
        ("POST", "/otp") => users::otp(context, &settings, &body, &query, now).await,
        ("POST", "/verify") => sessions::verify(context, &settings, asked, &body, now).await,
        ("POST", "/resend") => users::resend(context, &settings, &body, &query, now).await,
        ("POST", "/recover") => users::recover(context, &settings, &body, &query, now).await,
        ("POST", "/factors") => mfa::enroll(context, &settings, &caller, &body).await,
        ("POST", "/invite") => {
            admin_only(&caller)?;
            admin::invite(context, &settings, &body, &query, now).await
        }
        _ => {
            if let Some(rest) = path.strip_prefix("/factors/") {
                return mfa::route(context, &settings, asked, &caller, rest, &body, now).await;
            }
            if let Some(identity) = path.strip_prefix("/user/identities/")
                && method == "DELETE"
            {
                return external::unlink(context, &settings, &caller, identity).await;
            }
            if path == "/passkeys" || path.starts_with("/passkeys/") {
                return passkeys::route(context, &settings, asked, &caller, path, &body, now).await;
            }
            if let Some(rest) = path.strip_prefix("/admin") {
                admin_only(&caller)?;
                if rest == "/sso/providers" || rest.starts_with("/sso/providers/") {
                    return sso::admin(context, &settings, method, rest, &body).await;
                }
                if let Some(user_passkeys) = passkeys::admin_path(rest) {
                    return passkeys::admin(context, method, user_passkeys).await;
                }
                return admin::route(context, &settings, method, rest, &body, &query).await;
            }
            Err(AuthError::new(404, "not_found", "Not Found"))
        }
    }
}

/// `GET /settings`.
fn settings_of(settings: &Settings) -> Value {
    let mut external = Map::new();
    external.insert("anonymous_users".to_owned(), Value::Bool(settings.anonymous));
    for name in PROVIDERS {
        external.insert(name.to_owned(), Value::Bool(settings.providers.contains_key(name)));
        if name == "twitter" {
            external.insert("email".to_owned(), Value::Bool(settings.email));
            external.insert("phone".to_owned(), Value::Bool(settings.phone()));
        }
    }
    json!({
        "external": external,
        "disable_signup": !settings.signup,
        "mailer_autoconfirm": !settings.email_confirmations,
        "phone_autoconfirm": settings.sms_autoconfirm,
        "sms_provider": settings.sms_provider.clone().unwrap_or_default(),
        "saml_enabled": settings.saml,
        "saml_private_key_next_configured": true,
        "passkeys_enabled": settings.passkeys,
    })
}

/// An answer with headers.
fn with_headers(mut reply: Reply, headers: &[(&str, String)]) -> Reply {
    for (name, value) in headers {
        reply.headers.push(((*name).to_owned(), value.clone()));
    }
    reply
}

/// The answer of a redirect.
fn redirect(location: &str) -> Reply {
    let escaped = location.replace('&', "&amp;");
    Reply {
        status: 302,
        headers: vec![
            ("content-type".to_owned(), "text/html; charset=utf-8".to_owned()),
            ("location".to_owned(), location.to_owned()),
        ],
        body: Bytes::from(format!("<a href=\"{escaped}\">Found</a>.\n\n")),
    }
}

#[cfg(test)]
mod flows_tests;
#[cfg(test)]
mod older_tests;
#[cfg(test)]
mod own_providers_tests;
#[cfg(test)]
mod program_sessions_tests;
#[cfg(test)]
mod sending_tests;
#[cfg(test)]
mod signed_in_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_are_read_as_supabase_writes_them() {
        assert_eq!(seconds_of(Some("1s"), 60), 1);
        assert_eq!(seconds_of(Some("5m"), 60), 300);
        assert_eq!(seconds_of(Some("2h"), 60), 7200);
        assert_eq!(seconds_of(Some("45"), 60), 45);
        assert_eq!(seconds_of(None, 60), 60);
        assert_eq!(seconds_of(Some("soon"), 60), 60);
    }

    #[test]
    fn errors_are_said_in_both_versions() {
        let error = AuthError::new(400, "invalid_credentials", "Invalid login credentials");
        let reply = error.reply(true);
        assert_eq!(reply.status, 400);
        assert_eq!(&reply.body[..], br#"{"code":"invalid_credentials","message":"Invalid login credentials"}"#);
        assert!(reply.headers.contains(&("x-sb-error-code".to_owned(), "invalid_credentials".to_owned())));
        assert!(reply.headers.contains(&("x-supabase-api-version".to_owned(), "2024-01-01".to_owned())));
        let older = error.reply(false);
        assert_eq!(
            &older.body[..],
            br#"{"code":400,"error_code":"invalid_credentials","msg":"Invalid login credentials"}"#
        );
    }
}
