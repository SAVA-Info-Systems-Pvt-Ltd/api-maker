//! The run in parts ([`am_sandbox::Hello::parts`]), held against the runner of JavaScript on Node.js and on Bun.
//!
//! A runner which takes a run in parts reads each part of `g.req` when its code does, and sends back only what the
//! code changed. Whatever it does to get there, its code finds what a request which is one object gives it, and the
//! server reads the same changed parts and the same answer. The runner is held to that here, with the cases of
//! `parts/cases.json` : what goes into a run (a request, the `res` it starts with, what its code does) and what the
//! server reads when it is over. Each case is run twice on one link, in parts and as one object
//! ([`am_sandbox::Link::without_parts`]), and
//!
//! - the run in parts leaves what the case expects : the parts which came back and the answer, compared as the
//!   values the server read, with everything inside each of them in the order it was written ;
//! - the run which is one object leaves the same, but for the two things only a run in parts can do : a part the
//!   code did not change is not sent back, and neither is what an API made when no code touched it ;
//! - the bytes of each `done` are the ones the server reads without reading all of it : it starts with
//!   `{"t":"done","id":<id>,`, its members are `t`, `id`, `req`, `res`, `plain` in this order, `req` is `{}` when
//!   nothing changed, `plain` is `true` when the run was, and an answer the code left nothing in is one of the two
//!   texts the server knows by heart.
//!
//! The code is one program, `parts/javascript/program.js` : it reads `g.req.params.case`, where the driver puts the
//! id of the case, and does what that case says. What is expected was recorded from the runner on Node.js. Every case
//! is also sent as a run which is not plain (`tagged`).
//!
//! The runner is tested on this machine when its runtime is installed here, else in a sandbox of its image when
//! `AM_TEST_SANDBOX_DOCKER` says so ; otherwise its test does nothing. A runner which does not say that it takes a run
//! in parts fails its test. The switches which send every run as one object (`AM_SANDBOX_PARTS=0` for this process,
//! `AM_RUNNER_PARTS=0` for a runner of this machine) are followed : the cases are then held as the one object they
//! come as.
//!
//! ```sh
//! cargo test -p am-sandbox --test parts -- javascript       # on Node.js, on Bun and on Deno
//! # Writes what the runner leaves into parts/cases.json :
//! AM_TEST_PARTS_RECORD=1 cargo test -p am-sandbox --test parts -- javascript_on_node
//! ```

#![expect(clippy::expect_used, reason = "a test states what it expects")]
#![expect(
    clippy::print_stderr,
    reason = "what a language is let off, and that the cases were recorded, is said where the tests run"
)]

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::Arc;
use std::time::Duration;

use am_sandbox::{Called, Calls, Code, Job, Kept, Link, Ran, Runtime, There, value};
use bson::{Bson, Document, doc};
use futures_util::future::BoxFuture;

mod common;
use common::reach;

const ADMIN: &str = "608ea15e890e0c4d20101a4d";
/// How long a run may take : a compiled language builds the program on its first run.
const PATIENCE: Duration = Duration::from_secs(120);
/// The language what is expected is recorded from.
const RECORDED_FROM: &str = "javascript";
/// `g.res` as a runner writes it when its code left nothing in it : the two texts the server knows by heart
/// (`RES_UNTOUCHED` and `RES_UNTOUCHED_EMPTY` of `link.rs`).
const NOTHING_LEFT: [&str; 2] = [
    r#"{"errors":[],"shared":{},"headers":{},"warnings":[],"logs":[]}"#,
    r#"{"shared":{},"headers":{},"errors":[],"warnings":[],"logs":[]}"#,
];

// ───────────────────────────────────────── the cases ─────────────────────────────────────────

fn cases_file() -> String {
    format!("{}/tests/parts/cases.json", env!("CARGO_MANIFEST_DIR"))
}

/// The file of the cases, as it is.
fn read_cases() -> Document {
    let path = cases_file();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path} : {error}"));
    match am_value::json::parse(&text) {
        Ok(Bson::Document(file)) => file,
        other => panic!("{path} is no object of JSON : {other:?}"),
    }
}

/// How the errors of an answer are compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Errors {
    /// As everything else.
    AsTheyAre,
    /// The code and the message of each : an engine adds what it knows of where the error was thrown.
    CodeAndMessage,
    /// The code of each, and that it has a message : the engine of the language worded it.
    Code,
}

impl Errors {
    fn of(said: Option<&str>, id: &str) -> Self {
        match said {
            None => Self::AsTheyAre,
            Some("code and message") => Self::CodeAndMessage,
            Some("code") => Self::Code,
            Some(other) => {
                panic!("{id} : errors are compared as they are, by `code and message` or by `code`, not by `{other}`")
            }
        }
    }
}

/// A case : what goes into its runs, and what is expected of them.
struct Case {
    id: String,
    name: String,
    /// It has no meaning as one object.
    in_parts_only: bool,
    /// It has no meaning as a run which is not plain : what it is about is the text a plain run is sent.
    plain_only: bool,
    errors: Errors,
    /// What `g.sys` answers, by the name of the call.
    calls: Document,
    /// Nobody keeps the logs of its runs.
    quiet: bool,
    /// Its runs, which are in flight together : one, for most.
    runs: Vec<RunOf>,
}

/// A run of a case.
struct RunOf {
    /// Its job, without the code : every language has its own.
    job: Job,
    /// What the server reads of it when it is plain, and when it is not (where that is something else).
    expected: Option<Document>,
    tagged: Option<Document>,
}

/// A name of a kept part, for as long as the tests run ([`Kept::name`] is a name of the code).
fn kept_name(name: &str) -> &'static str {
    Box::leak(name.to_owned().into_boxed_str())
}

/// The values of a request or an answer of the file as the server holds them : what JSON has no text for is written
/// there in the form which says what it is ([`value`]).
fn held(object: &Document, id: &str) -> Document {
    match value::read(Bson::Document(object.clone())) {
        Bson::Document(held) => held,
        other => panic!("{id} : {other} is no object"),
    }
}

