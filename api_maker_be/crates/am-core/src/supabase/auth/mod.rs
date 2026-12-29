//! `/auth/v1` : Supabase Auth (GoTrue), on GoTrue's own tables of the project's database (`auth.users`,
//! `auth.identities`, `auth.sessions`, `auth.refresh_tokens`, `auth.mfa_*`, `auth.one_time_tokens`, `auth.flow_state`).
//! An existing Supabase database signs its users in at once : passwords are the bcrypt hashes GoTrue wrote.
//!
//! The answers are GoTrue's (2.200) : the same keys in the same cases (a user just made has no `confirmed_at`, that
//! column is made by the database), the same errors with their codes (`x-sb-error-code`, API version `2024-01-01`),
//! the same claims in the access tokens, signed with the project's key of P-256. The hooks of the settings are called at
//! the steps they name ([`hooks`]) : the project's own mail and SMS providers are two of them.

pub mod admin;
mod audit;
pub mod captcha;
pub mod custom_providers;
pub mod external;
pub mod hooks;
pub mod limits;
pub mod mail;
pub mod mfa;
pub mod oauth1;
pub mod oauth_server;
pub mod own_providers;
mod params;
pub mod passkeys;
pub mod passwords;
pub mod providers;
mod recovery_codes;
pub mod redirects;
pub mod sessions;
pub mod sms;
pub mod sso;
pub mod users;
mod webauthn_factors;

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
    /// Why a password is weak (`length`, `characters`, `pwned`) : told beside the error (`weak_password`).
    pub reasons: Vec<String>,
}

impl AuthError {
    /// An error.
    #[must_use]
    pub fn new(status: u16, code: &str, message: impl Into<String>) -> Self {
        Self {
            status,
            code: code.to_owned(),
            message: message.into(),
            oauth: false,
            unnamed: false,
            reasons: Vec::new(),
        }
    }

