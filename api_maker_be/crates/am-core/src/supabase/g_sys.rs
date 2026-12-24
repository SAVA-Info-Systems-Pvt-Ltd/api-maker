//! `g.sys` for the app : `POST /am/v1/sys/<call>` makes a call of `g.sys` as the code of the project makes it (a custom
//! API, a hook, a scheduler), for a program of the app which holds the project's secret key. The clients of every
//! language give it as `g` : `await g.sys.db.getAll({ … })` in the app is the call a custom API makes.
//!
//! - The path names the call as the code names it : `/am/v1/sys/db.getAll`, `/am/v1/sys/system.emitEventWS`.
//! - The body is the list of its arguments, as JSON : `[{ "instance": "supabase", "database": "postgres", "collection":
//!   "public.tasks" }]`. `x-am-values: tagged` : the values keep their kinds as the runner of JavaScript writes them
//!   (`{"$am":"d","v":…}` for a date, [`am_sandbox::value`]), in the body and in the answer. Without it they are plain
//!   JSON, as the runners of the other languages read them : a date is a text.
//! - The answer is what a runner is answered : `{"ok":true,"value":…}`, or `{"ok":false,"errors":[…]}` with the status
//!   of the first error.
//! - A call which hands its rows over as they arrive (`db.getAllByStream`, `db.queryByStream`, and their twins of
//!   `db.gen`) is answered a line of JSON for each bunch of rows (`{"rows":[…]}`), and a last line which says how the
//!   call ended (`{"done":{"ok":true,…}}`). The rows are read as the client takes them. A call which fails before its
//!   first rows is answered whole.
//!
//! Only the secret key opens it (a `sb_secret_…` key, or the legacy `service_role` key), without the token of a user :
//! `g.sys` is everything the project's account may do, without its policies.

use std::sync::Arc;

use am_sandbox::{Calls as _, There, Wrong};
use bson::{Bson, doc};
use bytes::Bytes;
use futures_util::future::BoxFuture;
use http_body_util::BodyExt as _;

use super::keys::KeyKind;
use super::{Answer, Asked, Context, Reply};
use crate::app::App;
use crate::request::Sender;
use crate::sys::Sys;

/// Where the calls are made : `/am/v1/sys/<call>`.
pub const PREFIX: &str = "/am/v1/sys/";
/// The header which asks for the values in the form which keeps their kinds.
pub const VALUES_HEADER: &str = "x-am-values";
/// The longest name of a call.
const LONGEST_NAME: usize = 64;
/// The parts of `g.sys` a call can be of : `test` answers that it is for a test case.
const PARTS: [&str; 4] = ["db.", "system.", "cache.", "test."];
/// How many bunches of rows wait for the client, at most : the reader of the database is one more ahead.
const BUNCHES_AHEAD: usize = 1;

/// Whether a path is one of a call.
#[must_use]
pub fn is_path(path: &str) -> bool {
    path.starts_with(PREFIX)
}

/// The call a path names, when it is one : `db.getAll`.
fn call_of(path: &str) -> Option<&str> {
    path.strip_prefix(PREFIX).filter(|name| is_call(name))
}

/// Whether a name is one of a call of `g.sys` : `db.getAll`, `system.emitEventWS`.
fn is_call(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= LONGEST_NAME
        && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'_')
        && PARTS.iter().any(|part| name.starts_with(part) && name.len() > part.len())
}

/// Whether a call hands its rows over as they arrive.
fn streams(call: &str) -> bool {
    call.ends_with("ByStream") || call.ends_with("ByStreamGen")
}

/// The answer of a call which failed : its errors, with the status of the first one.
fn failed(errors: &[Bson], tagged: bool) -> Reply {
    let mut body = br#"{"ok":false,"errors":"#.to_vec();
    write_value(&mut body, &Bson::Array(errors.to_vec()), tagged);
    body.push(b'}');
    json_reply(status_of(errors), body)
}

/// The answer of a call refused before it was made.
fn refused(status: u16, message: &str) -> Reply {
    failed(&[Bson::Document(doc! { "code": i32::from(status), "message": message })], false)
}

fn json_reply(status: u16, body: Vec<u8>) -> Reply {
    Reply {
        status,
        headers: vec![("content-type".to_owned(), "application/json; charset=utf-8".to_owned())],
        body: Bytes::from(body),
    }
}

/// The status of the first error : its code when it is one of HTTP, else 500.
fn status_of(errors: &[Bson]) -> u16 {
    errors
        .first()
        .and_then(Bson::as_document)
        .and_then(|error| error.get("code"))
        .and_then(am_value::js::value::as_number)
        .filter(|code| (400.0..600.0).contains(code))
        .map_or(500, |code| {
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a status of HTTP")]
            let code = code as u16;
            code
        })
}