/// The request of a run of a case : the one the case names or has, with what the run puts over it, in the order the
/// case says, and with the id of the case in its `params` : of the case whose code it runs (`does`), when that is
/// another one.
fn request_of(case: &Document, run: &Document, requests: &Document, id: &str) -> Document {
    let mut request = match case.get("request") {
        Some(Bson::String(name)) => {
            requests.get_document(name).unwrap_or_else(|_| panic!("{id} : there is no request {name}")).clone()
        }
        Some(Bson::Document(request)) => request.clone(),
        _ => panic!("{id} has no request"),
    };
    if let Ok(over) = run.get_document("over") {
        request.extend(over.clone());
    }
    let mut request = held(&request, id);
    // JSON as the server reads it lists the names which are indexes of a list first : a request which is stored
    // another way says so.
    if let Ok(order) = case.get_array("order") {
        assert_eq!(order.len(), request.len(), "{id} : `order` names every part of the request");
        request = order
            .iter()
            .map(|name| {
                let name = name.as_str().unwrap_or_default();
                (
                    name.to_owned(),
                    request.get(name).cloned().unwrap_or_else(|| panic!("{id} : the request has no {name}")),
                )
            })
            .collect();
    }
    let does = case.get_str("does").unwrap_or(id);
    match request.get_mut("params") {
        Some(Bson::Document(params)) => {
            params.insert("case", does);
        }
        _ => {
            request.insert("params", doc! { "case": does });
        }
    }
    request
}

impl Case {
    fn of(case: &Document, requests: &Document) -> Self {
        let id = case.get_str("id").expect("the id of a case").to_owned();
        let pieces: Vec<Document> = match case.get_array("pieces") {
            Ok(pieces) => pieces.iter().map(|piece| piece.as_document().cloned().unwrap_or_default()).collect(),
            Err(_) => vec![Document::new()],
        };
        let codes: Vec<Code> = pieces
            .iter()
            .map(|piece| Code {
                api_category: piece.get_str("category").unwrap_or("INSTANCES").to_owned(),
                kind: piece.get_str("kind").ok().map(str::to_owned),
                do_not_return_on_output: piece.get_bool("doNotReturnOnOutput").unwrap_or(false),
                ..Code::default()
            })
            .collect();
        // The parts the server keeps : as a value, or as the very text a plain run is sent.
        let mut kept: Vec<Kept> = Vec::new();
        for (name, part) in case.get_document("kept").cloned().unwrap_or_default() {
            kept.push(Kept::new(kept_name(&name), value::read(part)));
        }
        let kept_text = case.get_document("kept_text").cloned().unwrap_or_default();
        for (name, text) in &kept_text {
            kept.push(Kept {
                name: kept_name(name),
                value: Arc::new(Bson::Null),
                plain: Arc::from(text.as_str().unwrap_or_default()),
            });
        }
        // One run, which is the case itself, or the runs it lists : each may put members over the request.
        let (one, nothing) = ([Bson::Document(case.clone())], Document::new());
        let listed = case.get_array("runs").map(Vec::as_slice).ok();
        let runs = listed
            .unwrap_or(&one)
            .iter()
            .filter_map(Bson::as_document)
            .map(|run| {
                let mut req = request_of(case, if listed.is_some() { run } else { &nothing }, requests, &id);
                for part in &kept {
                    *req.get_mut(part.name).unwrap_or_else(|| panic!("{id} : the request has no {}", part.name)) =
                        Bson::Null;
                }
                let job = Job {
                    admin: ADMIN.to_owned(),
                    admin_path: case.get_str("admin_path").unwrap_or("test").to_owned(),
                    codes: codes.clone(),
                    req,
                    res: case.get_document("res").map_or_else(|_| doc! { "errors": [] }, |res| held(res, &id)),
                    classes: None,
                    classes_version: case.get_str("classes_version").ok().map(str::to_owned),
                    plain: true,
                    kept: kept.clone(),
                    keeps_output: case.get_bool("keeps_output").unwrap_or(false),
                };
                RunOf {
                    job,
                    expected: run.get_document("expected").ok().cloned(),
                    tagged: run.get_document("tagged").ok().cloned(),
                }
            })
            .collect();
        Self {
            name: case.get_str("name").unwrap_or_default().to_owned(),
            in_parts_only: case.contains_key("in_parts_only"),
            plain_only: !kept_text.is_empty(),
            errors: Errors::of(case.get_str("errors").ok(), &id),
            calls: case.get_document("calls").cloned().unwrap_or_default(),
            quiet: case.get_bool("quiet").unwrap_or(false),
            runs,
            id,
        }
    }

    /// The cases of the file.
    fn all(file: &Document) -> Vec<Self> {
        let requests = file.get_document("requests").expect("the requests of the cases");
        file.get_array("cases")
            .expect("the cases")
            .iter()
            .filter_map(Bson::as_document)
            .map(|case| Self::of(case, requests))
            .collect()
    }

    /// What is expected of a run of this case : `None` when nothing was recorded yet.
    fn expected_of(&self, run: usize, plain: bool) -> Option<Document> {
        let of = &self.runs[run];
        if plain { of.expected.clone() } else { of.tagged.clone().or_else(|| of.expected.clone()) }
    }
}

// ───────────────────────────────────────── what a run left ─────────────────────────────────────────

fn shown(value: &Bson) -> String {
    am_value::json::to_string(value)
}

fn read(text: &str) -> Option<Bson> {
    am_value::json::parse(text).ok()
}

/// A value as the server writes it to a runner : to a plain run as JSON has it, else in the form which says what
/// each value is.
fn sent(value: &Bson, plain: bool) -> String {
    let mut written = Vec::new();
    if plain {
        am_value::json::write_bson(&mut written, value);
    } else {
        value::write(&mut written, value);
    }
    String::from_utf8(written).unwrap_or_default()
}

