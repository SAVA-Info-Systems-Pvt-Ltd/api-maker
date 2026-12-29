//! The hooks of Auth (`[auth.hook.<name>]` of Supabase's settings) : the project's own code at a step of Auth. Two of
//! them send : `send_email` and `send_sms` hand each code to the provider the project chose (Resend, SendGrid, Twilio,
//! MessageBird…). The others decide : what an access token holds, who may be a user, whether a password or a second
//! factor may be tried again.
//!
//! A hook is a function of the database (`pg-functions://postgres/<schema>/<function>`) or a URL, as on Supabase, so a hook
//! written for one works on the other. A URL is called as Standard Webhooks says : a JSON body signed with the secrets of
//! the settings (`webhook-id`, `webhook-timestamp`, `webhook-signature`). One which names an Edge Function of the project
//! (`…/functions/v1/<name>`, at its own address or on this machine) is answered inside the engine, with no request over the
//! network.
//!
//! What is sent, the limits and the words of every refusal were recorded on GoTrue 2.199 (16 Dec 2026). Where GoTrue does
//! not start with a hook it can not read, the step which needs it is refused and the log says why : a hook which
//! decides is never left out.

use std::time::Duration;

use am_supabase::config::Project;
use base64::Engine as _;
use hmac::{KeyInit as _, Mac as _};
use serde_json::{Map, Value, json};

use super::{AuthError, Result, Settings};
use crate::supabase::{Asked, Context, functions, webhooks};

/// The most a call of a hook may take, its tries together.
const PATIENCE: Duration = Duration::from_secs(5);
/// How often a hook which can not be reached is tried.
const TRIES: usize = 3;
/// The wait between two tries.
const PAUSE: Duration = Duration::from_secs(2);
/// The most a function of the database may take.
const FUNCTION_PATIENCE: &str = "2s";
/// The longest answer of a hook.
const MOST: usize = 200 * 1024;

/// The hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Name {
    /// `send_email` : sends the mails of Auth.
    SendEmail,
    /// `send_sms` : sends the codes by SMS.
    SendSms,
    /// `custom_access_token` : the claims of an access token.
    CustomAccessToken,
    /// `before_user_created` : whether somebody may become a user.
    BeforeUserCreated,
    /// `after_user_created` : somebody became a user.
    AfterUserCreated,
    /// `password_verification_attempt` : whether a try of a password counts.
    PasswordVerification,
    /// `mfa_verification_attempt` : whether a try of a second factor counts.
    MfaVerification,
}

impl Name {
    /// Every hook.
    pub const ALL: [Self; 7] = [
        Self::SendEmail,
        Self::SendSms,
        Self::CustomAccessToken,
        Self::BeforeUserCreated,
        Self::AfterUserCreated,
        Self::PasswordVerification,
        Self::MfaVerification,
    ];

    /// Its name in the settings.
    #[must_use]
    pub const fn setting(self) -> &'static str {
        match self {
            Self::SendEmail => "send_email",
            Self::SendSms => "send_sms",
            Self::CustomAccessToken => "custom_access_token",
            Self::BeforeUserCreated => "before_user_created",
            Self::AfterUserCreated => "after_user_created",
            Self::PasswordVerification => "password_verification_attempt",
            Self::MfaVerification => "mfa_verification_attempt",
        }
    }

    /// Its name in what it is sent (`metadata.name`).
    const fn said(self) -> &'static str {
        match self {
            Self::SendEmail => "send-email",
            Self::SendSms => "send-sms",
            Self::CustomAccessToken => "customize-access-token",
            Self::BeforeUserCreated => "before-user-created",
            Self::AfterUserCreated => "after-user-created",
            Self::PasswordVerification => "password-verification",
            Self::MfaVerification => "mfa-verification",
        }
    }
}

/// What a hook calls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// A function of the project's database.
    Function {
        /// Its schema.
        schema: String,
        /// Its name.
        name: String,
    },
    /// A URL.
    Url(String),
}