/// Writes a value as JSON : in the form which keeps the kinds of the values, or plain.
fn write_value(out: &mut Vec<u8>, value: &Bson, tagged: bool) {
    if tagged {
        am_sandbox::value::write(out, value);
    } else {
        am_value::json::write_bson(out, value);
    }
}

/// The arguments of a call : the list of JSON of the body (nothing for an empty body), read in its form.
fn arguments_of(body: &[u8], tagged: bool) -> Result<Vec<Bson>, String> {
    let text = std::str::from_utf8(body).map_err(|_| "The body is not UTF-8.".to_owned())?;
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    let read = am_value::json::parse(text).map_err(|error| format!("The body is not JSON : {error}."))?;
    let read = if tagged { am_sandbox::value::read(read) } else { read };
    match read {
        Bson::Array(args) => Ok(args),
        _ => Err("The body is the list of the arguments of the call : `[{ … }]`.".to_owned()),
    }
}

/// Who may call : only the secret key, without the token of a user.
fn check_caller(context: &Context, asked: &Asked, now: i64) -> Result<(), Reply> {
    let caller = context
        .keys
        .caller(asked.header("apikey"), asked.header("authorization"), now)
        .map_err(|error| refused(error.status, &error.message))?;
    if caller.key == KeyKind::Secret && caller.role == "service_role" {
        return Ok(());
    }
    Err(refused(
        403,
        "g.sys is the code of the project : it is called with the secret key (sb_secret_… or the service_role key), \
         without the token of a user. Never from a browser.",
    ))
}

/// What one piece of a streamed answer is.
#[derive(Debug)]
enum Piece {
    /// A line of rows.
    Rows(Vec<u8>),
    /// The last line, and how the call ended : the status of its first error when it failed.
    Done(Vec<u8>, u16),
}

/// Where the code of a call is, for what a call asks of it : the client, which takes the rows of a stream.
struct Client {
    /// Where the lines of rows go : the answer of a call which streams.
    rows: Option<tokio::sync::mpsc::Sender<Piece>>,
    tagged: bool,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Client").field("tagged", &self.tagged).finish_non_exhaustive()
    }
}

impl Client {
    /// Hands a line of rows to the answer : it waits while the client has not taken the lines before it.
    async fn send(&self, line: Vec<u8>) -> Result<Bson, Wrong> {
        let Some(rows) = &self.rows else {
            return Err(Wrong::said("Rows came for a call which does not hand its rows over."));
        };
        rows.send(Piece::Rows(line)).await.map_err(|_| Wrong::said("The client stopped reading the rows."))?;
        Ok(Bson::Null)
    }
}

impl There for Client {
    fn runtime(&self) -> &str {
        "client"
    }

    fn ask<'a>(&'a self, what: &'a str, of: Bson) -> BoxFuture<'a, Result<Bson, Wrong>> {
        Box::pin(async move {
            match what {
                // A request of `callExternalApi` leaves from this server.
                "http" => crate::system::external::Here.ask(what, of).await,
                "rows" => {
                    let rows = match of {
                        Bson::Document(mut of) => of.remove("rows").unwrap_or_else(|| Bson::Array(Vec::new())),
                        _ => Bson::Array(Vec::new()),
                    };
                    let mut line = br#"{"rows":"#.to_vec();
                    write_value(&mut line, &rows, self.tagged);
                    line.extend_from_slice(b"}\n");
                    self.send(line).await
                }
                other => Err(Wrong::said(&format!(
                    "'{other}' is done where code runs in API Maker : a client of the app does not do it."
                ))),
            }
        })
    }

    fn is_plain(&self) -> bool {
        !self.tagged
    }

    /// The rows come written already in the form of the client (`{"to":…,"rows":[…]}`) : the line as it is.
    fn ask_written<'a>(&'a self, what: &'a str, of: Vec<u8>) -> BoxFuture<'a, Result<Bson, Wrong>> {
        Box::pin(async move {
            if what == "rows" {
                let mut line = of;
                line.push(b'\n');
                return self.send(line).await;
            }
            let read = std::str::from_utf8(&of).ok().and_then(|text| am_value::json::parse(text).ok());
            let read = read.map_or(Bson::Null, |read| if self.tagged { am_sandbox::value::read(read) } else { read });
            self.ask(what, read).await
        })
    }

    fn takes_written(&self) -> bool {
        true
    }
}