/// What the server read of a run, as the file of the cases writes it : JSON, with what JSON has no text for in the
/// form which says what it is (only a run which is not plain leaves such values).
fn noted(read_by_the_server: &Document, plain: bool) -> Document {
    if plain {
        return read_by_the_server.clone();
    }
    match read(&sent(&Bson::Document(read_by_the_server.clone()), false)) {
        Some(Bson::Document(noted)) => noted,
        other => panic!("what the server read can not be written : {other:?}"),
    }
}

/// The errors of an answer, with only what is compared of each ([`Errors`]). An error which has no message keeps
/// what it has in its place : it is then no error the case expects.
fn compared_errors(answer: &mut Document, how: Errors) {
    if how == Errors::AsTheyAre {
        return;
    }
    let Some(Bson::Array(errors)) = answer.get_mut("errors") else { return };
    for error in errors {
        let Bson::Document(whole) = error else { continue };
        let mut compared = Document::new();
        if let Some(code) = whole.get("code") {
            compared.insert("code", code.clone());
        }
        let says_something = whole.get_str("message").is_ok_and(|message| !message.is_empty());
        if how == Errors::CodeAndMessage || !says_something {
            compared.insert("message", whole.get("message").cloned().unwrap_or(Bson::Null));
        }
        *whole = compared;
    }
}

/// What a run left, as the file of the cases says it : `changed` (the parts of the request which came back),
/// `answer` (`g.res`), and what there is of `list` (a list which was handed on as the text its runner wrote : it
/// stands in the answer as the values it is), `printed` and `missing_classes`.
///
/// The list of a run which is not plain is handed on as the JSON the server writes of the values it stands for : it
/// stands in the answer as those values, as when the answer is read whole, and has to be what the server writes of
/// them.
fn left_of(ran: &Ran, printed: &str, plain: bool, errors: Errors) -> Document {
    let mut answer = noted(&ran.res, plain);
    let mut list = None;
    if let Some(kept) = &ran.output {
        let text = String::from_utf8_lossy(&kept.json).into_owned();
        match &kept.tagged {
            Some(tagged) => {
                let values = read(&String::from_utf8_lossy(tagged)).map(value::read).expect("a list of JSON");
                assert_eq!(text, shown(&values), "a list is written as the server writes the values it stands for");
                assert_eq!(values.as_array().map(Vec::len), Some(kept.items), "the items of {text}");
                answer.insert("output", read(&sent(&values, false)).expect("a list which is written"));
            }
            None => {
                answer.insert("output", read(&text).unwrap_or_else(|| Bson::String(format!("no JSON : {text}"))));
                list = Some(doc! { "items": i64::try_from(kept.items).unwrap_or(i64::MAX), "text": text });
            }
        }
    }
    compared_errors(&mut answer, errors);
    let mut left = doc! { "changed": noted(&ran.req, plain), "answer": answer };
    if let Some(list) = list {
        left.insert("list", list);
    }
    if !printed.is_empty() {
        left.insert("printed", printed);
    }
    if ran.missing_classes {
        left.insert("missing_classes", true);
    }
    left
}

/// How two objects differ, when they do. Their names stand in any order : the server lays each member of a `done`
/// over what it has, by its name. The value under a name is compared as the text the server writes of what it read :
/// with everything inside it in the order it was written, and a number as the number it is (`2` and `2.0` are read
/// as the same).
fn differences(what: &str, left: &Document, wanted: &Document) -> Vec<String> {
    let mut found = Vec::new();
    for (name, value) in wanted {
        match left.get(name) {
            None => found.push(format!("{what} has no `{name}` : expected {}", shown(value))),
            Some(got) if shown(got) != shown(value) => {
                found.push(format!("{what}.{name} is\n      {}\n    and not\n      {}", shown(got), shown(value)));
            }
            Some(_) => {}
        }
    }
    for (name, value) in left {
        if !wanted.contains_key(name) {
            found.push(format!("{what} has `{name}`, which was not expected : {}", shown(value)));
        }
    }
    found
}

/// How what a run left differs from what was expected of it, when it does.
fn left_differences(left: &Document, wanted: &Document) -> Vec<String> {
    let part = |of: &Document, name: &str| of.get_document(name).cloned().unwrap_or_default();
    let mut found = differences("the changed parts", &part(left, "changed"), &part(wanted, "changed"));
    found.extend(differences("the answer", &part(left, "answer"), &part(wanted, "answer")));
    let rest = |of: &Document| {
        of.iter()
            .filter(|(name, _)| !matches!(name.as_str(), "changed" | "answer"))
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect::<Document>()
    };
    found.extend(differences("the run", &rest(left), &rest(wanted)));
    found
}

/// What a run which is one object left, without the two things it may leave more than the run in parts does :
///
/// - a part of the request the code did not change, which comes back as what the server sent ;
/// - what an API made (`output` of `g.res`, when it went as a text of its own), which comes back though no code
///   touched it.
///
/// Everything else has to be what the run in parts left.
fn as_parts_leave_it(whole: &Document, in_parts: &Document, job: &Job, plain: bool) -> Document {
    let part = |of: &Document, name: &str| of.get_document(name).cloned().unwrap_or_default();
    let (parts_changed, parts_answer) = (part(in_parts, "changed"), part(in_parts, "answer"));
    // What the request held under a name, as its runner was sent it.
    let was_sent = |name: &str| {
        let held = Kept::of(&job.kept, name).map(|kept| &*kept.value).or_else(|| job.req.get(name))?;
        Some(shown(&read(&sent(held, plain))?))
    };
    let changed: Document = part(whole, "changed")
        .into_iter()
        .filter(|(name, value)| {
            parts_changed.contains_key(name) || was_sent(name).as_deref() != Some(shown(value).as_str())
        })
        .collect();
    let mut answer = part(whole, "answer");
    let made = job.res.get("output").filter(|output| matches!(output, Bson::Document(_) | Bson::Array(_)));
    if let (Some(made), Some(came_back), false) = (made, answer.get("output"), parts_answer.contains_key("output"))
        && read(&sent(made, plain)).is_some_and(|made| shown(&made) == shown(came_back))
    {
        answer.remove("output");
    }
    let mut left = whole.clone();
    left.insert("changed", changed);
    left.insert("answer", answer);
    left
}