/// A hook which is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hook {
    /// Which one.
    pub name: Name,
    /// `uri`, as the settings write it.
    pub uri: String,
    /// What it calls.
    pub target: Target,
    /// The keys a call over HTTP is signed with.
    secrets: Vec<Vec<u8>>,
}

/// The hooks of a project which are on : each one, or why it can not be called.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hooks(Vec<(Name, std::result::Result<Hook, String>)>);

impl Hooks {
    /// The hooks of the settings.
    #[must_use]
    pub fn of(project: &Project) -> Self {
        let on = |name: &Name| project.flag(&format!("auth.hook.{}.enabled", name.setting())).unwrap_or(false);
        Self(Name::ALL.into_iter().filter(on).map(|name| (name, Hook::of(project, name))).collect())
    }

    /// A hook, when it is on.
    ///
    /// # Errors
    ///
    /// Why it can not be called : its settings are not whole.
    pub fn get(&self, name: Name) -> std::result::Result<Option<&Hook>, &str> {
        match self.0.iter().find(|(found, _)| *found == name) {
            None => Ok(None),
            Some((_, Ok(hook))) => Ok(Some(hook)),
            Some((_, Err(why))) => Err(why),
        }
    }

    /// Each hook which is on, with why it can not be called when it can not.
    pub fn iter(&self) -> impl Iterator<Item = (Name, std::result::Result<&Hook, &str>)> {
        self.0.iter().map(|(name, hook)| (*name, hook.as_ref().map_err(String::as_str)))
    }
}

impl Hook {
    fn of(project: &Project, name: Name) -> std::result::Result<Self, String> {
        let section = format!("[auth.hook.{}]", name.setting());
        let uri = project
            .text(&format!("auth.hook.{}.uri", name.setting()))
            .ok_or_else(|| format!("{section} names no uri : a URL, or pg-functions://postgres/<schema>/<function>."))?
            .to_owned();
        if let Some(rest) = uri.strip_prefix("pg-functions://") {
            let parts: Vec<&str> = rest.split('/').collect();
            let [_database, schema, function] = parts.as_slice() else {
                return Err(format!("{section} uri is pg-functions://postgres/<schema>/<function>, not {uri}."));
            };
            let target = Target::Function { schema: (*schema).to_owned(), name: (*function).to_owned() };
            return Ok(Self { name, uri, target, secrets: Vec::new() });
        }
        let secrets = project.text(&format!("auth.hook.{}.secrets", name.setting())).unwrap_or_default();
        check_url(&uri).map_err(|why| format!("{section} {why}"))?;
        Ok(Self { name, target: Target::Url(uri.clone()), uri, secrets: secrets_of(secrets, &section)? })
    }
}

/// A URL a hook may have : `https`, or `http` on this machine or a private network (the codes of people go there).
fn check_url(uri: &str) -> std::result::Result<(), String> {
    let url = url::Url::parse(uri).map_err(|_| format!("uri is no address : {uri}"))?;
    match url.scheme() {
        "https" => Ok(()),
        "http" if url.host_str().is_some_and(am_supabase::config::is_private_host) => Ok(()),
        "http" => {
            Err(format!("uri is http://, and {} is on the Internet : use https.", url.host_str().unwrap_or("it")))
        }
        _ => Err(format!("uri is https://… or pg-functions://postgres/<schema>/<function>, not {uri}.")),
    }
}

/// The keys of `secrets` : `v1,whsec_<base64>`, several between `|` (the old one and the new one, while it changes).
fn secrets_of(text: &str, section: &str) -> std::result::Result<Vec<Vec<u8>>, String> {
    if text.trim().is_empty() {
        return Err(format!(
            "{section} has no secrets : the variable of `secrets = \"env(…)\"` is not set. Make one with : echo \"v1,whsec_$(openssl rand -base64 32)\""
        ));
    }
    text.split('|')
        .map(|secret| {
            let encoded = secret.trim().strip_prefix("v1,whsec_").unwrap_or_default();
            base64::engine::general_purpose::STANDARD
                .decode(encoded)
                .ok()
                .filter(|_| (32..=88).contains(&encoded.len()))
                .ok_or_else(|| {
                    format!("{section} has a secret which is not `v1,whsec_<base64>` (32 to 88 letters after whsec_).")
                })
        })
        .collect()
}

