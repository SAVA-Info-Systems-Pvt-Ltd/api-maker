//! The lines the code of a request logged (`g.logger`), kept for who asks for them.
//!
//! The admin panel shows the logs of a request it just made : they are kept for a few seconds in the Redis of the
//! installation, under the id of the request (`LogUtils.calculateLogText`, `saveLogInRedis`). A call the code
//! made itself leaves a line `🆔_🆔<request id>` in the logs of its caller, which stands for what that call
//! logged.

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use am_meta::Is;
use am_value::js::value::{is_nullish, is_truthy, to_text};
use bson::{Bson, Document};
use regress::Regex;

use crate::app::{App, collection};
use crate::consts::ApiCategory;
use crate::request::{AmData, ApiRequest, Common};
use crate::sys::REQUEST_ID_PREFIX;

pub mod entry;
pub(crate) mod profile;
pub mod store;

/// The default log profile of an account, when it has one in use.
pub(crate) async fn default_profile(app: &App, user: bson::oid::ObjectId) -> Option<Arc<Document>> {
    let fields = [("active", Is::Flag(true)), ("isDefault", Is::Flag(true)), ("user", Is::Id(user))];
    app.find_one_by(collection::LOG_PROFILES, &fields).await.ok().flatten()
}

/// The default log profile a request of an account is logged with, when the logs have a database : read once per
/// request, the steps of a request which ask for it again get the same answer.
pub(crate) async fn profile_of(app: &App, am: &Common) -> Option<Arc<Document>> {
    if let Some(profile) = am.code.log_profile.get() {
        return profile.clone();
    }
    let profile = match am.user_id() {
        Some(user) if app.logs.is_wanted(app).await => default_profile(app, user).await,
        _ => None,
    };
    let _ = am.code.log_profile.set(profile.clone());
    profile
}

/// Whether a call of the system API `api` for the account `user` leaves an entry in its logs ([`begin`] for that call
/// begins one) : the logs have a database, and the default log profile of the account writes the calls of that API
/// (every system API, or that one by its id). For an API which emits no event : the profile names the events emitted
/// with `emitEvent` by their names.
pub(crate) async fn logs_system_api(app: &App, user: bson::oid::ObjectId, api: crate::system::SystemApi) -> bool {
    if !app.logs.is_wanted(app).await {
        return false;
    }
    let Some(profile) = default_profile(app, user).await else { return false };
    let asked = profile::Asked {
        category: ApiCategory::SystemApis,
        instance: "",
        database: "",
        table: "",
        unique_id: "",
        name: api.name(),
        id: api.id(),
        event: None,
        success: true,
    };
    profile::saves(&profile, &asked).is_some()
}

/// Begins the entry a request leaves in the logs of its account, when it leaves one. `began` says that the API
/// of the request began : its entry then has what code sees of the request, its body and its query.
pub(crate) async fn begin(
    app: &App,
    request: &ApiRequest,
    am: &Common,
    table: Option<&AmData>,
    began: bool,
) -> Option<Box<entry::Draft>> {
    // Most requests leave no entry ([`entry::Draft::of`] says so the same way) : what an entry holds of the request
    // is copied only for one which does. The profile is read once per request.
    if am.internals.is_internal_api_call || profile_of(app, am).await.is_none() {
        return None;
    }
    // An API of a table began once it read its query or its body : a request which was refused while it was
    // read has neither in its entry.
    let began = began && (table.is_none() || am.code.query_read.is_some() || am.code.body_seen.is_some());
    let seen = began.then(|| {
        // A system API takes an empty text, `0` and `false` as what the caller sent, any other API an object.
        let empty = || Bson::Document(Document::new());
        let body = match (&am.code.body_seen, &request.body) {
            (Some(seen), _) => seen.clone(),
            (None, body) if is_truthy(body) => body.clone(),
            (None, body) if am.api_category == ApiCategory::SystemApis && !is_nullish(body) => body.clone(),
            _ => empty(),
        };
        let query = match &am.code.query_read {
            Some(read) => Bson::Document(read.clone()),
            None if is_truthy(&request.query) => request.query.clone(),
            None => empty(),
        };
        entry::Seen { body, query }
    });
    entry::Draft::of(app, request, am, table, seen).await.map(Box::new)
}

/// Finishes the entry of a request with its answer, and hands it to the logs.
pub(crate) fn finish(app: &Arc<App>, draft: entry::Draft, sent: &entry::Sent<'_>) {
    if let Some(entry) = draft.finished(sent, crate::instance::now_millis()) {
        app.logs.take(app, entry);
    }
}