// ───────────────────────────────────────── the frames which pass ─────────────────────────────────────────

/// What the link logs every frame as, when it is asked to.
const FRAMES: &str = "am_sandbox::frames";

/// What passes on the link of a test : every frame it writes and hears, as the text the link logs it as. Whoever
/// reaches the runner (a process of this machine, a sandbox), the test sees the bytes of a `done`.
#[derive(Clone, Default)]
struct Tap {
    frames: Arc<parking_lot::Mutex<Vec<String>>>,
}

impl Tap {
    /// The frames which passed since the last time, in their order : `→ ` before what the link wrote, `← ` before
    /// what it heard.
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.frames.lock())
    }
}

/// The text of a log entry.
struct Said(String);

impl tracing::field::Visit for Said {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.0 = format!("{value:?}");
        }
    }
}

impl tracing::Subscriber for Tap {
    fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
        metadata.target() == FRAMES
    }

    fn new_span(&self, _span: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }

    fn record(&self, _span: &tracing::span::Id, _values: &tracing::span::Record<'_>) {}

    fn record_follows_from(&self, _span: &tracing::span::Id, _follows: &tracing::span::Id) {}

    fn event(&self, event: &tracing::Event<'_>) {
        let mut said = Said(String::new());
        event.record(&mut said);
        self.frames.lock().push(said.0);
    }

    fn enter(&self, _span: &tracing::span::Id) {}

    fn exit(&self, _span: &tracing::span::Id) {}
}

/// The frames the link wrote to ask for a run, among the ones which passed.
fn runs_sent(frames: &[String]) -> Vec<&str> {
    frames
        .iter()
        .filter_map(|frame| frame.strip_prefix("→ "))
        .filter(|frame| frame.starts_with('=') || frame.starts_with(r#"{"t":"run""#))
        .collect()
}

/// The answers of runs the link heard, among the frames which passed : however they are written.
fn dones_heard(frames: &[String]) -> Vec<&str> {
    frames
        .iter()
        .filter_map(|frame| frame.strip_prefix("← "))
        .filter(|frame| matches!(am_sandbox::kind_and_id(frame.as_bytes()), Some(("done", _))))
        .collect()
}

/// What the code printed, from the frames which carried it.
fn printed_in(frames: &[String]) -> String {
    let mut printed = String::new();
    for frame in frames.iter().filter_map(|frame| frame.strip_prefix("← ")).filter(|frame| frame.starts_with('{')) {
        if let Some(Bson::Document(message)) = read(frame)
            && message.get_str("t").ok() == Some("out")
        {
            printed.push_str(message.get_str("text").unwrap_or_default());
        }
    }
    printed
}

/// How a frame starts : what a failure shows of it.
fn start_of(frame: &str) -> String {
    let cut: String = frame.chars().take(240).collect();
    if cut.len() < frame.len() { format!("{cut}…") } else { cut }
}

/// Whether an answer is `g.res` as its runner made it, with nothing the code left in it.
fn holds_nothing(answer: &Document) -> bool {
    let lists = ["errors", "warnings", "logs"].iter().all(|name| answer.get_array(name).is_ok_and(Vec::is_empty));
    let objects = ["shared", "headers"].iter().all(|name| answer.get_document(name).is_ok_and(Document::is_empty));
    answer.len() == 5 && lists && objects
}

/// What the bytes of a `done` have to be for the server to read it without reading all of it, and are not.
fn done_differences(frame: &str, plain: bool) -> Vec<String> {
    let bytes = frame.as_bytes();
    let mut found = Vec::new();
    if !matches!(am_sandbox::head(bytes), Some(("done", _))) {
        found.push(format!("the done does not start with {{\"t\":\"done\",\"id\":<digits>, : {}", start_of(frame)));
    }
    let Some(members) = am_sandbox::members(bytes) else {
        found.push(format!("the done is no object : {}", start_of(frame)));
        return found;
    };
    let text = |name: &str| {
        members
            .iter()
            .find(|(member, _)| *member == name.as_bytes())
            .map(|(_, text)| String::from_utf8_lossy(text).into_owned())
    };
    // A run which ran nothing says only why.
    if text("missing").is_some() {
        return found;
    }
    let names: Vec<String> = members.iter().map(|(name, _)| String::from_utf8_lossy(name).into_owned()).collect();
    if names != ["t", "id", "req", "res", "plain"] {
        found.push(format!(
            "the members of the done are {} and not t, id, req, res, plain : {}",
            names.join(", "),
            start_of(frame)
        ));
    }
    let said_plain = if plain { "true" } else { "false" };
    if text("plain").as_deref() != Some(said_plain) {
        found.push(format!(
            "the done of a run which {} plain says \"plain\":{} : {}",
            if plain { "was" } else { "was not" },
            text("plain").unwrap_or_else(|| "nothing".to_owned()),
            start_of(frame)
        ));
    }
    // What most runs answer is known by its text, and not read letter by letter : nothing changed, nothing left.
    if let Some(req) = text("req")
        && req != "{}"
        && matches!(read(&req), Some(Bson::Document(changed)) if changed.is_empty())
    {
        found.push(format!("nothing changed, and the done says \"req\":{req} and not \"req\":{{}}"));
    }
    if let Some(res) = text("res")
        && plain
        && !NOTHING_LEFT.contains(&res.as_str())
        && matches!(read(&res), Some(Bson::Document(answer)) if holds_nothing(&answer))
    {
        found.push(format!("the code left nothing in the answer, and the done says \"res\":{res} : neither of the two texts the server knows by heart ({} and {})", NOTHING_LEFT[0], NOTHING_LEFT[1]));
    }
    found
}

// ───────────────────────────────────────── the runs ─────────────────────────────────────────

/// What answers the calls of `g.sys` a case makes : each call the case names with what the case says, any other with
/// an error.
struct Answers {
    calls: Document,
    quiet: bool,
}

impl Calls for Answers {
    fn call<'a>(&'a self, api: &'a str, _args: Vec<Bson>, _there: Arc<dyn There>) -> BoxFuture<'a, Called> {
        Box::pin(async move {
            let Ok(answer) = self.calls.get_document(api) else {
                let error = doc! { "code": 500, "message": format!("The case does not answer g.sys.{api}.") };
                return Called { outcome: Err(vec![Bson::Document(error)]), logs: Vec::new(), written: None };
            };
            let logs = answer
                .get_array("logs")
                .map(|logs| logs.iter().filter_map(Bson::as_str).map(str::to_owned).collect())
                .unwrap_or_default();
            Called { outcome: Ok(value::read(answer.get("value").cloned().unwrap_or(Bson::Null))), logs, written: None }
        })
    }

    fn keeps_logs(&self) -> bool {
        !self.quiet
    }
}

/// The program of a language : its text, and the hash a runner keeps what it compiled of it under.
struct Program {
    text: String,
    hash: String,
}

/// A language, and where its program is.
struct Language {
    /// The folder below `tests/parts`.
    name: &'static str,
    /// The extension of its program.
    extension: &'static str,
    runtime: fn() -> Arc<dyn Runtime>,
}

impl Language {
    fn folder(&self) -> String {
        format!("{}/tests/parts/{}", env!("CARGO_MANIFEST_DIR"), self.name)
    }

    /// The program of the language. A language without one fails its test : it is held to nothing.
    fn program(&self) -> Program {
        let path = format!("{}/program.{}", self.folder(), self.extension);
        let text = std::fs::read_to_string(&path).unwrap_or_else(|error| {
            panic!("{} has no program for the cases of the run in parts : {path} can not be read ({error}). It is one piece of code which reads `g.req.params.case` and does what that case of tests/parts/cases.json says.", self.name)
        });
        Program::of(text)
    }
}

impl Program {
    fn of(text: String) -> Self {
        // (FNV-1a : a name for the text, the same every time.)
        let hash = text
            .bytes()
            .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3));
        Self { text, hash: format!("{hash:x}") }
    }
}