/// The signature of a call, as Standard Webhooks makes it : HMAC-SHA256 of `<id>.<timestamp>.<body>` with each key.
pub(super) fn signature(secrets: &[Vec<u8>], id: &str, timestamp: i64, body: &str) -> String {
    let signed = secrets.iter().filter_map(|secret| {
        let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(secret).ok()?;
        mac.update(format!("{id}.{timestamp}.{body}").as_bytes());
        Some(format!("v1,{}", base64::engine::general_purpose::STANDARD.encode(mac.finalize().into_bytes())))
    });
    signed.collect::<Vec<_>>().join(", ")
}

/// Calls a hook with what it is about (its keys after `metadata`), and gives its answer.
///
/// # Errors
///
/// What the hook refused (`{ "error": { "http_code", "message" } }`), or why it gave no answer, in GoTrue's words.
pub async fn call(context: &Context, settings: &Settings, hook: &Hook, about: Map<String, Value>) -> Result<Value> {
    // On the heap : most steps of Auth call no hook, and hold no place for one.
    crate::boxed(called(context, settings, hook, about)).await
}

async fn called(context: &Context, settings: &Settings, hook: &Hook, about: Map<String, Value>) -> Result<Value> {
    let mut sent = Map::new();
    sent.insert(
        "metadata".to_owned(),
        json!({
            "uuid": uuid::Uuid::new_v4().to_string(),
            "time": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Nanos, true),
            "name": hook.name.said(),
            "ip_address": settings.asked_from,
        }),
    );
    sent.extend(about);
    let body = Value::Object(sent).to_string();
    let answer = match &hook.target {
        Target::Function { schema, name } => in_database(context, hook, schema, name, body).await?,
        Target::Url(url) => over_http(context, hook, url, &body).await?,
    };
    match refusal(&answer) {
        Some(refused) => Err(refused),
        None => Ok(answer),
    }
}

/// The error a hook answered : its message, with its `http_code` (500 when it names none).
fn refusal(answer: &Value) -> Option<AuthError> {
    let error = answer.get("error")?;
    let message = error.get("message").and_then(Value::as_str).filter(|message| !message.is_empty())?;
    let status = error.get("http_code").and_then(Value::as_u64).and_then(|code| u16::try_from(code).ok()).unwrap_or(0);
    let code = if status == 0 { "unexpected_failure" } else { "unknown" };
    Some(AuthError { unnamed: true, ..AuthError::new(if status == 0 { 500 } else { status }, code, message) })
}

async fn in_database(context: &Context, hook: &Hook, schema: &str, name: &str, body: String) -> Result<Value> {
    let failed = |why: &dyn std::fmt::Display| {
        tracing::warn!(%why, hook = hook.name.setting(), uri = %hook.uri, "a hook of Auth failed");
        AuthError::unexpected(format!("Error running hook: {}", hook.name.said()))
    };
    let limit = format!("SELECT set_config('statement_timeout', '{FUNCTION_PATIENCE}', true)");
    let sql = format!("SELECT {}($1::jsonb)::text", am_supabase::ident::qualified(schema, name));
    let (body, limit) = ([Some(body)], limit.as_str());
    let steps: [(&str, &[Option<String>]); 2] = [(limit, &[]), (&sql, &body)];
    // Supabase calls these three in the transaction of the request : what one wrote goes with the request it refused.
    let rows = match hook.name {
        Name::SendEmail | Name::SendSms | Name::CustomAccessToken => context.sql_steps_if(&steps, agrees).await,
        _ => context.sql_steps(&steps).await,
    };
    match answer_of(&rows.map_err(|error| failed(&error))?) {
        None => Ok(json!({})),
        Some(text) => serde_json::from_str(&text).map_err(|error| failed(&error)),
    }
}

/// The answer of a function. One which gives nothing (`void`, `null`) agrees.
fn answer_of(rows: &crate::engine::postgres::Rows) -> Option<String> {
    rows.rows.first().and_then(|row| row.first().cloned().flatten()).filter(|text| !text.is_empty())
}

