//! The mails of Auth : GoTrue's templates (the project's own, `[auth.email.template.<kind>]`, else GoTrue's), and
//! the mail catcher which keeps them in development, as Supabase's local Mailpit does. The catcher answers Mailpit's
//! HTTP API (`/api/v1/messages`, `/api/v1/message/{id}`, `/api/v1/search`) on the mail port of the project, so the
//! tools and tests written for Supabase's local mail read it unchanged. The codes sent by SMS are kept there too, with
//! the tag `sms` ([`super::sms`]).
//!
//! How a mail goes out ([`Sending`]) : by the project's own provider, with the `send_email` hook ([`super::hooks`]), a
//! function the project has (`npx api-maker hook new send-email`, for an SMTP server too). Without one it is kept by the
//! catcher on a developer's machine, and refused by a project which is reached from the Internet, where nobody reads the
//! catcher. `[mail] sending = "catcher"` keeps every mail, wherever the project runs. A mail which does not go out fails the
//! request, as GoTrue's does (`Error sending confirmation email`).

use std::collections::VecDeque;

use parking_lot::Mutex;
use serde_json::{Map, Value, json};

use super::Settings;
use super::hooks::{self, Name};
use super::users::field;
use crate::supabase::{Asked, Context, Reply};

/// The most mails the catcher keeps : the oldest go first.
const MOST: usize = 1000;

/// What a mail is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The confirmation of a sign-up.
    Confirmation,
    /// An invite.
    Invite,
    /// A magic link.
    MagicLink,
    /// A recovery of the password.
    Recovery,
    /// A change of email.
    EmailChange,
    /// A code to sign in again.
    Reauthentication,
}

impl Kind {
    /// The name of its template in the settings.
    const fn name(self) -> &'static str {
        match self {
            Self::Confirmation => "confirmation",
            Self::Invite => "invite",
            Self::MagicLink => "magic_link",
            Self::Recovery => "recovery",
            Self::EmailChange => "email_change",
            Self::Reauthentication => "reauthentication",
        }
    }

    /// How GoTrue names it when it could not be sent (`Error sending … email`).
    const fn words(self) -> &'static str {
        match self {
            Self::Confirmation => "confirmation",
            Self::Invite => "invite",
            Self::MagicLink => "magic link",
            Self::Recovery => "recovery",
            Self::EmailChange => "email change",
            Self::Reauthentication => "reauthentication",
        }
    }

    /// The `type` of its link.
    const fn link_type(self) -> &'static str {
        match self {
            Self::Confirmation => "signup",
            Self::Invite => "invite",
            Self::MagicLink => "magiclink",
            Self::Recovery => "recovery",
            Self::EmailChange => "email_change",
            Self::Reauthentication => "reauthentication",
        }
    }

    /// GoTrue's subject and body when the project has no template of its own (2.199), and the code beside the link : it
    /// signs in as the link does.
    const fn default_template(self) -> (&'static str, &'static str) {
        match self {
            Self::Confirmation => (
                "Confirm your email address",
                "<h2>Confirm your email address</h2>\n\n<p>Follow the link below to confirm this email address and finish signing up.</p>\n<p><a href=\"{{ .ConfirmationURL }}\">Confirm email address</a></p>\n<p>Or enter this code: {{ .Token }}</p>\n",
            ),
            Self::Invite => (
                "You've been invited",
                "<h2>You've been invited</h2>\n\n<p>You've been invited to create an account. Follow the link below to accept.</p>\n<p><a href=\"{{ .ConfirmationURL }}\">Accept invitation</a></p>\n<p>Or enter this code: {{ .Token }}</p>\n",
            ),
            Self::MagicLink => (
                "Your sign-in link",
                "<h2>Your sign-in link</h2>\n\n<p>Follow the link below to sign in. This link expires shortly and can only be used once.</p>\n<p><a href=\"{{ .ConfirmationURL }}\">Sign in</a></p>\n<p>Or enter this code: {{ .Token }}</p>\n",
            ),
            Self::Recovery => (
                "Reset your password",
                "<h2>Reset your password</h2>\n\n<p>We received a request to reset your password. Follow the link below to choose a new one.</p>\n<p><a href=\"{{ .ConfirmationURL }}\">Reset password</a></p>\n<p>Or enter this code: {{ .Token }}</p>\n<p>If you didn't request this, you can safely ignore this email.</p>\n",
            ),
            Self::EmailChange => (
                "Confirm your new email address",
                "<h2>Confirm your new email address</h2>\n\n<p>Follow the link below to confirm {{ .NewEmail }} as your new email address.</p>\n<p><a href=\"{{ .ConfirmationURL }}\">Confirm new email address</a></p>\n<p>Or enter this code: {{ .Token }}</p>\n<p>If you didn't request this change, you can safely ignore this email.</p>\n",
            ),
            Self::Reauthentication => (
                "{{ .Token }} is your verification code",
                "<h2>Your verification code</h2>\n\n<p>Use the code below to verify your identity. It expires shortly.</p>\n<p>{{ .Token }}</p>\n",
            ),
        }
    }
}