/// Leaves the entry of an event an API triggered : `envelope` is what the event answered.
pub(crate) async fn finish_triggered(app: &Arc<App>, triggered: entry::Triggered, envelope: &Document) {
    let Some(draft) = entry::Draft::of_triggered(app, triggered).await else { return };
    let sent = entry::Sent {
        answered: entry::Answered::Object(envelope),
        kept_status: None,
        kept: false,
        was_text: false,
        headers: None,
        length: am_value::json::document_to_string(envelope).len(),
    };
    finish(app, draft, &sent);
}

/// Leaves the entry of a run of a scheduler : `envelope` is what the run answered, without its logs.
pub(crate) async fn finish_scheduler(app: &Arc<App>, ran: entry::Ran, envelope: &Document) {
    let Some(draft) = entry::Draft::of_scheduler(app, ran).await else { return };
    let sent = entry::Sent {
        answered: entry::Answered::Object(envelope),
        kept_status: None,
        kept: false,
        was_text: false,
        headers: None,
        length: am_value::json::document_to_string(envelope).len(),
    };
    finish(app, draft, &sent);
}

/// Writes what a client of a web socket event was told, when the default log profile of the account logs the
/// event : the envelope of the delivery, whose `data` is the message as it was sent (`saveLog` of a delivery).
pub(crate) async fn finish_ws_event(
    app: &Arc<App>,
    user: bson::oid::ObjectId,
    event: String,
    started: i64,
    envelope: &Document,
) {
    let Some(draft) = entry::Draft::of_ws_event(app, user, event, started).await else { return };
    let sent = entry::Sent {
        answered: entry::Answered::Object(envelope),
        kept_status: None,
        kept: false,
        was_text: false,
        headers: None,
        length: am_value::json::document_to_string(envelope).len(),
    };
    finish(app, draft, &sent);
}

/// A call to Redis never takes longer : an answer is not held up by its logs.
const PATIENCE: Duration = Duration::from_secs(5);
/// How long the logs of a request are kept after its code may have ended, in seconds.
const EXPIRE_SECONDS: u64 = 5;
/// The length of the id of a request.
const ID_LENGTH: usize = 36;

/// The key the logs of a request are kept under (`getRedisKeyTestingLogs`).
#[must_use]
pub fn key(request_id: &str) -> String {
    format!("AM:temp:internal:testing-logs:{request_id}")
}

/// The logs of a request as one text : its lines, with what the calls it made logged in place of the lines
/// which stand for them, without what only a terminal understands.
pub async fn text_of(app: &App, lines: &[Bson]) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let mut lines: Vec<Option<String>> = lines.iter().map(|line| Some(to_text(line))).collect();
    // The lines which stand for a call, by their place.
    let calls: Vec<(usize, String)> = lines
        .iter()
        .enumerate()
        .filter_map(|(at, line)| {
            let id = line.as_deref()?.strip_prefix(REQUEST_ID_PREFIX)?;
            (id.encode_utf16().count() == ID_LENGTH).then(|| (at, key(id)))
        })
        .collect();
    if !calls.is_empty() {
        let keys: Vec<&String> = calls.iter().map(|(_, key)| key).collect();
        let logged = read(app, &keys).await;
        for (index, (at, _)) in calls.iter().enumerate() {
            // A call which logged nothing, or whose logs are gone already, leaves no line.
            lines[*at] = logged.get(index).cloned().flatten();
        }
    }
    let text = lines.into_iter().flatten().collect::<Vec<String>>().join("\n");
    sanitize(&text)
}

async fn read(app: &App, keys: &[&String]) -> Vec<Option<String>> {
    let Some(mut connection) = app.events.connection().await else { return Vec::new() };
    let mut read = redis::cmd("MGET");
    read.arg(keys);
    match tokio::time::timeout(PATIENCE, read.query_async(&mut connection)).await {
        Ok(Ok(values)) => values,
        _ => Vec::new(),
    }
}

/// Keeps the logs of a request for the time its code may take, and a little longer.
pub async fn keep(app: &App, request_id: &str, text: &str, timeout_ms: u64) {
    if text.is_empty() || request_id.is_empty() {
        return;
    }
    let Some(mut connection) = app.events.connection().await else { return };
    // `SET key value EX seconds` takes whole seconds : the Node.js backend rounds up.
    let seconds = timeout_ms.div_ceil(1000) + EXPIRE_SECONDS;
    let mut write = redis::cmd("SET");
    write.arg(key(request_id)).arg(text).arg("EX").arg(seconds);
    let written: Result<redis::RedisResult<()>, _> =
        tokio::time::timeout(PATIENCE, write.query_async(&mut connection)).await;
    if let Ok(Err(error)) = written {
        tracing::warn!(%error, "the logs of a request could not be kept");
    }
}

/// Keeps what the code of a request logged, for a request of the admin panel : it asks for the logs right after
/// its answer, so they are kept before the answer goes out (`saveLog`, the part every request of the admin panel
/// gets).
pub async fn keep_of(app: &App, am: &crate::request::Common, headers: &bson::Document) {
    if !am.internals.is_fe_request {
        return;
    }
    let Ok(lines) = am.code.res.get_array("logs") else { return };
    let text = text_of(app, lines).await;
    keep(app, &am.request_id, &text, crate::code::timeout_of(app, headers)).await;
}