/// The runs of a case which are over : what each left, as the file of the cases says it, and the frames which passed
/// for them.
struct Over {
    left: Vec<Document>,
    frames: Vec<String>,
}

/// Runs a case : its runs together, as they are in flight together in a server. `prints` : how much its code is
/// expected to print.
///
/// # Errors
///
/// What a run failed with : its runner is gone, or did not answer in time.
async fn run_case(
    link: &Link,
    tap: &Tap,
    case: &Case,
    program: &Program,
    plain: bool,
    errors: Errors,
    prints: usize,
) -> Result<Over, String> {
    let jobs: Vec<Job> = case
        .runs
        .iter()
        .map(|run| {
            let codes = run
                .job
                .codes
                .iter()
                .map(|code| Code {
                    code: program.text.as_str().into(),
                    hash: Some(program.hash.clone()),
                    ..code.clone()
                })
                .collect();
            Job { plain, codes, ..run.job.clone() }
        })
        .collect();
    let calls = Arc::new(Answers { calls: case.calls.clone(), quiet: case.quiet });
    tap.take();
    let ran = futures_util::future::join_all(
        jobs.iter().map(|job| link.run(job, Arc::<Answers>::clone(&calls), Some(PATIENCE))),
    )
    .await;
    let mut frames = tap.take();
    // What the code printed comes in frames of its own, before the answer of its run. A runner which reads what its
    // code prints from a pipe may be late with it : what is expected is waited for, for a moment.
    for _ in 0..40 {
        if printed_in(&frames).len() >= prints {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
        frames.extend(tap.take());
    }
    let printed = if case.runs.len() == 1 { printed_in(&frames) } else { String::new() };
    let mut left = Vec::new();
    for ran in ran {
        let ran = ran.map_err(|error| error.to_string())?;
        left.push(left_of(&ran, &printed, plain, errors));
    }
    Ok(Over { left, frames })
}

/// Writes what the runs in parts left into the file of the cases : `expected` of each run, and `tagged` where a run
/// which is not plain left something else. Everything else in the file stays what it is.
fn record(file: &mut Document, left: &HashMap<(String, bool), Vec<Document>>) {
    let cases = file.get_array_mut("cases").expect("the cases");
    for case in cases.iter_mut().filter_map(Bson::as_document_mut) {
        let id = case.get_str("id").unwrap_or_default().to_owned();
        let Some(plain) = left.get(&(id.clone(), true)) else { continue };
        let tagged = left.get(&(id, false));
        let note = |run: &mut Document, at: usize| {
            let Some(expected) = plain.get(at) else { return };
            run.insert("expected", expected.clone());
            match tagged
                .and_then(|tagged| tagged.get(at))
                .filter(|tagged| !left_differences(tagged, expected).is_empty())
            {
                Some(tagged) => run.insert("tagged", tagged.clone()),
                None => run.remove("tagged"),
            };
        };
        match case.get_array_mut("runs") {
            Ok(runs) => {
                runs.iter_mut().filter_map(Bson::as_document_mut).enumerate().for_each(|(at, run)| note(run, at));
            }
            Err(_) => note(case, 0),
        }
    }
}

/// The members of a case in the order the file lists them : a case reads from what goes in to what comes out.
const MEMBERS_OF_A_CASE: [&str; 21] = [
    "id",
    "name",
    "code",
    "does",
    "in_parts_only",
    "request",
    "over",
    "order",
    "admin_path",
    "res",
    "pieces",
    "quiet",
    "keeps_output",
    "classes_version",
    "kept",
    "kept_text",
    "calls",
    "errors",
    "runs",
    "expected",
    "tagged",
];

/// How a member of the file is laid out.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lay {
    /// On one line, as the server writes JSON : what a person compares with what a runner wrote.
    Line,
    /// A line for each of its members.
    Open,
    /// A line for each of its members, each of which is open as well : the cases, the runs of a case.
    OpenTwice,
}