/// Whether the answer of a function refuses nothing.
fn agrees(rows: &crate::engine::postgres::Rows) -> bool {
    answer_of(rows).is_none_or(|text| serde_json::from_str(&text).is_ok_and(|answer| refusal(&answer).is_none()))
}

/// What an answer of a URL says.
#[derive(Debug, PartialEq)]
enum Heard {
    /// The answer.
    Answer(Value),
    /// It asks to be called again (429 or 503 with `retry-after`) ; what is said when it does so too often.
    Again(AuthError),
    Refused(AuthError),
}

fn heard(status: u16, content_type: Option<&str>, again: bool, body: &[u8]) -> Heard {
    let refused = |message: String| Heard::Refused(AuthError::unexpected(message));
    match status {
        204 => Heard::Answer(json!({})),
        200 | 202 => {
            let wrong_type =
                |said: String| Heard::Refused(AuthError::new(400, "hook_payload_invalid_content_type", said));
            let Some(content_type) = content_type.filter(|found| !found.is_empty()) else {
                return wrong_type("Invalid Content-Type: Missing Content-Type header".to_owned());
            };
            let media = content_type.split(';').next().unwrap_or_default().trim();
            if !media.eq_ignore_ascii_case("application/json") {
                return wrong_type(format!("Invalid JSON response. Received content-type: {content_type}"));
            }
            match serde_json::from_slice(body) {
                Ok(answer) => Heard::Answer(answer),
                Err(_) => refused("Error unmarshaling JSON output.".to_owned()),
            }
        }
        429 | 503 => {
            let error = AuthError::unexpected("Service currently unavailable due to hook");
            if again { Heard::Again(error) } else { Heard::Refused(error) }
        }
        400 => refused("Invalid payload sent to hook".to_owned()),
        401 => refused("Hook requires authorization token".to_owned()),
        other => refused(format!("Unexpected status code returned from hook: {other}")),
    }
}

/// The Edge Function of the project a URL names : on this machine, or at the project's own address.
#[must_use]
pub fn own_function(context: &Context, url: &str) -> Option<String> {
    webhooks::local_function(url).or_else(|| {
        let rest = url.strip_prefix(context.project.external_url.as_str())?.strip_prefix("/functions/v1/")?;
        (!rest.is_empty()).then(|| rest.to_owned())
    })
}

async fn over_http(context: &Context, hook: &Hook, url: &str, body: &str) -> Result<Value> {
    let own = own_function(context, url);
    if let Some(function) = &own {
        // The first call of a function starts it (and fetches its packages) : that is not the hook's time.
        let name = function.split(['/', '?']).next().unwrap_or_default();
        if let Err(why) = functions::ready(context, name).await {
            tracing::warn!(%why, function = name, "the function of a hook of Auth does not start");
        }
    }
    let tried = tokio::time::timeout(PATIENCE, tries(context, hook, url, own.as_deref(), body)).await;
    let answered = tried.unwrap_or_else(|_| {
        let limit = PATIENCE.as_secs_f64();
        Err(AuthError::new(
            422,
            "hook_timeout",
            format!("Failed to reach hook within maximum time of {limit:.6} seconds"),
        ))
    });
    if let Err(error) = &answered {
        tracing::warn!(why = %error.message, hook = hook.name.setting(), uri = %hook.uri, "a hook of Auth failed");
    }
    answered
}