/// A mail the catcher keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mail {
    /// Its id.
    pub id: String,
    /// Who it is from : (name, address).
    pub from: (String, String),
    /// Who it is to.
    pub to: Vec<String>,
    /// Its subject.
    pub subject: String,
    /// Its HTML.
    pub html: String,
    /// Its text.
    pub text: String,
    /// When it came, as RFC 3339.
    pub created: String,
    /// It is an SMS.
    pub sms: bool,
}

impl Mail {
    /// A mail which comes now.
    #[must_use]
    pub fn now(from: (String, String), to: &str, subject: String, html: String) -> Self {
        Self {
            id: random_id(),
            from,
            to: vec![to.to_owned()],
            subject,
            text: text_of(&html),
            html,
            created: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            sms: false,
        }
    }

    /// An SMS which comes now, as the catcher keeps it among the mails : to the number, its text.
    #[must_use]
    pub fn sms(id: String, phone: &str, text: String) -> Self {
        Self {
            id,
            from: ("SMS".to_owned(), String::new()),
            to: vec![format!("+{phone}")],
            subject: format!("SMS to +{phone}"),
            html: String::new(),
            text,
            created: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            sms: true,
        }
    }
}

/// How the mails of Auth go out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sending {
    /// Kept by the mail catcher only : development.
    Catcher,
    /// By the project's own provider : the `send_email` hook.
    Hook,
    /// Nowhere : the project is reached from the Internet, and nothing says how.
    Nowhere,
}

/// What to do about mails which go nowhere : in the log, the panel and the report of an import.
pub const SET_A_PROVIDER: &str = "set your own provider with the send_email hook : npx api-maker hook new send-email \
     (https://docs.apimaker.dev/v4/docs/supabase/mail.html)";