fn lay_of(name: &str) -> Lay {
    match name {
        "about" | "requests" | "expected" | "tagged" => Lay::Open,
        "cases" | "runs" => Lay::OpenTwice,
        _ => Lay::Line,
    }
}

fn lay(out: &mut String, value: &Bson, how: Lay, depth: usize) {
    let indent = |depth: usize| "  ".repeat(depth);
    let inner = if how == Lay::OpenTwice { Some(Lay::Open) } else { None };
    match value {
        Bson::Document(object) if how != Lay::Line && !object.is_empty() => {
            // The known members of a case first, in their order : then what else there is.
            let mut names: Vec<&String> = object.keys().collect();
            names.sort_by_key(|name| {
                MEMBERS_OF_A_CASE.iter().position(|known| known == name).unwrap_or(MEMBERS_OF_A_CASE.len())
            });
            out.push_str("{\n");
            for (at, name) in names.iter().enumerate() {
                let _ = write!(out, "{}{}: ", indent(depth + 1), shown(&Bson::String((*name).clone())));
                lay(out, &object[name.as_str()], inner.unwrap_or_else(|| lay_of(name)), depth + 1);
                out.push_str(if at + 1 < names.len() { ",\n" } else { "\n" });
            }
            let _ = write!(out, "{}}}", indent(depth));
        }
        Bson::Array(items) if how != Lay::Line && !items.is_empty() => {
            out.push_str("[\n");
            for (at, item) in items.iter().enumerate() {
                out.push_str(&indent(depth + 1));
                lay(out, item, inner.unwrap_or(Lay::Line), depth + 1);
                out.push_str(if at + 1 < items.len() { ",\n" } else { "\n" });
            }
            let _ = write!(out, "{}]", indent(depth));
        }
        other => out.push_str(&shown(other)),
    }
}

/// The file of the cases as it is kept : a line for everything a person compares (a request, what is expected of it),
/// so that what changes of what a runner leaves changes one line.
fn written(file: &Document) -> String {
    let mut out = String::new();
    out.push_str("{\n");
    for (at, (name, value)) in file.iter().enumerate() {
        let _ = write!(out, "  {}: ", shown(&Bson::String(name.clone())));
        lay(&mut out, value, lay_of(name), 1);
        out.push_str(if at + 1 < file.len() { ",\n" } else { "\n" });
    }
    out.push_str("}\n");
    out
}

/// Holds the runner of a link to every case of a language. Gives what differs, when something does.
async fn hold(language: &Language, runtime: &str, program: &Program, link: &Link, tap: &Tap) -> Vec<String> {
    let mut file = read_cases();
    let hello = link.hello().clone();
    let mut failures = Vec::new();
    // A runner takes a run in parts when it said so. Two switches send every run as one object all the same
    // (`AM_RUNNER_PARTS=0` to the runner, `AM_SANDBOX_PARTS=0` to this process) : the cases are held then as the one
    // object they come as.
    let said = |name: &str| std::env::var(name).is_ok_and(|said| said == "0");
    // A runner which handed its pipe to its agent (an image with the core, `AM_TEST_SANDBOX_CORE`) is given each run
    // as one text by the core : a run in parts is for a runner which reads its own input. It is held to the cases as
    // the one object they come as, too.
    let through_its_agent = hello.agent.is_some();
    if !link.in_parts() && !said("AM_RUNNER_PARTS") && !said("AM_SANDBOX_PARTS") && !through_its_agent {
        return vec![format!(
            "the runner of {} ({}) did not say `parts` in its hello : it takes no run in parts, and is held to nothing here",
            language.name, hello.runtime
        )];
    }
    let forms: &[bool] = &[true, false];
    let recording = std::env::var_os("AM_TEST_PARTS_RECORD").is_some()
        && language.name == RECORDED_FROM
        && runtime == "node"
        && link.in_parts();
    let mut in_parts: HashMap<(String, bool), Vec<Document>> = HashMap::new();
    'passes: for whole in [false, true] {
        if whole {
            if recording {
                record(&mut file, &in_parts);
                std::fs::write(cases_file(), written(&file)).expect("the file of the cases");
                eprintln!(
                    "parts : what the runner of JavaScript ({}) left of {} runs was written to {}",
                    hello.runtime,
                    in_parts.values().map(Vec::len).sum::<usize>(),
                    cases_file()
                );
            }
            link.without_parts();
        } else if !link.in_parts() {
            continue;
        }
        let way = if whole { "as one object" } else { "in parts" };
        for &plain in forms {
            for case in Case::all(&file) {
                if (whole && case.in_parts_only) || (!plain && case.plain_only) {
                    continue;
                }
                let about = format!(
                    "{} {} ({}), {way}{}",
                    language.name,
                    case.id,
                    case.name,
                    if plain { "" } else { ", not plain" }
                );
                let errors = case.errors;
                let expected: Vec<Option<Document>> =
                    (0..case.runs.len()).map(|run| case.expected_of(run, plain)).collect();
                let prints = expected
                    .iter()
                    .flatten()
                    .filter_map(|expected| expected.get_str("printed").ok())
                    .map(str::len)
                    .max()
                    .unwrap_or(0);
                let ran = match run_case(link, tap, &case, program, plain, errors, prints).await {
                    Ok(ran) => ran,
                    Err(error) => {
                        failures.push(format!("{about} : {error}. The cases after it were not run."));
                        break 'passes;
                    }
                };
                // The frames : every run went the way it was meant to, and each was answered once.
                let (sent, dones) = (runs_sent(&ran.frames), dones_heard(&ran.frames));
                if sent.len() != case.runs.len() || sent.iter().any(|frame| frame.starts_with('=') == whole) {
                    failures.push(format!(
                        "{about} : {} runs were sent, and they were to go {way} : {}",
                        sent.len(),
                        sent.iter().map(|frame| start_of(frame)).collect::<Vec<_>>().join(" | ")
                    ));
                }
                if dones.len() != case.runs.len() {
                    failures.push(format!(
                        "{about} : {} runs were answered with {} frames",
                        case.runs.len(),
                        dones.len()
                    ));
                }
                for done in dones {
                    let differences = done_differences(done, plain);
                    if !differences.is_empty() {
                        failures.push(format!("{about}, the bytes of its done :\n    {}", differences.join("\n    ")));
                    }
                }
                for (run, left) in ran.left.iter().enumerate() {
                    let about = if case.runs.len() == 1 { about.clone() } else { format!("{about}, run {}", run + 1) };
                    let job = &case.runs[run].job;
                    let wanted = expected[run].clone();
                    // The run in parts is held against what is expected, and the one object against the run in parts
                    // (against what is expected when no run went in parts).
                    let of_parts =
                        in_parts.get(&(case.id.clone(), plain)).and_then(|left| left.get(run)).filter(|_| whole);
                    let other = if of_parts.is_some() { "what the run in parts left" } else { "what is expected" };
                    let Some(held_against) = of_parts.cloned().or(wanted) else {
                        if !recording {
                            failures.push(format!("{about} : the case says nothing of what is expected. It is recorded with AM_TEST_PARTS_RECORD=1 cargo test -p am-sandbox --test parts -- javascript_on_node"));
                        }
                        continue;
                    };
                    let left = if whole { as_parts_leave_it(left, &held_against, job, plain) } else { left.clone() };
                    let differences = left_differences(&left, &held_against);
                    if !differences.is_empty() && (whole || !recording) {
                        failures.push(format!("{about}, against {other} :\n    {}", differences.join("\n    ")));
                    }
                }
                if !whole {
                    in_parts.insert((case.id.clone(), plain), ran.left);
                }
            }
        }
    }
    failures
}