async fn tries(context: &Context, hook: &Hook, url: &str, own: Option<&str>, body: &str) -> Result<Value> {
    let mut last = AuthError::new(422, "hook_timeout_after_retry", "Failed to reach hook after maximum retries");
    for at in 1..=TRIES {
        let id = uuid::Uuid::new_v4().to_string();
        let timestamp = chrono::Utc::now().timestamp();
        let headers = vec![
            ("content-type".to_owned(), "application/json".to_owned()),
            ("webhook-signature".to_owned(), signature(&hook.secrets, &id, timestamp, body)),
            ("webhook-timestamp".to_owned(), timestamp.to_string()),
            ("webhook-id".to_owned(), id),
            ("accept-encoding".to_owned(), "identity".to_owned()),
        ];
        let answered = match own {
            Some(function) => {
                let (path, query) = function.split_once('?').unwrap_or((function, ""));
                let asked = Asked {
                    method: "POST".to_owned(),
                    path: format!("/functions/v1/{path}"),
                    query: query.to_owned(),
                    headers,
                    body: bytes::Bytes::copy_from_slice(body.as_bytes()),
                    remote: std::net::IpAddr::from([127, 0, 0, 1]),
                };
                let reply = functions::handle(context, &asked, timestamp).await.whole().await;
                Ok((reply.status, reply.headers, reply.body.to_vec()))
            }
            None => {
                let asked = crate::fetch::Asked {
                    method: "POST".to_owned(),
                    url: url.to_owned(),
                    headers,
                    body: body.as_bytes().to_vec(),
                };
                crate::fetch::once(asked, PATIENCE, MOST)
                    .await
                    .map(|answered| (answered.status, answered.headers, answered.body))
                    .map_err(|error| error.to_string())
            }
        };
        match answered {
            Ok((status, headers, body)) => {
                let header =
                    |name: &str| headers.iter().find(|(found, _)| found == name).map(|(_, value)| value.as_str());
                let again = header("retry-after").is_some_and(|after| !after.is_empty());
                match heard(status, header("content-type"), again, &body) {
                    Heard::Answer(answer) => return Ok(answer),
                    Heard::Refused(error) => return Err(error),
                    Heard::Again(error) => last = error,
                }
            }
            Err(why) => {
                tracing::debug!(%why, at, "a hook of Auth was not reached");
                if at < TRIES {
                    tokio::time::sleep(PAUSE).await;
                }
            }
        }
    }
    Err(last)
}

/// A hook which decides, when it is on : its answer. One whose settings can not be read refuses the step.
async fn decided(
    context: &Context,
    settings: &Settings,
    name: Name,
    about: impl FnOnce() -> Map<String, Value>,
) -> Result<Option<Value>> {
    match settings.hooks.get(name) {
        Ok(None) => Ok(None),
        Ok(Some(hook)) => call(context, settings, hook, about()).await.map(Some),
        Err(why) => {
            tracing::error!(why, "a hook of Auth is on and can not be called : the step which needs it is refused");
            Err(AuthError::unexpected(format!("Error running hook: {}", name.said())))
        }
    }
}

/// `custom_access_token` : the claims of a token as the hook gives them back.
///
/// # Errors
///
/// What the hook refused, an answer without claims.
pub async fn claims(
    context: &Context,
    settings: &Settings,
    user_id: &str,
    claims: Map<String, Value>,
    method: &str,
) -> Result<Map<String, Value>> {
    let about = || {
        let mut about = Map::new();
        about.insert("user_id".to_owned(), json!(user_id));
        about.insert("claims".to_owned(), Value::Object(claims.clone()));
        about.insert("authentication_method".to_owned(), json!(method));
        about
    };
    match decided(context, settings, Name::CustomAccessToken, about).await? {
        None => Ok(claims),
        Some(answer) => match answer.get("claims") {
            Some(Value::Object(changed)) => {
                let wrong = wrong_claims(changed);
                if !wrong.is_empty() {
                    tracing::warn!(
                        wrong = wrong.join(", "),
                        "the custom_access_token hook gave claims Supabase refuses a token with"
                    );
                }
                // (A map of Go again : its names come in order.)
                let mut changed = changed.clone();
                changed.sort_keys();
                changed.values_mut().for_each(Value::sort_all_objects);
                Ok(changed)
            }
            _ => Err(AuthError { unnamed: true, ..AuthError::unexpected("output claims field is missing") }),
        },
    }
}

