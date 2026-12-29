//! The codes Auth sends by SMS. The engine calls no SMS provider itself : the `send_sms` hook of the project does
//! ([`super::hooks`]), with the provider the project chose.
//!
//! On a developer's machine nothing has to be set up : every SMS is kept by the catcher, beside the mails ([`super::mail`]),
//! so any number signs in, with no provider and no list of test numbers. A project which is reached from the Internet has
//! nobody to read the catcher : without a hook a code is refused there, as GoTrue refuses one without a provider.
//!
//! `[sms] sending` says it otherwise : `catcher` (kept, wherever the project runs, even when a hook is set) or `hook`.

use am_supabase::config::Project;
use am_supabase::go_template::Kind;
use serde_json::{Map, Value, json};

use super::hooks::{self, Name};
use super::mail::{Mail, random_id, render};
use super::{AuthError, Result, Settings};
use crate::supabase::Context;

/// How the SMS of Auth go out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sending {
    /// Kept by the catcher only : development.
    Catcher,
    /// By the `send_sms` hook.
    Hook,
    /// Nowhere : the project is reached from the Internet, and nothing says how.
    Nowhere,
}

impl Sending {
    /// How a project says it : `[sms] sending`, else its hook, else the catcher on a developer's machine.
    #[must_use]
    pub fn of(project: &Project) -> Self {
        let hooked = project.flag("auth.hook.send_sms.enabled").unwrap_or(false);
        match project.text("sms.sending") {
            Some("catcher") => Self::Catcher,
            Some("hook") => Self::Hook,
            _ if hooked => Self::Hook,
            _ if project.is_local() => Self::Catcher,
            _ => Self::Nowhere,
        }
    }

    /// Its name in the settings and the panel.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Catcher => "catcher",
            Self::Hook => "hook",
            Self::Nowhere => "none",
        }
    }
}

/// What to do about SMS which go nowhere : in the log, the panel and the report of an import.
pub const SET_A_HOOK: &str = "set your own SMS provider with the send_sms hook : [auth.hook.send_sms] of config.toml \
     (https://docs.apimaker.dev/v4/docs/supabase/mail.html)";

/// Sends a code to a phone number, the way the project says. `user` is GoTrue's JSON of the user it is for. Gives the
/// id of the message, when it has one (the catcher's : the message can be read by it).
///
/// # Errors
///
/// What the hook refused ; that there is nothing to send it with.
pub async fn send(
    context: &Context,
    settings: &Settings,
    user: &Value,
    phone: &str,
    code: &str,
) -> Result<Option<String>> {
    send_as(context, settings, user, phone, code, (&settings.sms_template, None)).await
}

/// Sends the code of a second factor (`[auth.mfa.phone]`) : its own text, and the hook is told that it is one
/// (`sms_type: "mfa"`).
///
/// # Errors
///
/// That it could not be sent. (What the hook said of it is in the log, as with GoTrue.)
pub(super) async fn send_second_factor(
    context: &Context,
    settings: &Settings,
    user: &Value,
    phone: &str,
    code: &str,
) -> Result<()> {
    let sent = send_as(context, settings, user, phone, code, (&settings.phone_factor.template, Some("mfa"))).await;
    sent.map(|_| ()).map_err(|error| {
        tracing::warn!(why = %error.message, "the code of a second factor was not sent");
        let nobody = error.message == NOBODY;
        AuthError::unexpected(if nobody { "Failed to get SMS provider" } else { "error invoking hook" })
    })
}

/// What a code is answered when nothing sends it.
const NOBODY: &str = "Unable to get SMS provider";

async fn send_as(
    context: &Context,
    settings: &Settings,
    user: &Value,
    phone: &str,
    code: &str,
    (template, kind): (&str, Option<&str>),
) -> Result<Option<String>> {
    let mut values = Map::new();
    values.insert("Code".to_owned(), json!(code));
    let text = render(Kind::Text, template, "Your code is {{ .Code }}", &values);
    let hook = match Sending::of(&context.project) {
        Sending::Catcher => return Ok(Some(keep(context, phone, text))),
        Sending::Nowhere => {
            tracing::error!("an SMS of Auth went nowhere : {SET_A_HOOK}");
            return Err(AuthError::unexpected(NOBODY));
        }
        Sending::Hook => match settings.hooks.get(Name::SendSms) {
            Ok(Some(hook)) => hook,
            // A hook which can not be called (its secret is not on this machine) : kept, on a developer's machine.
            refused if settings.local => {
                tracing::warn!(
                    why = refused.err(),
                    "the send_sms hook can not be called : the SMS is kept by the catcher"
                );
                return Ok(Some(keep(context, phone, text)));
            }
            refused => {
                let why = refused.err().unwrap_or("[auth.hook.send_sms] is not enabled.");
                tracing::error!(why, "an SMS of Auth went nowhere");
                return Err(AuthError::unexpected(NOBODY));
            }
        },
    };
    let mut about = Map::new();
    about.insert("user".to_owned(), user.clone());
    // `text` is more than GoTrue tells : the text of the settings, ready to be sent.
    let mut sms = json!({ "otp": code, "phone": phone, "text": text });
    if let Some(kind) = kind {
        sms["sms_type"] = json!(kind);
    }
    about.insert("sms".to_owned(), sms);
    hooks::call(context, settings, hook, about).await?;
    // On a developer's machine the catcher shows what went out, too.
    if settings.local {
        keep(context, phone, text);
    }
    Ok(None)
}

/// Keeps an SMS in the catcher : its id.
fn keep(context: &Context, phone: &str, text: String) -> String {
    let id = random_id();
    context.mailbox.keep(Mail::sms(id.clone(), phone, text));
    tracing::info!(
        "auth : an SMS for +{phone} is in the catcher : http://127.0.0.1:{}/api/v1/message/{id} (and the page Mail and SMS of the panel)",
        context.project.mail_port
    );
    id
}