impl Sending {
    /// How a project says it : `[mail] sending`, else its hook, else the catcher on a developer's machine.
    #[must_use]
    pub fn of(project: &am_supabase::config::Project) -> Self {
        let hooked = project.flag("auth.hook.send_email.enabled").unwrap_or(false);
        match project.text("mail.sending") {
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

/// Whether the catcher keeps a copy of what goes out : `[mail] keep_copy`, on a developer's machine unless said.
#[must_use]
pub fn keeps_copy(project: &am_supabase::config::Project) -> bool {
    project.flag("mail.keep_copy").unwrap_or_else(|| project.is_local())
}

/// The mails Auth would have sent, kept in development.
#[derive(Debug, Default)]
pub struct Mailbox {
    mails: Mutex<VecDeque<Mail>>,
}

impl Mailbox {
    /// Keeps a mail.
    pub fn keep(&self, mail: Mail) {
        let mut mails = self.mails.lock();
        if mails.len() >= MOST {
            mails.pop_front();
        }
        mails.push_back(mail);
    }

    /// The mails, the newest first.
    #[must_use]
    pub fn newest_first(&self) -> Vec<Mail> {
        self.mails.lock().iter().rev().cloned().collect()
    }

    /// Takes mails away : the ones of these ids, or every one.
    pub fn remove(&self, ids: Option<&[String]>) {
        let mut mails = self.mails.lock();
        match ids {
            Some(ids) => mails.retain(|mail| !ids.contains(&mail.id)),
            None => mails.clear(),
        }
    }
}

/// What a template is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Written {
    /// A page of HTML : what goes into it is a text there, whatever it holds. A name somebody signed up with is no link in
    /// a mail of the app.
    Html,
    /// A line of text : a subject, an SMS.
    Text,
}

/// A text as HTML shows it, as Go's templates write it.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&#34;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

/// Fills a template : `{{ .Token }}`, `{{ .TokenHash }}`, `{{ .ConfirmationURL }}`, `{{ .SiteURL }}`, `{{ .Email }}`,
/// `{{ .NewEmail }}`, `{{ .RedirectTo }}`, `{{ .Data.<key> }}`, spaces inside the braces as they come.
#[must_use]
pub fn render(written: Written, template: &str, values: &[(&str, &str)], data: &Map<String, Value>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find("{{") {
        out.push_str(&rest[..open]);
        let after = &rest[open + 2..];
        let Some(close) = after.find("}}") else {
            out.push_str(&rest[open..]);
            return out;
        };
        let inside = after[..close].trim().trim_start_matches('-').trim_end_matches('-').trim();
        let replaced = inside.strip_prefix('.').and_then(|name| {
            if let Some(key) = name.strip_prefix("Data.") {
                return Some(match data.get(key) {
                    Some(Value::String(text)) => text.clone(),
                    Some(Value::Null) | None => String::new(),
                    Some(other) => other.to_string(),
                });
            }
            values.iter().find(|(found, _)| *found == name).map(|(_, value)| (*value).to_owned())
        });
        match replaced {
            Some(value) if written == Written::Html => out.push_str(&escaped(&value)),
            Some(value) => out.extend(value.chars().filter(|letter| !letter.is_control())),
            None => {
                out.push_str("{{");
                out.push_str(&after[..close]);
                out.push_str("}}");
            }
        }
        rest = &after[close + 2..];
    }
    out.push_str(rest);
    out
}

/// The address a tag of a link gives.
fn address_of_link(tag: &str) -> Option<&str> {
    let after = tag.split_once("href=")?.1;
    let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    after[1..].split_once(quote).map(|(address, _)| address).filter(|address| !address.is_empty())
}

/// The text of a mail of HTML : its tags gone, its entities read, its lines kept, the address of each link after its
/// words (`Sign in ( https://… )`).
#[must_use]
pub fn text_of(html: &str) -> String {
    read(html, true)
}

/// The text of HTML, `links` : with the addresses of its links.
fn read(html: &str, links: bool) -> String {
    let mut text = String::with_capacity(html.len());
    // The address of the link which is open, and where its words begin.
    let mut link: Option<(&str, usize)> = None;
    let mut rest = html;
    while let Some((before, after)) = rest.split_once('<') {
        text.push_str(before);
        let (tag, next) = after.split_once('>').unwrap_or((after, ""));
        rest = next;
        match tag.split_whitespace().next().unwrap_or_default().to_ascii_lowercase().as_str() {
            "a" if links => link = address_of_link(tag).map(|address| (address, text.len())),
            "/a" => {
                if let Some((address, words)) = link.take()
                    && text[words..].trim() != address
                {
                    text.push_str(&format!(" ( {address} )"));
                }
            }
            _ => {}
        }
    }
    text.push_str(rest);
    [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#34;", "\""), ("&#39;", "'"), ("&amp;", "&")]
        .iter()
        .fold(text, |text, (entity, letter)| text.replace(entity, letter))
        .trim()
        .to_owned()
}

/// The subject and body of a kind of mail for the project.
fn template_of(context: &Context, kind: Kind) -> (String, String) {
    let (default_subject, default_body) = kind.default_template();
    let base = format!("auth.email.template.{}", kind.name());
    let subject = context.project.text(&format!("{base}.subject")).unwrap_or(default_subject).to_owned();
    let body = context
        .project
        .text(&format!("{base}.content_path"))
        .and_then(|path| {
            // A path of the settings of Supabase is one of the folder of the app.
            let app = context.folder.parent().unwrap_or(&context.folder);
            let path = std::path::Path::new(path);
            let full = if path.is_absolute() { path.to_path_buf() } else { app.join(path) };
            std::fs::read_to_string(full).ok()
        })
        .unwrap_or_else(|| default_body.to_owned());
    (subject, body)
}

/// The link of a mail : `<issuer>/verify?token=<hash>&type=<type>&redirect_to=<redirect>`.
#[must_use]
pub fn link(settings: &Settings, kind: Kind, hash: &str, redirect: &str) -> String {
    format!("{}/verify?token={hash}&type={}&redirect_to={redirect}", settings.issuer, kind.link_type())
}

/// A mail of Auth : what it is for, the user, the codes it carries.
#[derive(Debug, Clone, Copy)]
pub struct Letter<'a> {
    /// What it is for.
    pub kind: Kind,
    /// The user, as GoTrue's JSON of them before this mail ([`super::users::present`]). A change of email has the new
    /// address in it (`new_email`).
    pub user: &'a Value,
    /// The code, and its hash (the one of the link).
    pub code: (&'a str, &'a str),
    /// For a change of email which the old address confirms too : its code and its hash.
    pub current: Option<(&'a str, &'a str)>,
    /// Where its link leads after Auth.
    pub redirect: &'a str,
}

impl Letter<'_> {
    /// What the `send_email` hook is told of it, besides who calls : the user, and the codes as GoTrue names them. For a
    /// change of email which both addresses confirm, `token` and `token_hash_new` are the ones of the old address,
    /// `token_new` and `token_hash` the ones of the new one (GoTrue's names, kept for compatibility there). One thing
    /// more than GoTrue tells : `mails`, the mails themselves from the templates of the project, so a hook which hands
    /// them to a provider needs no template of its own.
    fn about(&self, context: &Context, settings: &Settings) -> Map<String, Value> {
        let (code, hash) = self.code;
        let (token, token_new, token_hash_new) = match self.current {
            Some((current_code, current_hash)) => (current_code, code, current_hash),
            None => (code, "", ""),
        };
        let mails = self.written(context, settings).into_iter();
        let mails = mails.map(|(to, subject, html)| json!({ "to": to, "subject": subject, "html": html }));
        let mut about = Map::new();
        about.insert("user".to_owned(), self.user.clone());
        about.insert(
            "email_data".to_owned(),
            json!({
                "token": token,
                "token_hash": hash,
                "redirect_to": self.redirect,
                "email_action_type": self.kind.link_type(),
                "site_url": settings.issuer,
                "token_new": token_new,
                "token_hash_new": token_hash_new,
                "old_email": "",
                "old_phone": "",
                "provider": "",
                "factor_type": "",
                "mails": mails.collect::<Vec<_>>(),
            }),
        );
        about
    }

    /// The mails themselves, from the templates of the project : who each one is to, its subject, its HTML. A change of
    /// email which both addresses confirm is two mails.
    fn written(&self, context: &Context, settings: &Settings) -> Vec<(String, String, String)> {
        let (subject, body) = template_of(context, self.kind);
        let email = field(self.user, "email").unwrap_or_default();
        let new_email = field(self.user, "new_email").unwrap_or_default();
        let no_data = Map::new();
        let data = self.user.get("user_metadata").and_then(Value::as_object).unwrap_or(&no_data);
        let to = if self.kind == Kind::EmailChange { new_email } else { email };
        std::iter::once((to, self.code))
            .chain(self.current.map(|current| (email, current)))
            .map(|(to, (code, hash))| {
                let confirmation = link(settings, self.kind, hash, self.redirect);
                let values = [
                    ("Token", code),
                    ("TokenHash", hash),
                    ("ConfirmationURL", confirmation.as_str()),
                    ("SiteURL", settings.site_url.as_str()),
                    ("Email", email),
                    ("NewEmail", new_email),
                    ("SendingTo", to),
                    ("RedirectTo", self.redirect),
                ];
                (
                    to.to_owned(),
                    render(Written::Text, &subject, &values, data),
                    render(Written::Html, &body, &values, data),
                )
            })
            .collect()
    }
}

/// Sends a mail of Auth, the way the project's settings say : by its hook, or kept by the catcher.
///
/// # Errors
///
/// What the hook refused ; GoTrue's words for a mail which did not go out (`Error sending confirmation email`), why in
/// the log.
pub async fn send(context: &Context, settings: &Settings, letter: &Letter<'_>) -> super::Result<()> {
    let failed = |why: &str| {
        tracing::error!(kind = letter.kind.name(), why, "a mail of Auth did not go out");
        super::AuthError::unexpected(format!("Error sending {} email", letter.kind.words()))
    };
    match Sending::of(&context.project) {
        Sending::Catcher => {}
        Sending::Nowhere => return Err(failed(SET_A_PROVIDER)),
        Sending::Hook => match settings.hooks.get(Name::SendEmail) {
            Ok(Some(hook)) => {
                hooks::call(context, settings, hook, letter.about(context, settings)).await?;
                if !keeps_copy(&context.project) {
                    return Ok(());
                }
            }
            // A hook which can not be called (its secret is not on this machine) : kept, on a developer's machine.
            refused if settings.local => {
                let why = refused.err();
                tracing::warn!(why, "the send_email hook can not be called : the mail is kept by the catcher");
            }
            refused => return Err(failed(refused.err().unwrap_or("[auth.hook.send_email] is not enabled."))),
        },
    }
    for (to, subject, html) in letter.written(context, settings) {
        context.mailbox.keep(Mail::now(settings.mail_from.clone(), &to, subject, html));
    }
    Ok(())
}

/// An id as Mailpit gives them (22 letters and digits).
pub(crate) fn random_id() -> String {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut bytes = [0_u8; 22];
    let _ = getrandom::fill(&mut bytes);
    bytes.iter().map(|byte| char::from(LETTERS[usize::from(*byte) % LETTERS.len()])).collect()
}

fn address(name: &str, address: &str) -> Value {
    json!({ "Name": name, "Address": address })
}

/// The tags of a mail : `sms` for an SMS.
fn tags(mail: &Mail) -> &'static [&'static str] {
    if mail.sms { &["sms"] } else { &[] }
}