/// `g.sys` of the project's account, as its code has it.
fn sys_of(app: &Arc<App>, context: &Context) -> Sys {
    let api_path = context.project.admin_path.as_str();
    let req = doc! { "params": { "apiPath": api_path }, "headers": {} };
    Sys::new(Arc::clone(app), "CUSTOM_APIS", api_path, &req).quiet(true)
}

/// What a call which ended gives : the line of JSON a runner is answered (`{"ok":true,"value":…}`), and its status.
fn ended(called: am_sandbox::Called, tagged: bool) -> (Vec<u8>, u16) {
    match called.outcome {
        Ok(value) => {
            let mut body = br#"{"ok":true,"value":"#.to_vec();
            match &called.written {
                Some(written) if written.plain == !tagged => body.extend_from_slice(&written.json),
                Some(written) => {
                    // Written in the other form : read back, written again.
                    let read = am_value::json::parse(&String::from_utf8_lossy(&written.json)).unwrap_or(Bson::Null);
                    let read = if written.plain { read } else { am_sandbox::value::read(read) };
                    write_value(&mut body, &read, tagged);
                }
                None => write_value(&mut body, &value, tagged),
            }
            body.push(b'}');
            (body, 200)
        }
        Err(errors) => {
            let reply = failed(&errors, tagged);
            (reply.body.to_vec(), reply.status)
        }
    }
}

/// `POST /am/v1/sys/<call>` : a call of `g.sys` of the project's account.
pub async fn handle(app: &Arc<App>, context: &Arc<Context>, asked: &Asked, now: i64) -> Answer {
    if asked.method != "POST" {
        return refused(405, "A call of g.sys is a POST, its arguments the list of JSON of its body.").into();
    }
    let Some(call) = call_of(&asked.path) else {
        return refused(
            404,
            "No such call : the path names it as the code does (/am/v1/sys/db.getAll, /am/v1/sys/system.getSecret).",
        )
        .into();
    };
    if let Err(reply) = check_caller(context, asked, now) {
        return reply.into();
    }
    if context.account().is_none() || !context.has_read_its_items() {
        return refused(503, "The project's account is not ready yet : the engine is starting. Try again in a moment.")
            .into();
    }
    let tagged = asked.header(VALUES_HEADER).is_some_and(|form| form.eq_ignore_ascii_case("tagged"));
    let args = match arguments_of(&asked.body, tagged) {
        Ok(args) => args,
        Err(said) => return refused(400, &said).into(),
    };
    let who = (asked.remote, asked.header("apikey"), asked.header("authorization"));
    let sys = sys_of(app, context).called_by(Sender::caller(&who));
    if !streams(call) {
        let called = sys.call(call, args, Arc::new(Client { rows: None, tagged })).await;
        let (body, status) = ended(called, tagged);
        return json_reply(status, body).into();
    }
    match stream(sys, call.to_owned(), args, tagged).await {
        Ok((first, lines)) => streamed(first, lines),
        Err(reply) => reply.into(),
    }
}

/// A call which hands its rows over as they arrive : the call runs on, a line goes to the client for each bunch. The
/// first line, and the lines which follow it ; a call which fails before its first rows is answered whole, with the
/// status of its error.
async fn stream(sys: Sys, call: String, args: Vec<Bson>, tagged: bool) -> Result<(Vec<u8>, Lines), Reply> {
    let (sender, mut receiver) = tokio::sync::mpsc::channel::<Piece>(BUNCHES_AHEAD);
    let done = sender.clone();
    tokio::spawn(async move {
        let called = sys.call(&call, args, Arc::new(Client { rows: Some(sender), tagged })).await;
        let (outcome, status) = ended(called, tagged);
        let mut line = br#"{"done":"#.to_vec();
        line.extend_from_slice(&outcome);
        line.extend_from_slice(b"}\n");
        let _ = done.send(Piece::Done(line, status)).await;
    });
    match receiver.recv().await {
        Some(Piece::Done(line, status)) if status != 200 => {
            let outcome = serde_json::from_slice::<serde_json::Value>(&line)
                .ok()
                .and_then(|mut line| line.get_mut("done").map(serde_json::Value::take))
                .map_or_else(|| line.clone(), |outcome| outcome.to_string().into_bytes());
            Err(json_reply(status, outcome))
        }
        Some(Piece::Done(line, _) | Piece::Rows(line)) => Ok((line, Lines(receiver))),
        None => Err(refused(500, "The call ended without an answer.")),
    }
}