/// The patterns of `LogSanitizeUtils`, as JavaScript reads them.
struct Patterns {
    needs_work: Regex,
    osc: Regex,
    other_escape: Regex,
    csi: Regex,
    control: Regex,
    backspace: Regex,
}

static PATTERNS: LazyLock<Option<Patterns>> = LazyLock::new(|| {
    let of = |pattern: &str| Regex::new(pattern).ok();
    Some(Patterns {
        needs_work: of(r"[\u0000-\u0008\u000B-\u001F\u007F-\u009F]")?,
        osc: of(r"\u001B\][\s\S]*?(?:\u0007|\u001B\x5C|\u009C)")?,
        other_escape: of(r"\u001B(?:[@-Z\\^_]|[ -\/]+[0-~]|[0-?]|[`-~])")?,
        csi: of(r"[\u001B\u009B][[\]()#;?]*(?:\d{1,4}(?:[;:]\d{0,4})*)?[\dA-PR-TZcf-nq-uy=><~]")?,
        control: of(r"[\u0000-\u0008\u000B-\u001F\u007F-\u009F]")?,
        backspace: of(r"[^\n\u0008]\u0008")?,
    })
});

/// `text` without every match of `pattern`.
fn without(text: &str, pattern: &Regex) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for found in pattern.find_iter(text) {
        out.push_str(&text[from..found.start()]);
        from = found.end();
    }
    out.push_str(&text[from..]);
    out
}

/// A text without what only a terminal understands (`LogSanitizeUtils.sanitize`) : colours and cursor moves, the
/// title of a window, what a carriage return or a backspace wrote over, and control characters other than the
/// line break and the tab.
#[must_use]
pub fn sanitize(text: &str) -> String {
    let Some(patterns) = PATTERNS.as_ref() else { return text.to_owned() };
    if text.is_empty() || patterns.needs_work.find(text).is_none() {
        return text.to_owned();
    }
    // The order matters : a window title first, then the short escape forms, the loosest pattern last.
    let mut out = without(text, &patterns.osc);
    out = without(&out, &patterns.other_escape);
    out = without(&out, &patterns.csi);

    // What a carriage return wrote over is gone : only what the terminal would have left is kept.
    if out.contains('\r') {
        out = out.replace("\r\n", "\n");
        if out.contains('\r') {
            let lines: Vec<&str> = out
                .split('\n')
                .map(|line| match line.rfind('\r') {
                    Some(at) if at + 1 < line.len() => &line[at + 1..],
                    // A line which ends in a bare carriage return drew nothing after it.
                    Some(at) => &line[..at],
                    None => line,
                })
                .collect();
            out = lines.join("\n");
        }
    }
    // A backspace takes the character before it : again and again, as several of them take several.
    while out.contains('\u{8}') {
        let next = without(&out, &patterns.backspace);
        if next == out {
            break;
        }
        out = next;
    }
    without(&out, &patterns.control)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_logs_of_a_request_are_kept_under_its_id() {
        assert_eq!(
            key("cd9887d9-83b5-4e77-ac31-2543213747d3"),
            "AM:temp:internal:testing-logs:cd9887d9-83b5-4e77-ac31-2543213747d3"
        );
    }

    #[test]
    fn what_only_a_terminal_understands_is_left_out() {
        assert_eq!(sanitize("plain text"), "plain text");
        assert_eq!(sanitize("\u{1b}[32mgreen\u{1b}[0m"), "green");
        assert_eq!(sanitize("a\rb"), "b");
        assert_eq!(sanitize("ab\u{8}c"), "ac");
        assert_eq!(sanitize("line\r\nnext\rover"), "line\nover");
        assert_eq!(sanitize("a\nb\tc"), "a\nb\tc");
    }

    /// The same texts as `LogSanitizeUtils.sanitize` of the Node.js backend gives
    /// (`tests/data/log_sanitize_vectors.json`, recorded from the Node.js edition).
    #[test]
    fn texts_are_sanitized_as_the_node_backend_sanitizes_them() {
        let vectors: Vec<(String, String)> =
            serde_json::from_str(include_str!("../tests/data/log_sanitize_vectors.json")).expect("the vectors");
        assert!(vectors.len() >= 3000);
        let mut wrong = 0;
        for (text, expected) in &vectors {
            let got = sanitize(text);
            if got != *expected {
                wrong += 1;
                if wrong <= 5 {
                    eprintln!("{text:?}\n  node {expected:?}\n  rust {got:?}");
                }
            }
        }
        assert_eq!(wrong, 0, "of {}", vectors.len());
    }
}