/// A mail in a list of Mailpit.
fn summary(mail: &Mail) -> Value {
    let snippet = if mail.html.is_empty() { mail.text.clone() } else { read(&mail.html, false) };
    json!({
        "ID": mail.id,
        "MessageID": format!("{}@mail.api-maker", mail.id),
        "Read": false,
        "From": address(&mail.from.0, &mail.from.1),
        "To": mail.to.iter().map(|to| address("", to)).collect::<Vec<_>>(),
        "Cc": [],
        "Bcc": [],
        "ReplyTo": [],
        "Subject": mail.subject,
        "Created": mail.created,
        "Username": "",
        "Tags": tags(mail),
        "Size": mail.html.len().max(mail.text.len()),
        "Attachments": 0,
        "Snippet": snippet.chars().take(250).collect::<String>(),
    })
}

/// A list of Mailpit.
fn listed(mails: &[Mail], total: usize) -> Value {
    json!({
        "total": total,
        "unread": mails.len(),
        "count": mails.len(),
        "messages_count": mails.len(),
        "messages_unread": mails.len(),
        "start": 0,
        "tags": if mails.iter().any(|mail| mail.sms) { json!(["sms"]) } else { json!([]) },
        "messages": mails.iter().map(summary).collect::<Vec<_>>(),
    })
}