/// Every case, with the program of a language, on the runner of a runtime.
async fn holds_to_the_run_in_parts(language: &Language) {
    let program = language.program();
    let runtime = (language.runtime)();
    // Every frame of the link of this test is seen : the tasks of a link run on the thread of its test.
    let tap = Tap::default();
    let _seen = tracing::subscriber::set_default(tap.clone());
    let Some(reached) = reach(&runtime).await else { return };
    let failures = hold(language, runtime.name(), &program, reached.link(), &tap).await;
    reached.leave().await;
    assert!(
        failures.is_empty(),
        "{} on {} : {} things are not what they have to be.\n\n{}\n",
        language.name,
        runtime.name(),
        failures.len(),
        failures.join("\n\n")
    );
}

#[tokio::test]
async fn javascript_on_node_holds_to_the_run_in_parts() {
    holds_to_the_run_in_parts(&Language {
        name: "javascript",
        extension: "js",
        runtime: || Arc::new(am_sandbox::Node),
    })
    .await;
}

#[tokio::test]
async fn javascript_on_bun_holds_to_the_run_in_parts() {
    holds_to_the_run_in_parts(&Language { name: "javascript", extension: "js", runtime: || Arc::new(am_sandbox::Bun) })
        .await;
}

#[tokio::test]
async fn javascript_on_deno_holds_to_the_run_in_parts() {
    holds_to_the_run_in_parts(&Language {
        name: "javascript",
        extension: "js",
        runtime: || Arc::new(am_sandbox::Deno),
    })
    .await;
}

/// The file of the cases itself : every case says what goes in and what is expected, and is kept in the layout a
/// recording gives it.
#[test]
fn the_cases_say_what_is_expected_of_every_run() {
    let file = read_cases();
    let cases = Case::all(&file);
    let listed = file.get_array("cases").expect("the cases");
    assert_eq!(cases.len(), listed.len());
    let mut ids: Vec<&str> = cases.iter().map(|case| case.id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), cases.len(), "two cases have one id");
    for (case, listed) in cases.iter().zip(listed.iter().filter_map(Bson::as_document)) {
        let id = &case.id;
        assert!(
            !case.name.is_empty() && listed.get_str("code").is_ok_and(|code| !code.is_empty()),
            "{id} says what it is about, and what its code does"
        );
        // A case which is not for both ways a run goes says why.
        assert!(
            !case.in_parts_only || listed.get_str("in_parts_only").is_ok_and(|why| !why.is_empty()),
            "{id} : `in_parts_only` says why"
        );
        // What is expected of every run : the parts which came back, and the answer.
        for (run, of) in case.runs.iter().enumerate() {
            let expected = of.expected.as_ref().unwrap_or_else(|| panic!("{id}, run {} : nothing is expected. It is recorded with AM_TEST_PARTS_RECORD=1 cargo test -p am-sandbox --test parts -- javascript_on_node", run + 1));
            for form in [Some(expected), of.tagged.as_ref()].into_iter().flatten() {
                assert!(form.get_document("changed").is_ok() && form.get_document("answer").is_ok(), "{id} : {form}");
            }
            // The program finds in `params` the case whose code it is to run : this one, or the one it names.
            let does = listed.get_str("does").unwrap_or(id);
            assert!(cases.iter().any(|other| other.id == does), "{id} : `does` names {does}, which is no case");
            assert_eq!(
                of.job.req.get_document("params").ok().and_then(|params| params.get_str("case").ok()),
                Some(does),
                "{id}"
            );
        }
    }
    // A recording writes the file in its layout : written by hand in another one, it would change on every recording.
    let kept = std::fs::read_to_string(cases_file()).expect("the file of the cases");
    assert!(
        kept == written(&file),
        "tests/parts/cases.json is not in the layout a recording writes it in : record it again (AM_TEST_PARTS_RECORD=1 cargo test -p am-sandbox --test parts -- javascript_on_node)"
    );
}