/// The answer of a call which hands its rows over, as NDJSON : its first line, then the others as they come.
fn streamed(first: Vec<u8>, lines: Lines) -> Answer {
    let lines = futures_util::stream::unfold((Some(first), lines), |(first, mut lines)| async move {
        let line = match first {
            Some(line) => line,
            None => lines.next().await?,
        };
        Some((Ok::<_, std::convert::Infallible>(hyper::body::Frame::data(Bytes::from(line))), (None, lines)))
    });
    Answer::Streamed {
        status: 200,
        headers: vec![("content-type".to_owned(), "application/x-ndjson; charset=utf-8".to_owned())],
        body: http_body_util::StreamBody::new(lines).map_err(|never| match never {}).boxed_unsync(),
    }
}

/// The lines of a call which hands its rows over, after the first one : `{"rows":[…]}` for each bunch, then
/// `{"done":…}`, each ended by a new line. The rows are read as the lines are taken : one bunch waits at the most.
#[derive(Debug)]
pub struct Lines(tokio::sync::mpsc::Receiver<Piece>);

impl Lines {
    /// The next line : `None` once the last one was taken.
    pub async fn next(&mut self) -> Option<Vec<u8>> {
        match self.0.recv().await? {
            Piece::Rows(line) | Piece::Done(line, _) => Some(line),
        }
    }
}

/// The answer of a call of `g.sys` made in the process of an app which loaded the engine (crate `am-library`) : the
/// same answers as `POST /am/v1/sys/<call>` gives, without a request.
#[derive(Debug)]
pub enum Here {
    /// The whole answer : its status, and what a runner is answered (`{"ok":true,"value":…}`, `{"ok":false,…}`).
    Whole(u16, Vec<u8>),
    /// A call which hands its rows over : its first line, and the ones which follow.
    Lines(Vec<u8>, Lines),
}