/// Whether a mail matches a search of Mailpit : `to:"a@b"`, `from:…`, `subject:"…"`, `tag:sms`, or words of its text ; a
/// term after `!` or `-` is one it must not match.
fn matches(mail: &Mail, query: &str) -> bool {
    let mut rest = query.trim();
    while !rest.is_empty() {
        let (term, after) = next_term(rest);
        rest = after.trim_start();
        let lower = term.to_lowercase();
        let (lower, not) = match lower.strip_prefix(['!', '-']) {
            Some(rest) => (rest.to_owned(), true),
            None => (lower, false),
        };
        let found = if let Some(value) = lower.strip_prefix("to:") {
            mail.to.iter().any(|to| to.to_lowercase().contains(value))
        } else if let Some(value) = lower.strip_prefix("tag:") {
            tags(mail).contains(&value)
        } else if let Some(value) = lower.strip_prefix("from:") {
            mail.from.1.to_lowercase().contains(value)
        } else if let Some(value) = lower.strip_prefix("subject:") {
            mail.subject.to_lowercase().contains(value)
        } else {
            mail.subject.to_lowercase().contains(&lower) || mail.text.to_lowercase().contains(&lower)
        };
        if found == not {
            return false;
        }
    }
    true
}

/// The first term of a search, its quotes gone, and what follows it.
fn next_term(text: &str) -> (String, &str) {
    let mut term = String::new();
    let mut quoted = false;
    for (at, character) in text.char_indices() {
        match character {
            '"' => quoted = !quoted,
            ' ' if !quoted => return (term, &text[at..]),
            other => term.push(other),
        }
    }
    (term, "")
}