/// What Supabase finds wrong with the claims of a hook, in its words : there it is the end of the sign-in. Here the token is made
/// all the same, as it always was : a project whose hook leaves out what it never reads (`phone`) goes on, and its log says so.
fn wrong_claims(claims: &Map<String, Value>) -> Vec<String> {
    const NEEDED: [&str; 10] =
        ["aud", "exp", "iat", "sub", "email", "phone", "role", "aal", "session_id", "is_anonymous"];
    let kind_of = |value: &Value| match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(number) if number.as_f64().is_some_and(|number| number.fract() == 0.0) => "integer",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    };
    let missing =
        NEEDED.iter().filter(|name| !claims.contains_key(**name)).map(|name| format!("(root): {name} is required"));
    let of_kind = claims.iter().filter_map(|(name, value)| {
        let expected = match name.as_str() {
            "aud" if value.is_array() => "array",
            "exp" | "iat" | "nbf" => "integer",
            "app_metadata" | "user_metadata" => "object",
            "amr" => "array",
            "aud" | "jti" | "iss" | "sub" | "email" | "phone" | "role" | "aal" | "session_id" | "client_id" => "string",
            _ => return None,
        };
        let given = kind_of(value);
        (given != expected).then(|| format!("{name}: Invalid type. Expected: {expected}, given: {given}"))
    });
    missing.chain(of_kind).collect()
}

/// `before_user_created` : somebody is about to become a user. `user` is what is known of them.
///
/// # Errors
///
/// What the hook refused them with.
pub async fn before_user(context: &Context, settings: &Settings, new: &super::users::NewUser) -> Result<()> {
    let about = || {
        let mut about = Map::new();
        about.insert(
            "user".to_owned(),
            json!({
                "id": new.id.clone().unwrap_or_default(),
                "aud": "authenticated",
                "role": "",
                "email": new.email.clone().unwrap_or_default(),
                "phone": new.phone.clone().unwrap_or_default(),
                "app_metadata": new.app_metadata,
                "user_metadata": new.given.as_ref().unwrap_or(&new.user_metadata),
                "identities": [],
                "created_at": "0001-01-01T00:00:00Z",
                "updated_at": "0001-01-01T00:00:00Z",
                "is_anonymous": new.anonymous,
            }),
        );
        about
    };
    decided(context, settings, Name::BeforeUserCreated, about).await.map(|_| ())
}

/// `after_user_created` : somebody became a user. They stay, whatever it answers ; a request which made them is told that
/// it failed.
///
/// # Errors
///
/// What the hook refused, or why it gave no answer.
pub async fn after_user(context: &Context, settings: &Settings, id: &str) -> Result<()> {
    if matches!(settings.hooks.get(Name::AfterUserCreated), Ok(None)) {
        return Ok(());
    }
    let Some(user) = super::users::raw_user(context, id).await? else { return Ok(()) };
    let mut about = Map::new();
    about.insert("user".to_owned(), super::users::present(&user, true));
    decided(context, settings, Name::AfterUserCreated, || about).await.map(|_| ())
}

/// What a hook decided of a try (`password_verification_attempt`, `mfa_verification_attempt`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejected {
    /// What the person is told.
    pub message: String,
    /// The sessions of the user end too.
    pub log_out: bool,
}

/// Whether a hook lets a try of a user count : `None` when it does.
///
/// # Errors
///
/// Why the hook gave no answer.
pub async fn attempt(
    context: &Context,
    settings: &Settings,
    name: Name,
    about: impl FnOnce() -> Map<String, Value>,
) -> Result<Option<Rejected>> {
    let Some(answer) = decided(context, settings, name, about).await? else { return Ok(None) };
    if answer.get("decision").and_then(Value::as_str) != Some("reject") {
        return Ok(None);
    }
    let default = if name == Name::MfaVerification {
        "Further MFA verification attempts will be rejected."
    } else {
        "Further password verification attempts will be rejected."
    };
    let message = answer.get("message").and_then(Value::as_str).filter(|message| !message.is_empty());
    Ok(Some(Rejected {
        message: message.unwrap_or(default).to_owned(),
        log_out: answer.get("should_logout_user").and_then(Value::as_bool).unwrap_or(false),
    }))
}

#[cfg(test)]
#[path = "hooks_tests.rs"]
mod tests;
