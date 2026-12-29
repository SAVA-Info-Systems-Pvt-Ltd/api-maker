//! The page Mail and SMS of the Supabase section : how the mails and SMS of Auth go out (the project's own provider, a
//! hook ; else the catcher keeps them), a test of each ; what the catcher keeps (Mailpit), the newest first ; one mail
//! whole ; mails taken away.

use bson::Document;
use serde_json::{Value, json};

use crate::error::Thrown;
use crate::supabase::Context;
use crate::supabase::auth::mail::{self, Sending};
use crate::supabase::auth::{Settings, hooks, sms};

/// The most mails the page lists.
const MOST_LISTED: usize = 200;

fn summary(found: &mail::Mail) -> Value {
    json!({
        "id": found.id,
        "from": { "name": found.from.0, "address": found.from.1 },
        "to": found.to,
        "subject": found.subject,
        "created": found.created,
        "snippet": found.text.chars().take(160).collect::<String>(),
        "sms": found.sms,
    })
}

/// How the project's own provider sends them, when one does : its hook, and why it can not be called when it can not.
fn hook_of(context: &Context, name: hooks::Name) -> Value {
    match hooks::Hooks::of(&context.project).get(name) {
        Ok(None) => Value::Null,
        Ok(Some(hook)) => json!({ "uri": hook.uri, "problem": null }),
        Err(why) => {
            let uri = context.project.text(&format!("auth.hook.{}.uri", name.setting()));
            json!({ "uri": uri, "problem": why })
        }
    }
}

/// How the SMS of Auth go out : by the hook, kept by the catcher, nowhere ; whether people sign in by phone at all.
fn sms_state(context: &Context) -> Value {
    let settings = Settings::of(context);
    json!({
        "sending": sms::Sending::of(&context.project).name(),
        "hook": hook_of(context, hooks::Name::SendSms),
        "phoneSignIn": settings.phone(),
        "provider": settings.sms_provider,
    })
}

/// What the page shows : how mails and SMS go out, the catcher, and its mails, the newest first.
#[must_use]
pub fn state(context: &Context) -> Value {
    let mails = context.mailbox.newest_first();
    json!({
        "sending": Sending::of(&context.project).name(),
        "hook": hook_of(context, hooks::Name::SendEmail),
        "sms": sms_state(context),
        "local": context.project.is_local(),
        "keepCopy": mail::keeps_copy(&context.project),
        "catcher": { "url": format!("http://127.0.0.1:{}", context.project.mail_port), "total": mails.len() },
        "mails": mails.iter().take(MOST_LISTED).map(summary).collect::<Vec<_>>(),
    })
}

fn text_of<'a>(body: &'a Document, name: &str) -> &'a str {
    body.get_str(name).map(str::trim).unwrap_or_default()
}

fn plausible_email(email: &str) -> bool {
    let Some((name, domain)) = email.split_once('@') else { return false };
    !name.is_empty() && domain.contains('.') && !email.contains([' ', '<', '>', '"', '\r', '\n'])
}

/// The code of a test message : it signs nobody in.
const TEST_CODE: &str = "123456";

/// What came of a test message which went through the code of Auth : the hook is called as for a real one.
fn tested(outcome: crate::supabase::auth::Result<()>, done: &str) -> Value {
    match outcome {
        Ok(()) => json!({ "success": true, "message": done, "transcript": [] }),
        Err(refused) => json!({ "success": false, "message": refused.message, "transcript": [] }),
    }
}

/// The person of a test message, as a hook is told of them.
fn test_user(email: &str, phone: &str) -> Value {
    json!({
        "id": uuid::Uuid::nil().to_string(), "aud": "authenticated", "role": "authenticated", "email": email, "phone": phone,
        "app_metadata": {}, "user_metadata": {}, "identities": [], "is_anonymous": false,
    })
}

/// Sends a test SMS the way SMS go out now.
async fn test_sms(context: &Context, phone: &str) -> Result<Value, Thrown> {
    let number = crate::supabase::auth::users::phone_of(phone)
        .ok_or_else(|| Thrown::bad_request("Give a phone number with its country : +15550001111."))?;
    let settings = Settings::of(context);
    let sent = sms::send(context, &settings, &test_user("", &number), &number, TEST_CODE).await;
    let done = match sms::Sending::of(&context.project) {
        sms::Sending::Hook if sent.as_ref().is_ok_and(Option::is_none) => "Your SMS provider took it.",
        _ => "The catcher kept it : it is in the list.",
    };
    Ok(tested(sent.map(|_| ()), done))
}

/// Sends a test mail (`to`) or a test SMS (`phone`) the way they go out now : what the server said, step by step.
///
/// # Errors
///
/// An address which is no email, a number which is none.
pub async fn test(context: &Context, body: &Document) -> Result<Value, Thrown> {
    let phone = text_of(body, "phone");
    if !phone.is_empty() {
        return test_sms(context, phone).await;
    }
    let to = text_of(body, "to");
    if !plausible_email(to) {
        return Err(Thrown::bad_request("Give the address the test mail goes to."));
    }
    let auth = Settings::of(context);
    let (user, hash) = (test_user(to, ""), crate::supabase::auth::users::token_hash(to, TEST_CODE));
    let letter = mail::Letter {
        kind: mail::Kind::MagicLink,
        user: &user,
        code: (TEST_CODE, hash.as_str()),
        current: None,
        redirect: &auth.site_url,
        change: mail::Change::default(),
    };
    let done = match Sending::of(&context.project) {
        Sending::Hook if auth.hooks.get(hooks::Name::SendEmail).is_ok_and(|hook| hook.is_some()) => {
            "Your mail provider took it."
        }
        _ => "The mail catcher kept it : it is in the list.",
    };
    Ok(tested(mail::send(context, &auth, &letter).await, done))
}

/// One mail whole.
///
/// # Errors
///
/// A mail the catcher does not keep (any more).
pub fn message(context: &Context, body: &Document) -> Result<Value, Thrown> {
    let id = text_of(body, "id");
    let found = context
        .mailbox
        .newest_first()
        .into_iter()
        .find(|found| found.id == id)
        .ok_or_else(|| Thrown::not_found("This mail is not kept any more."))?;
    let mut shown = summary(&found);
    shown["html"] = json!(found.html);
    shown["text"] = json!(found.text);
    Ok(shown)
}

/// Takes mails away : the ones of `ids`, or every one.
#[must_use]
pub fn clear(context: &Context, body: &Document) -> Value {
    let ids: Option<Vec<String>> =
        body.get_array("ids").ok().map(|ids| ids.iter().filter_map(|id| id.as_str().map(str::to_owned)).collect());
    context.mailbox.remove(ids.as_deref());
    json!({ "total": context.mailbox.newest_first().len() })
}

#[cfg(test)]
#[path = "mail_tests.rs"]
mod tests;