/// A call of `g.sys` of the project's account, made by the app whose process runs the engine : the app holds the
/// project's secrets itself, so no key is asked for. `args` is the list of the arguments as JSON (empty : none),
/// `tagged` its form ([`VALUES_HEADER`]) and the form of the answer.
pub async fn call_here(app: &Arc<App>, context: &Arc<Context>, call: &str, args: &[u8], tagged: bool) -> Here {
    let whole = |reply: Reply| Here::Whole(reply.status, reply.body.to_vec());
    if !is_call(call) {
        return whole(refused(
            404,
            "No such call : it is named as the code names it (db.getAll, db.gen.getAllGen, system.getSecret).",
        ));
    }
    if context.account().is_none() || !context.has_read_its_items() {
        return whole(refused(
            503,
            "The project's account is not ready yet : the engine is starting. Try again in a moment.",
        ));
    }
    let args = match arguments_of(args, tagged) {
        Ok(args) => args,
        Err(said) => return whole(refused(400, &said)),
    };
    let sys = sys_of(app, context).called_by(Sender::caller(&"the app of this process"));
    if !streams(call) {
        let called = sys.call(call, args, Arc::new(Client { rows: None, tagged })).await;
        let (body, status) = ended(called, tagged);
        return Here::Whole(status, body);
    }
    match stream(sys, call.to_owned(), args, tagged).await {
        Ok((first, lines)) => Here::Lines(first, lines),
        Err(reply) => whole(reply),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_names_a_call_of_a_part_of_g_sys() {
        assert_eq!(call_of("/am/v1/sys/db.getAll"), Some("db.getAll"));
        assert_eq!(call_of("/am/v1/sys/db.gen.getAllGen"), Some("db.gen.getAllGen"));
        assert_eq!(call_of("/am/v1/sys/system.emitEventWS"), Some("system.emitEventWS"));
        assert_eq!(call_of("/am/v1/sys/cache.getKey"), Some("cache.getKey"));
        assert_eq!(call_of("/am/v1/sys/test.mock"), Some("test.mock"));
        for refused in [
            "/am/v1/sys/",
            "/am/v1/sys/db.",
            "/am/v1/sys/req.headers",
            "/am/v1/sys/db.getAll/x",
            "/am/v1/sys/db.get-all",
            "/am/v1/sys/db.getAll?x=1",
            "/am/v1/shadow",
        ] {
            assert_eq!(call_of(refused), None, "{refused}");
        }
        assert_eq!(call_of(&format!("/am/v1/sys/db.{}", "a".repeat(LONGEST_NAME))), None);
        assert!(is_path("/am/v1/sys/db.getAll") && !is_path("/am/v1/shadow"));
    }

    #[test]
    fn only_the_calls_which_hand_their_rows_over_stream() {
        for call in ["db.getAllByStream", "db.queryByStream", "db.gen.getAllByStreamGen", "db.gen.queryByStreamGen"] {
            assert!(streams(call), "{call}");
        }
        for call in ["db.getAll", "db.query", "system.getSecret"] {
            assert!(!streams(call), "{call}");
        }
    }

    #[test]
    fn the_arguments_are_the_list_of_the_body_read_in_its_form() {
        assert_eq!(arguments_of(b"", false), Ok(Vec::new()));
        assert_eq!(arguments_of(b" \n", true), Ok(Vec::new()));
        let plain = arguments_of(br#"[{"at":{"$am":"d","v":0}},true]"#, false).unwrap_or_default();
        assert_eq!(plain[0], Bson::Document(doc! { "at": { "$am": "d", "v": 0 } }), "plain JSON keeps every key");
        assert_eq!(plain[1], Bson::Boolean(true));
        let tagged = arguments_of(br#"[{"at":{"$am":"d","v":0}}]"#, true).unwrap_or_default();
        assert_eq!(tagged[0], Bson::Document(doc! { "at": bson::DateTime::from_millis(0) }), "a date is a date");
        assert!(arguments_of(br#"{"instance":"x"}"#, false).is_err(), "the arguments are a list");
        assert!(arguments_of(b"[", false).is_err());
        assert!(arguments_of(&[0xff, 0xfe], false).is_err());
    }

    #[test]
    fn an_answer_is_what_a_runner_is_answered() {
        let ok = |value: Bson| am_sandbox::Called { outcome: Ok(value), logs: Vec::new(), written: None };
        let date = Bson::DateTime(bson::DateTime::from_millis(1_000));
        assert_eq!(ended(ok(date.clone()), true), (br#"{"ok":true,"value":{"$am":"d","v":1000}}"#.to_vec(), 200));
        let (plain, status) = ended(ok(date), false);
        assert_eq!(status, 200);
        assert_eq!(String::from_utf8_lossy(&plain), r#"{"ok":true,"value":"1970-01-01T00:00:01.000Z"}"#);
        assert_eq!(ended(ok(Bson::Undefined), true).0, br#"{"ok":true,"value":{"$am":"u"}}"#.to_vec());
        let written = am_sandbox::Called {
            outcome: Ok(Bson::Null),
            logs: Vec::new(),
            written: Some(am_sandbox::Written { json: br#"[{"id":1}]"#.to_vec(), plain: true }),
        };
        assert_eq!(ended(written, false).0, br#"{"ok":true,"value":[{"id":1}]}"#.to_vec(), "rows as they were written");
        let errors = am_sandbox::Called {
            outcome: Err(vec![Bson::Document(doc! { "code": 404, "message": "No table" })]),
            logs: Vec::new(),
            written: None,
        };
        let (body, status) = ended(errors, false);
        assert_eq!(status, 404);
        assert_eq!(String::from_utf8_lossy(&body), r#"{"ok":false,"errors":[{"code":404,"message":"No table"}]}"#);
        let odd = vec![Bson::Document(doc! { "code": "E_ONE", "message": "x" })];
        assert_eq!(status_of(&odd), 500, "a code which is no status of HTTP");
        assert_eq!(status_of(&[]), 500);
    }

    #[tokio::test]
    async fn the_rows_go_to_the_client_line_by_line() {
        let (sender, mut receiver) = tokio::sync::mpsc::channel(1);
        let client = Client { rows: Some(sender), tagged: false };
        let rows = Bson::Document(doc! { "to": 1, "rows": [{ "id": 1 }, { "id": 2 }] });
        assert_eq!(client.ask("rows", rows).await, Ok(Bson::Null));
        let Some(Piece::Rows(line)) = receiver.recv().await else { panic!("no line") };
        assert_eq!(String::from_utf8_lossy(&line), "{\"rows\":[{\"id\":1},{\"id\":2}]}\n");
        assert_eq!(client.ask_written("rows", br#"{"rows":[3]}"#.to_vec()).await, Ok(Bson::Null));
        let Some(Piece::Rows(line)) = receiver.recv().await else { panic!("no line") };
        assert_eq!(line, b"{\"rows\":[3]}\n".to_vec(), "rows written already go as they are");
        drop(receiver);
        assert!(client.ask("rows", Bson::Document(doc! { "rows": [] })).await.is_err(), "a client which went away");
        assert!(client.ask("function", Bson::Null).await.is_err(), "nothing but rows and requests");
        let alone = Client { rows: None, tagged: true };
        assert!(alone.ask("rows", Bson::Null).await.is_err(), "rows for a call which does not stream");
        assert!(!alone.is_plain() && client.is_plain());
    }
}