    /// An error of OAuth : `400 { error, error_description }` (`invalid request`, `invalid nonce`…).
    #[must_use]
    pub fn oauth(error: &str, description: impl Into<String>) -> Self {
        Self { oauth: true, ..Self::new(400, error, description) }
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
    /// which does not say the version. That one is told an id of an error which is the server's (`error_id`), which the log
    /// says too.
    #[must_use]
    pub fn reply(&self, versioned: bool) -> Reply {
        if self.oauth {
            let mut reply = Reply::json(self.status, &json!({ "error": self.code, "error_description": self.message }));
            reply.headers = vec![("content-type".to_owned(), "application/json".to_owned())];
            return reply;
        }
        let mut body = if versioned {
            json!({ "code": self.code, "message": self.message })
        } else {
            json!({ "code": self.status, "error_code": self.code, "msg": self.message })
        };
        if !versioned && self.status >= 500 {
            let id = uuid::Uuid::new_v4().to_string();
            tracing::error!(error_id = id, "{}", self.message);
            body["error_id"] = json!(id);
        }
        let weak = !self.reasons.is_empty();
        if weak {
            body["weak_password"] = json!({ "reasons": self.reasons });
        }
        let mut reply = Reply::json(self.status, &body);
        reply.headers = vec![("content-type".to_owned(), "application/json".to_owned())];
        // (GoTrue says the code of a weak password in the body alone, to a client which says its version.)
        if !self.unnamed && !(weak && versioned) {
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
    /// `password_requirements` : the kinds of characters a password needs one of each of.
    pub password_characters: Vec<String>,
    /// `[auth.email] secure_password_change` : who signed in long ago proves again who they are before a new password.
    pub secure_password_change: bool,
    /// `[auth.email] require_current_password` : a new password asks for the old one.
    pub require_current_password: bool,
    /// `enable_refresh_token_rotation`.
    pub rotation: bool,
    /// `refresh_token_reuse_interval`, in seconds.
    pub reuse_interval: i64,
    /// `[auth.sessions] timebox` : a session ends this long after its sign-in, in seconds.
    pub session_timebox: Option<f64>,
    /// `[auth.sessions] inactivity_timeout` : a session ends when it was not renewed for this long, in seconds.
    pub session_inactivity: Option<f64>,
    /// `[auth.sms] enabled` (`enable_signup` before the CLI 3).
    pub sms: bool,
    /// `[auth.sms] enable_confirmations` off : phone numbers are confirmed by their code alone.
    pub sms_autoconfirm: bool,
    /// The SMS provider which is on (`twilio`…), when one is.
    pub sms_provider: Option<String>,
    /// `[auth.sms.test_otp]` : numbers and their fixed codes.
    pub test_otp: BTreeMap<String, String>,
    /// `[auth.sms] otp_length`.
    pub sms_otp_length: usize,
    /// `[auth.sms] otp_expiry`, in seconds.
    pub sms_otp_expiry: i64,
    /// `[auth.sms] template` : the text of an SMS.
    pub sms_template: String,
    /// `[auth.sms] max_frequency`, in seconds.
    pub sms_frequency: i64,
    /// `[auth.mfa.totp] enroll_enabled`.
    pub totp_enroll: bool,
    /// `[auth.mfa.totp] verify_enabled`.
    pub totp_verify: bool,
    /// `[auth.mfa.phone]` : a code by SMS as the second factor.
    pub phone_factor: PhoneFactor,
    /// `[auth.mfa.recovery_codes] enroll_enabled`.
    pub recovery_codes_enroll: bool,
    /// `[auth.mfa.recovery_codes] verify_enabled`.
    pub recovery_codes_verify: bool,
    /// `[auth.mfa] max_enrolled_factors`.
    pub max_factors: i64,
    /// The hooks (`[auth.hook.<name>]`).
    pub hooks: hooks::Hooks,
    /// The project runs on a developer's machine ([`am_supabase::config::Project::is_local`]).
    pub local: bool,
    /// The OAuth providers which are on, by name : (client id, secret, redirect URI, scopes).
    pub providers: BTreeMap<String, Provider>,
    /// The address of `/auth/v1` from outside.
    pub issuer: String,
    /// The issuer of the tokens (`jwt_issuer`) : that address, unless the settings say another.
    pub token_issuer: String,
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
    /// `[auth.saml]` : sign-in with SAML identity providers (`/sso`). A setting of API Maker
    /// (`api_maker/config.toml`) : Supabase's CLI runs no SAML.
    pub saml: sso::Saml,
    /// `[auth.oauth_server]` : other programs sign the project's users in.
    pub oauth_server: oauth_server::OAuthServer,
    /// `[auth.rate_limit]` : how often one address may try.
    pub limits: limits::Limits,
    /// `[auth.email.notification.<kind>] enabled` : the changes of an account its user is told by mail.
    pub notifies: Vec<mail::Kind>,
    /// Whether what is done is noted in `auth.audit_log_entries` (`[auth.audit_log] disable_postgres` : no).
    pub audit: bool,
}

/// The second factor which is a code by SMS (`[auth.mfa.phone]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhoneFactor {
    /// `enroll_enabled`.
    pub enroll: bool,
    /// `verify_enabled`.
    pub verify: bool,
    /// `otp_length`.
    pub otp_length: usize,
    /// `template` : the text of its SMS.
    pub template: String,
    /// `max_frequency`, in seconds.
    pub frequency: i64,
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
    /// The settings say who it is. Else it is the site.
    pub set: bool,
}

/// An OAuth provider which is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provider {
    /// `client_id` : the client of its sign-in page, then the ones of the project's apps, whose ID tokens are taken too.
    pub client_ids: Vec<String>,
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

impl Provider {
    /// The client of its sign-in page.
    #[must_use]
    pub fn client(&self) -> &str {
        self.client_ids.first().map_or("", String::as_str)
    }

    /// Every client an ID token may be made for.
    pub fn clients(&self) -> impl Iterator<Item = &str> {
        self.client_ids.iter().map(String::as_str).filter(|client| !client.is_empty())
    }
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

/// Seconds of a duration as Go reads one (`time.ParseDuration`) : `300ms`, `1.5h`, `2h45m`, a sign before it.
///
/// # Errors
///
/// In Go's words, for a text which is none.
pub(crate) fn go_duration(text: &str) -> std::result::Result<f64, String> {
    let quoted = || super::tokens::go_quote(text);
    let invalid = || format!("time: invalid duration {}", quoted());
    let (sign, mut rest) = match text.as_bytes().first() {
        Some(b'-') => (-1.0, &text[1..]),
        Some(b'+') => (1.0, &text[1..]),
        _ => (1.0, text),
    };
    if rest == "0" {
        return Ok(0.0);
    }
    if rest.is_empty() {
        return Err(invalid());
    }
    let mut seconds = 0.0;
    while !rest.is_empty() {
        let number = rest.find(|letter: char| !letter.is_ascii_digit() && letter != '.').unwrap_or(rest.len());
        let (amount, after) = rest.split_at(number);
        if amount.matches('.').count() > 1 || !amount.bytes().any(|byte| byte.is_ascii_digit()) {
            return Err(invalid());
        }
        let unit = after.find(|letter: char| letter.is_ascii_digit() || letter == '.').unwrap_or(after.len());
        let (unit, after) = after.split_at(unit);
        let each = match unit {
            "ns" => 1e-9,
            "us" | "µs" | "μs" => 1e-6,
            "ms" => 1e-3,
            "s" => 1.0,
            "m" => 60.0,
            "h" => 3600.0,
            "" => return Err(format!("time: missing unit in duration {}", quoted())),
            _ => return Err(format!("time: unknown unit {} in duration {}", super::tokens::go_quote(unit), quoted())),
        };
        seconds += amount.parse::<f64>().map_err(|_| invalid())? * each;
        rest = after;
    }
    // (Go counts nanoseconds in 64 bits.)
    if seconds * 1e9 > 9_223_372_036_854_775_807.0 {
        return Err(invalid());
    }
    Ok(sign * seconds)
}

/// The kinds of characters `password_requirements` asks for, as the command line of Supabase says them to GoTrue.
fn password_characters(requirements: Option<&str>) -> Vec<String> {
    const LOWER: &str = "abcdefghijklmnopqrstuvwxyz";
    const UPPER: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    const DIGITS: &str = "0123456789";
    const SYMBOLS: &str = "!@#$%^&*()_+-=[]{};'\\:\"|<>?,./`~";
    let kinds: Vec<String> = match requirements.unwrap_or_default() {
        "letters_digits" => vec![format!("{LOWER}{UPPER}"), DIGITS.to_owned()],
        "lower_upper_letters_digits" => vec![LOWER.to_owned(), UPPER.to_owned(), DIGITS.to_owned()],
        "lower_upper_letters_digits_symbols" => {
            vec![LOWER.to_owned(), UPPER.to_owned(), DIGITS.to_owned(), SYMBOLS.to_owned()]
        }
        _ => Vec::new(),
    };
    kinds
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
                        client_ids: text("client_id")
                            .map(|ids| ids.split(',').map(|id| id.trim().to_owned()).collect())
                            .unwrap_or_default(),
                        secret: text("secret").unwrap_or_default(),
                        redirect_uri: text("redirect_uri"),
                        url: text("url"),
                        skip_nonce_check: flag("skip_nonce_check"),
                        email_optional: flag("email_optional"),
                    },
                );
            }
        }
        let lasting =
            |path: &str| project.text(path).and_then(|text| go_duration(text).ok()).filter(|most| *most > 0.0);
        let digits = |path: &str| usize::try_from(number(path, 6)).unwrap_or(6).clamp(6, 10);
        let site_url =
            project.text("auth.site_url").unwrap_or("http://localhost:3000").trim_end_matches('/').to_owned();
        let webauthn = WebAuthn::of(project, &site_url);
        Self {
            site_url,
            redirect_urls: project.texts("auth.additional_redirect_urls"),
            jwt_expiry: number("auth.jwt_expiry", 3600),
            signup: flag("auth.enable_signup", true),
            anonymous: flag("auth.enable_anonymous_sign_ins", false),
            // (`enable_signup` of the older settings switches the whole provider, as in Supabase's command line.)
            email: flag("auth.email.enabled", flag("auth.email.enable_signup", true)),
            email_confirmations: flag("auth.email.enable_confirmations", false),
            otp_length: digits("auth.email.otp_length"),
            otp_expiry: number("auth.email.otp_expiry", 3600),
            email_frequency: seconds_of(project.text("auth.email.max_frequency"), 1),
            double_confirm: flag("auth.email.double_confirm_changes", true),
            password_length: usize::try_from(number("auth.minimum_password_length", 6)).unwrap_or(6),
            password_characters: password_characters(project.text("auth.password_requirements")),
            secure_password_change: flag("auth.email.secure_password_change", false),
            require_current_password: flag("auth.email.require_current_password", false),
            rotation: flag("auth.enable_refresh_token_rotation", true),
            reuse_interval: number("auth.refresh_token_reuse_interval", 10),
            session_timebox: lasting("auth.sessions.timebox"),
            session_inactivity: lasting("auth.sessions.inactivity_timeout"),
            sms: project.flag("auth.sms.enabled").unwrap_or_else(|| flag("auth.sms.enable_signup", false)),
            sms_autoconfirm: !flag("auth.sms.enable_confirmations", false),
            sms_provider,
            test_otp,
            sms_otp_length: digits("auth.sms.otp_length"),
            // (Supabase's command line gives a code this long to be typed in, whatever the settings leave out.)
            sms_otp_expiry: number("auth.sms.otp_expiry", 6000),
            sms_template: project.text("auth.sms.template").unwrap_or("Your code is {{ .Code }}").to_owned(),
            sms_frequency: seconds_of(project.text("auth.sms.max_frequency"), 5),
            totp_enroll: flag("auth.mfa.totp.enroll_enabled", true),
            totp_verify: flag("auth.mfa.totp.verify_enabled", true),
            phone_factor: PhoneFactor {
                enroll: flag("auth.mfa.phone.enroll_enabled", false),
                verify: flag("auth.mfa.phone.verify_enabled", false),
                otp_length: digits("auth.mfa.phone.otp_length"),
                template: project.text("auth.mfa.phone.template").unwrap_or("Your code is {{ .Code }}").to_owned(),
                frequency: seconds_of(project.text("auth.mfa.phone.max_frequency"), 5),
            },
            recovery_codes_enroll: flag("auth.mfa.recovery_codes.enroll_enabled", false),
            recovery_codes_verify: flag("auth.mfa.recovery_codes.verify_enabled", false),
            max_factors: number("auth.mfa.max_enrolled_factors", 10),
            hooks: hooks::Hooks::of(project),
            local: project.is_local(),
            providers,
            token_issuer: project
                .text("auth.jwt_issuer")
                .map_or_else(|| format!("{}/auth/v1", project.external_url), str::to_owned),
            issuer: format!("{}/auth/v1", project.external_url),
            mail_from: (
                project.text("auth.email.smtp.sender_name").unwrap_or("Admin").to_owned(),
                project.text("auth.email.smtp.admin_email").unwrap_or("admin@email.com").to_owned(),
            ),
            manual_linking: flag("auth.enable_manual_linking", false),
            passkeys: flag("auth.passkey.enabled", false),
            webauthn,
            webauthn_enroll: flag("auth.mfa.web_authn.enroll_enabled", false),
            webauthn_verify: flag("auth.mfa.web_authn.verify_enabled", false),
            saml: sso::Saml::of(project),
            oauth_server: oauth_server::OAuthServer::of(project),
            limits: limits::Limits::of(project),
            audit: !flag("auth.audit_log.disable_postgres", false),
            notifies: mail::Kind::NOTIFICATIONS.into_iter().filter(|kind| flag(&kind.setting(), false)).collect(),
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

    /// Where a request wants the browser to go : the address it names, else the page it comes from (`Referer`), when the
    /// settings allow it, else the site. (`GetReferrer` of GoTrue.)
    #[must_use]
    pub fn redirect_for(&self, asked: &Asked, named: Option<&str>) -> String {
        [named, asked.header("referer")]
            .into_iter()
            .flatten()
            .find(|address| !address.is_empty() && redirects::allowed(&self.site_url, &self.redirect_urls, address))
            .map_or_else(|| self.site_url.clone(), str::to_owned)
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
            set: project.text("auth.webauthn.rp_id").is_some() || !origins.is_empty(),
            rp_id: project.text("auth.webauthn.rp_id").map_or(host, str::to_owned),
            rp_display_name: project.text("auth.webauthn.rp_display_name").unwrap_or("Supabase").to_owned(),
            rp_origins: if origins.is_empty() { vec![site_url.to_owned()] } else { origins },
        }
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

/// Where the link of a mail goes back to : supabase-js says it in the URL of the request (`redirectTo`, `emailRedirectTo`).
fn redirect_of(settings: &Settings, asked: &Asked, query: &BTreeMap<String, String>) -> String {
    settings.redirect_for(asked, asked.header("redirect_to").or_else(|| query.get("redirect_to").map(String::as_str)))
}

/// A JSON answer of GoTrue (`application/json`, no charset).
fn ok(body: &Value) -> Reply {
    let mut reply = Reply::json(200, body);
    reply.headers = vec![("content-type".to_owned(), "application/json".to_owned())];
    reply
}

/// The part of a statement which takes away rows nobody can use any more, a few with each new one : a table of flows or of
/// challenges does not grow for ever. `old` : when a row is one of them.
fn without_old(table: &str, old: &str) -> String {
    format!(
        "WITH old_{table} AS (DELETE FROM auth.{table} WHERE id IN \
         (SELECT id FROM auth.{table} WHERE {old} LIMIT 100 FOR UPDATE SKIP LOCKED))"
    )
}

/// A row which was made a day ago ([`without_old`]).
const A_DAY_OLD: &str = "created_at < now() - interval '24 hours'";

/// The address of who asks, written one way : the one a proxy in front of the server saw, behind one
/// ([`super::handle`]).
fn ip_of(asked: &Asked) -> String {
    asked.remote.to_canonical().to_string()
}

/// The header `Authorization` as Auth reads it (`(?i)^bearer (\S+)$`) : the word in letters of any size, one token behind it. What is
/// written another way (`Bearer Bearer …`) holds no token, where the key of the request comes in `apikey`. (Several spaces before
/// the token are read here, as they always were.)
fn read_as_auth_does<'a>(said: &'a str, apikey: Option<&str>) -> std::borrow::Cow<'a, str> {
    let is_bearer = said.get(..7).is_some_and(|word| word.eq_ignore_ascii_case("bearer "));
    let token = said.get(7..).filter(|_| is_bearer).map_or("", str::trim);
    if token.contains(char::is_whitespace) && apikey.is_some_and(|key| !key.trim().is_empty()) {
        return "".into();
    }
    if is_bearer { format!("Bearer {token}").into() } else { said.into() }
}