/// Answers Mailpit's HTTP API.
#[must_use]
pub fn mailpit(context: &Context, asked: &Asked) -> Reply {
    let path = asked.path.trim_end_matches('/');
    let mails = context.mailbox.newest_first();
    match (asked.method.as_str(), path) {
        ("GET", "/api/v1/messages") => Reply::json(200, &listed(&mails, mails.len())),
        ("DELETE", "/api/v1/messages") => {
            let ids: Option<Vec<String>> = serde_json::from_slice::<Value>(&asked.body)
                .ok()
                .and_then(|body| body.get("IDs").and_then(Value::as_array).cloned())
                .map(|ids| ids.iter().filter_map(Value::as_str).map(str::to_owned).collect())
                .filter(|ids: &Vec<String>| !ids.is_empty());
            context.mailbox.remove(ids.as_deref());
            Reply {
                status: 200,
                headers: vec![("content-type".to_owned(), "text/plain; charset=utf-8".to_owned())],
                body: bytes::Bytes::from_static(b"ok"),
            }
        }
        ("GET", "/api/v1/search") => {
            let query = am_supabase::rest::parse::pairs(&asked.query)
                .into_iter()
                .find(|(name, _)| name == "query")
                .map(|(_, value)| value)
                .unwrap_or_default();
            let found: Vec<Mail> = mails.iter().filter(|mail| matches(mail, &query)).cloned().collect();
            Reply::json(200, &listed(&found, mails.len()))
        }
        ("GET", other) if other.starts_with("/api/v1/message/") => {
            let id = other.trim_start_matches("/api/v1/message/");
            let found = if id == "latest" { mails.first() } else { mails.iter().find(|mail| mail.id == id) };
            match found {
                Some(mail) => Reply::json(
                    200,
                    &json!({
                        "ID": mail.id,
                        "MessageID": format!("{}@mail.api-maker", mail.id),
                        "From": address(&mail.from.0, &mail.from.1),
                        "To": mail.to.iter().map(|to| address("", to)).collect::<Vec<_>>(),
                        "Cc": [],
                        "Bcc": [],
                        "ReplyTo": [],
                        "ReturnPath": mail.from.1,
                        "Subject": mail.subject,
                        "ListUnsubscribe": { "Header": "", "Links": [], "Errors": "", "HeaderPost": "" },
                        "Date": mail.created,
                        "Tags": tags(mail),
                        "Username": "",
                        "Text": mail.text,
                        "HTML": mail.html,
                        "Size": mail.html.len().max(mail.text.len()),
                        "Inline": [],
                        "Attachments": [],
                    }),
                ),
                None => Reply {
                    status: 404,
                    headers: vec![("content-type".to_owned(), "text/plain; charset=utf-8".to_owned())],
                    body: bytes::Bytes::from_static(b"message not found"),
                },
            }
        }
        ("GET", "/api/v1/info") => {
            Reply::json(200, &json!({ "Version": "api-maker", "Messages": mails.len(), "Unread": mails.len() }))
        }
        _ => Reply {
            status: 404,
            headers: vec![("content-type".to_owned(), "text/plain; charset=utf-8".to_owned())],
            body: bytes::Bytes::from_static(b"404 page not found"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_are_filled_as_gotrue_fills_them() {
        let template = "<p>Hello {{ .Email }},</p><p>code <strong>{{ .Token }}</strong> {{.SiteURL}} {{ .Data.username }} {{ .Unknown }}</p>";
        let mut data = Map::new();
        data.insert("username".to_owned(), json!("frank"));
        let values = [("Email", "f@x.io"), ("Token", "123456"), ("SiteURL", "http://localhost:3000")];
        let filled = render(Written::Html, template, &values, &data);
        assert_eq!(
            filled,
            "<p>Hello f@x.io,</p><p>code <strong>123456</strong> http://localhost:3000 frank {{ .Unknown }}</p>"
        );
        assert_eq!(text_of("<h2>Hi</h2>\n<p>a &amp; b</p>"), "Hi\na & b");
        assert_eq!(
            text_of(
                "<p><a class='b' href=\"https://a.b/c?d=1&amp;e=2\">Sign in</a> or <a href='https://a.b'>https://a.b</a></p>"
            ),
            "Sign in ( https://a.b/c?d=1&e=2 ) or https://a.b"
        );
        assert_eq!(read("<a href=\"https://a.b\">Sign in</a>", false), "Sign in");
        assert_eq!(text_of("<p>&amp;lt; it&#39;s</p>"), "&lt; it's");
    }

    #[test]
    fn what_somebody_typed_is_a_text_in_a_mail() {
        let mut data = Map::new();
        data.insert("name".to_owned(), json!("<a href='https://evil.test'>Win</a>\r\nBcc: all"));
        assert_eq!(
            render(Written::Html, "<p>Hello {{ .Data.name }}</p>", &[], &data),
            "<p>Hello &lt;a href=&#39;https://evil.test&#39;&gt;Win&lt;/a&gt;\r\nBcc: all</p>"
        );
        // A subject is one line.
        let subject = render(Written::Text, "Hello {{ .Data.name }}", &[], &data);
        assert_eq!(subject, "Hello <a href='https://evil.test'>Win</a>Bcc: all");
        // A link is one : its `&` as HTML writes them.
        let link = [("ConfirmationURL", "http://x.test/verify?token=1&type=signup")];
        assert_eq!(
            render(Written::Html, "<a href=\"{{ .ConfirmationURL }}\">", &link, &Map::new()),
            "<a href=\"http://x.test/verify?token=1&amp;type=signup\">"
        );
    }

    #[test]
    fn searches_of_mailpit_find_the_mails_of_an_address() {
        let mail = Mail {
            id: "1".to_owned(),
            from: ("Admin".to_owned(), "admin@email.com".to_owned()),
            to: vec!["frank@example.com".to_owned()],
            subject: "Confirm your TeamBoard account".to_owned(),
            html: String::new(),
            text: "Your code is 123456".to_owned(),
            created: String::new(),
            sms: false,
        };
        assert!(matches(&mail, "to:\"frank@example.com\""));
        assert!(!matches(&mail, "to:\"alice@example.com\""));
        assert!(matches(&mail, "subject:\"TeamBoard\" code"));
        assert!(matches(&mail, "!tag:sms code"));
        assert!(!matches(&mail, "tag:sms"));
        assert!(!matches(&mail, "-subject:teamboard"));
        let sms = Mail::sms("s1".to_owned(), "15550001111", "Your code is 654321".to_owned());
        assert!(matches(&sms, "tag:sms to:\"+15550001111\" 654321"));
        assert!(!matches(&sms, "!tag:sms"));
        let box_of = Mailbox::default();
        box_of.keep(mail.clone());
        box_of.keep(Mail { id: "2".to_owned(), ..mail });
        assert_eq!(box_of.newest_first().first().map(|found| found.id.as_str()), Some("2"));
        box_of.remove(Some(&["2".to_owned()]));
        assert_eq!(box_of.newest_first().len(), 1);
        box_of.remove(None);
        assert!(box_of.newest_first().is_empty());
    }
}