/// What the suite itself decides : how two runs are compared, and what is asked of the bytes of a `done`.
#[test]
fn what_differs_is_found_and_what_does_not_matter_is_not() {
    let object = |text: &str| match read(text) {
        Some(Bson::Document(object)) => object,
        other => panic!("{text} : {other:?}"),
    };
    // The names of the parts in any order, and a number as the number it is.
    assert_eq!(
        differences("x", &object(r#"{"b":2.0,"a":{"k":[1,1e2]}}"#), &object(r#"{"a":{"k":[1.0,100]},"b":2}"#)),
        Vec::<String>::new()
    );
    // Inside a part the order counts, and so does every value.
    assert_eq!(differences("x", &object(r#"{"a":{"k":1,"l":2}}"#), &object(r#"{"a":{"l":2,"k":1}}"#)).len(), 1);
    assert_eq!(differences("x", &object(r#"{"a":1}"#), &object(r#"{"a":1,"b":null}"#)).len(), 1);
    assert_eq!(differences("x", &object(r#"{"a":1,"b":null}"#), &object(r#"{"a":1}"#)).len(), 1);
    assert_eq!(differences("x", &object(r#"{"a":"1"}"#), &object(r#"{"a":1}"#)).len(), 1);

    // What a run which is one object may leave more than the run in parts : a part as it was sent, and what an API
    // made. Nothing else.
    let job = Job {
        req: object(r#"{"body":{"a":1},"query":{"find":{}}}"#),
        res: object(r#"{"errors":[],"output":[{"id":1}]}"#),
        ..Job::default()
    };
    let in_parts = object(r#"{"changed":{"query":{"find":{"a":1}}},"answer":{"errors":[],"shared":{}}}"#);
    let whole = object(
        r#"{"changed":{"body":{"a":1},"query":{"find":{"a":1}}},"answer":{"errors":[],"output":[{"id":1}],"shared":{}}}"#,
    );
    assert_eq!(left_differences(&as_parts_leave_it(&whole, &in_parts, &job, true), &in_parts), Vec::<String>::new());
    let other_part =
        object(r#"{"changed":{"body":{"a":2},"query":{"find":{"a":1}}},"answer":{"errors":[],"shared":{}}}"#);
    assert_eq!(left_differences(&as_parts_leave_it(&other_part, &in_parts, &job, true), &in_parts).len(), 1);
    let other_output =
        object(r#"{"changed":{"query":{"find":{"a":1}}},"answer":{"errors":[],"output":[{"id":2}],"shared":{}}}"#);
    assert_eq!(left_differences(&as_parts_leave_it(&other_output, &in_parts, &job, true), &in_parts).len(), 1);
    // The other way round it is a difference : what the run in parts left, the one object has to leave too.
    assert_eq!(left_differences(&as_parts_leave_it(&in_parts, &whole, &job, true), &whole).len(), 2);

    // The errors an engine words are compared by their code, and by having a message.
    let mut answer = object(
        r#"{"errors":[{"code":500,"message":"Converting circular structure to JSON","stack":["a","b"]},{"code":500,"message":""},{"code":400}],"logs":[]}"#,
    );
    compared_errors(&mut answer, Errors::Code);
    assert_eq!(
        shown(&Bson::Document(answer)),
        r#"{"errors":[{"code":500},{"code":500,"message":""},{"code":400,"message":null}],"logs":[]}"#
    );
    let mut answer = object(r#"{"errors":[{"code":500,"message":"a text","value":{"line":3}}]}"#);
    compared_errors(&mut answer, Errors::CodeAndMessage);
    assert_eq!(shown(&Bson::Document(answer)), r#"{"errors":[{"code":500,"message":"a text"}]}"#);

    // The bytes of a `done`.
    let nothing = NOTHING_LEFT[0];
    let good = format!(r#"{{"t":"done","id":12,"req":{{}},"res":{nothing},"plain":true}}"#);
    assert_eq!(done_differences(&good, true), Vec::<String>::new());
    assert_eq!(
        done_differences(
            r#"{"t":"done","id":12,"req":{"query":{}},"res":{"errors":[],"output":1,"shared":{},"headers":{},"warnings":[],"logs":[]},"plain":true}"#,
            true
        ),
        Vec::<String>::new()
    );
    assert_eq!(done_differences(r#"{"t":"done","id":12,"missing":"classes"}"#, true), Vec::<String>::new());
    assert_eq!(
        done_differences(r#"{"t":"done","id":12,"req":{},"res":{"errors":[]},"plain":false}"#, false),
        Vec::<String>::new()
    );
    for (bad, why) in [
        (good.replacen(r#"{"t":"done","id":12,"#, r#"{"id":12,"t":"done","#, 1), "another start, and another order"),
        (good.replacen(r#""id":12"#, r#""id":"12""#, 1), "an id which is a text"),
        (good.replacen(r#""req":{}"#, r#""req":{ }"#, 1), "a space in a request nothing changed of"),
        (good.replacen(r#","plain":true"#, "", 1), "a plain run which does not say so"),
        (
            good.replacen(nothing, r#"{"errors":[],"headers":{},"logs":[],"shared":{},"warnings":[]}"#, 1),
            "nothing left, its names sorted",
        ),
        (
            good.replacen(nothing, r#"{"errors": [],"shared":{},"headers":{},"warnings":[],"logs":[]}"#, 1),
            "nothing left, with a space",
        ),
    ] {
        assert!(!done_differences(&bad, true).is_empty(), "{why} : {bad}");
    }
}