/// The caller of a request : its key, and its user token when it carries one.
fn caller_of(context: &Context, asked: &Asked, now: i64) -> Result<Caller> {
    if let Some(caller) = Caller::without_key(&context.project, asked) {
        return Ok(caller);
    }
    let authorization = asked.header("authorization").map(|said| read_as_auth_does(said, asked.header("apikey")));
    context.keys.caller_own(asked.header("apikey"), authorization.as_deref(), now).map_err(|error| {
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

/// Whether a path is something of a user, or of the server. The others are open to everybody, and what stands in `Authorization`
/// counts for nothing there : an app whose session ended signs in with its token still in the header.
fn asks_who_it_is(path: &str) -> bool {
    let is_under = |asked: &str| path.strip_prefix(asked).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    ["/user", "/logout", "/reauthenticate", "/invite", "/factors", "/passkeys", "/admin"].into_iter().any(is_under)
        && !is_under("/passkeys/authentication")
}

/// Who asks for something of a user, or of the server, without any token.
fn no_token() -> AuthError {
    AuthError::new(401, "no_authorization", "This endpoint requires a valid Bearer token")
}

/// The caller must be the service role (a secret key, or a JWT of role `service_role`).
fn admin_only(caller: &Caller) -> Result<()> {
    if oauth_server::is_of_a_program(caller) {
        return Err(oauth_server::not_for_programs());
    }
    if caller.role == "service_role" || (caller.key == KeyKind::Secret && caller.user_token.is_none()) {
        Ok(())
    } else if !caller.has_token {
        Err(no_token())
    } else {
        Err(AuthError::new(403, "not_admin", "User not allowed"))
    }
}

/// Answers a request of `/auth/v1`.
pub async fn handle(context: &Context, asked: &Asked, now: i64) -> Reply {
    let versioned = asked.header("x-supabase-api-version").is_some_and(|version| version >= API_VERSION);
    let mut reply = match route(context, asked, now).await {
        Ok(reply) => reply,
        Err(error) => error.reply(versioned),
    };
    // Go writes the page of a redirect for who reads one (`http.Redirect`).
    if (300..400).contains(&reply.status) && !matches!(asked.method.as_str(), "GET" | "HEAD") {
        reply.body = Bytes::new();
        reply.headers.retain(|(name, _)| name != "content-type");
    }
    reply
}

#[am_boxed::boxed]
async fn route(context: &Context, asked: &Asked, now: i64) -> Result<Reply> {
    let path = asked.path.strip_prefix("/auth/v1").unwrap_or(&asked.path).trim_end_matches('/');
    let settings = Settings { asked_from: ip_of(asked), ..Settings::of(context) };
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
        ("GET", "/authorize") => return external::authorize(context, &settings, asked).await,
        ("GET", "/verify") => {
            limits::attempt(&settings, asked, None, path, now)?;
            return sessions::verify_link(context, &settings, asked, now).await;
        }
        // Where the providers send the browser back : no key comes with it.
        ("GET" | "POST", "/callback") => return external::callback(context, &settings, asked, now).await,
        ("GET", "/.well-known/openid-configuration" | oauth_server::OPENID_AT_THE_ROOT) => {
            return oauth_server::metadata(&settings, false);
        }
        ("GET", "/.well-known/oauth-authorization-server" | oauth_server::OAUTH_AT_THE_ROOT) => {
            return oauth_server::metadata(&settings, true);
        }
        _ => {}
    }
    // The directories of companies (SCIM) : Supabase has them off, unless its platform turns them on.
    if path == "/scim/v2" || path.starts_with("/scim/v2/") {
        return Err(AuthError::new(404, "feature_disabled", "SCIM server is disabled"));
    }
    // The doors of the identity providers : one for all, and one for each with a scope of its own.
    match (method, sso::door(path)) {
        ("GET", Some((scope, "metadata"))) => return sso::metadata(context, &settings, asked, scope).await,
        ("POST", Some((scope, "acs"))) => {
            limits::attempt(&settings, asked, None, path, now)?;
            return sso::acs(context, &settings, asked, scope, now).await;
        }
        (_, Some((_, "metadata" | "acs"))) => return Ok(no_method()),
        _ => {}
    }
    // The programs which sign users in have no key of the project.
    if let Some(rest) = path.strip_prefix("/oauth/") {
        return oauth_server::route(context, &settings, asked, rest, now).await;
    }
    let caller = match caller_of(context, asked, now) {
        Err(refused) if refused.code == "bad_jwt" && !asks_who_it_is(path) => {
            let mut open = asked.clone();
            open.headers.retain(|(name, _)| name != "authorization");
            caller_of(context, &open, now)?
        }
        caller => caller?,
    };
    if path == "/user/oauth/grants" && matches!(method, "GET" | "DELETE") {
        return oauth_server::grants(context, &settings, asked, &caller).await;
    }
    if let Some(rest) = path.strip_prefix("/admin/oauth/") {
        admin_only(&caller)?;
        return oauth_server::admin(context, &settings, asked, rest).await;
    }
    let query = query_of(asked);
    let grant = query.get("grant_type").map(String::as_str);
    // Who opens the doors an attacker would knock at : not more often than the project says, and no machine where it asks for
    // proof of a person.
    limits::attempt(&settings, asked, Some(&caller), path, now)?;
    if captcha::is_asked(method, path, grant) {
        captcha::check(context, asked, &caller).await?;
    }
    match (method, path) {
        ("POST", "/signup") => users::signup(context, &settings, asked, &query, now).await,
        ("POST", "/token") if grant == Some("id_token") => {
            external::id_token(context, &settings, asked, &caller, now).await
        }
        ("POST", "/token") => sessions::token(context, &settings, asked, &query, now).await,
        ("GET", "/user/identities/authorize") => external::link_authorize(context, &settings, asked, &caller).await,
        ("POST", "/sso") => sso::start(context, &settings, asked, now).await,
        ("POST", "/logout") => sessions::logout(context, &settings, &caller, &query).await,
        ("GET", "/user") => users::get_user(context, &caller).await,
        ("PUT", "/user") => users::update_user(context, &settings, asked, &caller, &query, now).await,
        ("GET", "/reauthenticate") => users::reauthenticate(context, &settings, &caller, now).await,
        ("POST", "/otp") => users::otp(context, &settings, asked, &query, now).await,
        ("POST", "/magiclink") => users::magic_link(context, &settings, asked, &query, now).await,
        ("POST", "/verify") => sessions::verify(context, &settings, asked, now).await,
        ("POST", "/resend") => users::resend(context, &settings, asked, &query, now).await,
        ("POST", "/recover") => users::recover(context, &settings, asked, &query, now).await,
        ("POST", "/invite") => {
            admin_only(&caller)?;
            admin::invite(context, &settings, asked, &caller, &query, now).await
        }
        _ => {
            if path == "/factors" || path.starts_with("/factors/") {
                return mfa::route(context, &settings, asked, &caller, path, now).await;
            }
            if let Some(identity) = path.strip_prefix("/user/identities/")
                && method == "DELETE"
            {
                return external::unlink(context, &settings, asked, &caller, identity).await;
            }
            if path == "/passkeys" || path.starts_with("/passkeys/") {
                return passkeys::route(context, &settings, asked, &caller, path, now).await;
            }
            if let Some(rest) = path.strip_prefix("/admin") {
                admin_only(&caller)?;
                if rest == "/sso/providers" || rest.starts_with("/sso/providers/") {
                    return sso::admin(context, asked, rest).await;
                }
                if let Some(own) = rest.strip_prefix("/custom-providers")
                    && let Some(identifier) = own.strip_prefix('/').map(Some).or(own.is_empty().then_some(None))
                    && identifier.is_none_or(|identifier| !identifier.contains('/'))
                {
                    return custom_providers::admin(context, asked, identifier).await;
                }
                if let Some(user_passkeys) = passkeys::admin_path(rest) {
                    return passkeys::admin(context, &settings, asked, &caller, user_passkeys).await;
                }
                return admin::route(context, &settings, asked, &caller, rest, &query).await;
            }
            Ok(nowhere(path))
        }
    }
}

/// The paths of `/auth/v1` which are there with another method than the one of a request.
const PATHS: [&str; 24] = [
    "/health",
    "/settings",
    "/.well-known/jwks.json",
    "/.well-known/openid-configuration",
    "/.well-known/oauth-authorization-server",
    "/authorize",
    "/verify",
    "/callback",
    "/sso",
    "/signup",
    "/token",
    "/user",
    "/user/identities/authorize",
    "/user/oauth/grants",
    "/logout",
    "/reauthenticate",
    "/otp",
    "/magiclink",
    "/resend",
    "/recover",
    "/invite",
    "/factors",
    "/factors/recovery-codes",
    "/passkeys",
];

/// The answer of GoTrue's router (chi) for a path which is not there, or not with this method.
fn nowhere(path: &str) -> Reply {
    if PATHS.contains(&path) {
        return no_method();
    }
    super::unmet::note(|| "the address".to_owned());
    Reply {
        status: 404,
        headers: vec![
            ("content-type".to_owned(), "text/plain; charset=utf-8".to_owned()),
            ("x-content-type-options".to_owned(), "nosniff".to_owned()),
        ],
        body: Bytes::from_static(b"404 page not found\n"),
    }
}

/// `405`, which GoTrue answers without a word.
fn no_method() -> Reply {
    Reply { status: 405, headers: Vec::new(), body: Bytes::new() }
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
        "saml_enabled": settings.saml.enabled,
        // (GoTrue finds an empty certificate where SAML is off, and calls it one.)
        "saml_private_key_next_configured": !settings.saml.enabled || settings.saml.next.is_some(),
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

/// The page of a redirect, as Go writes it.
fn link_to(location: &str, status: &str) -> Bytes {
    let escaped = location.replace('&', "&amp;");
    Bytes::from(format!("<a href=\"{escaped}\">{status}</a>.\n\n"))
}

/// The answer of a redirect.
fn redirect(location: &str) -> Reply {
    Reply {
        status: 302,
        headers: vec![
            ("content-type".to_owned(), "text/html; charset=utf-8".to_owned()),
            ("location".to_owned(), location.to_owned()),
        ],
        body: link_to(location, "Found"),
    }
}

#[cfg(test)]
mod flows_tests;
#[cfg(test)]
mod guards_tests;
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
    fn a_header_holds_one_token_behind_its_word() {
        for (said, read) in [
            ("Bearer a.b.c", "Bearer a.b.c"),
            ("BEARER a.b.c", "Bearer a.b.c"),
            ("bEaReR   a.b.c ", "Bearer a.b.c"),
            // (Nothing a token can be read from : who asks is who the key says.)
            ("Bearer Bearer a.b.c", ""),
            ("Bearer a.b.c more", ""),
            ("Bearer a.b.c, Bearer a.b.c", ""),
            ("Bearer", "Bearer"),
            ("Token a.b.c", "Token a.b.c"),
            ("a.b.c", "a.b.c"),
            ("é", "é"),
        ] {
            assert_eq!(read_as_auth_does(said, Some("key")), read, "{said}");
        }
        // Without a key of its own a request has nothing but that header.
        assert_eq!(read_as_auth_does("Bearer a b", None), "Bearer a b");
    }

    /// An app whose session ended keeps its token in the header : it signs in, and asks for nothing of a user with it.
    #[test]
    fn the_open_doors_of_auth_do_not_ask_who_it_is() {
        for open in [
            "/token",
            "/signup",
            "/otp",
            "/magiclink",
            "/recover",
            "/verify",
            "/resend",
            "/sso",
            "/passkeys/authentication/options",
            "/users",
        ] {
            assert!(!asks_who_it_is(open), "{open}");
        }
        for closed in [
            "/user",
            "/user/identities/authorize",
            "/user/oauth/grants",
            "/logout",
            "/reauthenticate",
            "/invite",
            "/factors",
            "/factors/x/verify",
            "/passkeys",
            "/passkeys/registration/options",
            "/admin/users",
        ] {
            assert!(asks_who_it_is(closed), "{closed}");
        }
    }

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
