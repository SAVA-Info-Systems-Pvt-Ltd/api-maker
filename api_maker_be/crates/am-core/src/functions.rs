//! The functions a schema has for its columns (`validatorFun`, `conversionFun`, `defaultFun`).
//!
//! A schema keeps such a function as its text. It is code of the account, so it does not run in the backend :
//! the runner of the language schemas are written in is asked to call it ([`There`], `function`). For a
//! request which arrived that is the runner of a sandbox of the account. For a call code made it is the runner
//! that code runs in : the Node.js backend serves such a call right where the code is, and its functions with it.
//!
//! The agent of a sandbox answers the calls of the code of its runner where that code runs, and the functions with
//! them : its runner calls them. A call never goes back to the server for them.
//!
//! The Node.js backend calls these functions inside its own process when a request arrives, where they reach
//! whatever the backend reaches. Here they reach what the code of their account reaches, and a function which
//! does not come back ends with its sandbox, not with the backend.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use am_sandbox::{There, Wrong};
use am_value::js::value::to_text;
use am_value::json::write_string;
use bson::{Bson, Document};
use futures_util::future::BoxFuture;

use crate::app::App;
use crate::code;
use crate::error::{Exception, Outcome, Thrown};
use crate::instance::to_row::{Call, Called, Functions, Together};
use crate::request::Common;

/// Where the functions of schemas run for one request.
#[derive(Default)]
pub struct Place {
    /// The place the code runs in which made the request, for a call of code.
    there: Option<Arc<dyn There>>,
    /// The runner which is asked, once a function was called.
    reached: tokio::sync::OnceCell<Reached>,
    /// How long the request waited for that runner, in milliseconds.
    waited_ms: AtomicU64,
}

/// The runner the functions of a request are called in.
enum Reached {
    /// The one of the code which made the request.
    There(Arc<dyn There>),
    /// The one of a sandbox of the account.
    Sandbox(am_sandbox::Reached),
}

impl std::fmt::Debug for Place {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Place")
            .field("of_code", &self.there.is_some())
            .field("reached", &self.reached.initialized())
            .field("waited_ms", &self.waited_ms())
            .finish()
    }
}

impl Place {
    /// The place for a request : `there` is where the code runs which made it, for a call of code.
    #[must_use]
    pub fn of(there: Option<Arc<dyn There>>) -> Self {
        Self { there, ..Self::default() }
    }

    /// Where the code runs which made the request, for a call of code : what is done for the request is done
    /// for that code.
    #[must_use]
    pub fn there(&self) -> Option<Arc<dyn There>> {
        self.there.clone()
    }

    /// How long the request waited for the runner of its functions, in milliseconds : for a sandbox to be
    /// there. That is no time its API took.
    #[must_use]
    pub fn waited_ms(&self) -> u64 {
        self.waited_ms.load(Ordering::Relaxed)
    }
}

/// What calls the functions of a schema for a request : `headers` are the ones of the request (how long its
/// code may take, which sandboxes it asks for).
pub(crate) struct OfRequest<'a> {
    pub app: &'a Arc<App>,
    pub am: &'a Common,
    pub headers: &'a Document,
}

impl Functions for OfRequest<'_> {
    fn call<'a>(&'a self, call: Call<'a>) -> BoxFuture<'a, Outcome<Called>> {
        Box::pin(self.called(call))
    }
}

impl OfRequest<'_> {
    async fn called(&self, call: Call<'_>) -> Outcome<Called> {
        match self.ask("function", written(&call)).await? {
            Ok(answer) => Ok(read(answer)),
            Err(wrong) => not_called(wrong),
        }
    }

    /// Asks the runner of the functions of the request to do something, for as long as the code of the request
    /// may take.
    async fn ask(&self, what: &str, of: Vec<u8>) -> Outcome<Result<Bson, Wrong>> {
        let timeout_ms = code::timeout_of(self.app, self.headers);
        let reached = self.am.functions.reached.get_or_try_init(|| self.reach(timeout_ms)).await?;
        let patience = Duration::from_millis(timeout_ms.max(1));
        let there = match reached {
            Reached::There(there) => there,
            Reached::Sandbox(reached) => reached.there(),
        };
        match tokio::time::timeout(patience, there.ask_written(what, of)).await {
            Ok(told) => Ok(told),
            Err(_) => {
                // A function which does not come back may hold its runner, and every run on it : the runner takes no
                // more runs, and ends once the runs on it are over.
                if let Reached::Sandbox(reached) = reached {
                    self.app.sandboxes.give_up(reached).await;
                }
                Err(code::could_not_run(&am_sandbox::Error::TimedOut(timeout_ms), timeout_ms))
            }
        }
    }

    /// The runner the functions of the request are called in.
    async fn reach(&self, timeout_ms: u64) -> Outcome<Reached> {
        let place = &self.am.functions;
        let sandboxes = &self.app.sandboxes;
        // The functions of a schema are JavaScript : only a runner of JavaScript knows what to do with them. The runner
        // of the code which asked is used when it is one.
        let is_javascript = |runtime: &str| {
            sandboxes.runtimes().get(runtime).is_some_and(|runtime| runtime.family() == am_sandbox::Family::JavaScript)
        };
        if let Some(there) = &place.there
            && is_javascript(there.runtime())
        {
            return Ok(Reached::There(Arc::clone(there)));
        }
        let account = crate::sandbox_env::account_of(
            self.app,
            &self.am.user,
            Some(self.headers),
            am_sandbox::Family::JavaScript,
            None,
            None,
        )?;
        let reached = sandboxes.reach(&account).await.map_err(|error| code::could_not_run(&error, timeout_ms))?;
        let waited = u64::try_from(reached.waited.as_millis()).unwrap_or(u64::MAX);
        place.waited_ms.fetch_add(waited, Ordering::Relaxed);
        Ok(Reached::Sandbox(reached))
    }
}

/// What went wrong where the function runs, as the outcome of its call.
fn not_called(wrong: Wrong) -> Outcome<Called> {
    match wrong {
        // What was thrown as a list has no message.
        Wrong::Errors(_) => Ok(Called::Threw(Bson::Undefined)),
        // The function was not called : the runner is gone, or what the function threw could not be read.
        Wrong::Exception { message, stack } => Err(Thrown::from(Exception { message, stack, fields: Document::new() })),
    }
}

/// The calls of the functions of many rows, made together : the rows of a request are converted side by side,
/// and what they ask for at the same time is one message to the runner, which calls one function after the
/// other. A call costs the way to the runner and back; this way the rows share it.
pub(crate) struct Calls<'a> {
    of: OfRequest<'a>,
    waiting: parking_lot::Mutex<Vec<Waiting>>,
}

/// A call which waits to be made.
struct Waiting {
    /// The call as the runner reads it.
    written: Vec<u8>,
    /// Who asked for it.
    tell: tokio::sync::oneshot::Sender<Outcome<Called>>,
}

impl<'a> Calls<'a> {
    pub(crate) fn new(of: OfRequest<'a>) -> Self {
        Self { of, waiting: parking_lot::Mutex::default() }
    }

    async fn made(&self) {
        let waiting = std::mem::take(&mut *self.waiting.lock());
        if waiting.is_empty() {
            return;
        }
        let mut of = Vec::with_capacity(waiting.iter().map(|call| call.written.len() + 1).sum::<usize>() + 16);
        of.extend_from_slice(br#"{"calls":["#);
        for (position, call) in waiting.iter().enumerate() {
            if position > 0 {
                of.push(b',');
            }
            of.extend_from_slice(&call.written);
        }
        of.extend_from_slice(b"]}");
        let answers = match self.of.ask("functions", of).await {
            Ok(Ok(Bson::Array(answers))) if answers.len() == waiting.len() => answers,
            // Nothing was called for anybody.
            other => {
                let thrown = match other {
                    Err(thrown) => thrown,
                    Ok(Err(Wrong::Exception { message, stack })) => {
                        Thrown::from(Exception { message, stack, fields: Document::new() })
                    }
                    Ok(_) => Thrown::exception("The runner did not answer the calls of the functions of the schema."),
                };
                for call in waiting {
                    let _ = call.tell.send(Err(thrown.clone()));
                }
                return;
            }
        };
        for (call, answer) in waiting.into_iter().zip(answers) {
            let _ = call.tell.send(read_one(answer));
        }
    }
}

impl Functions for Calls<'_> {
    fn call<'a>(&'a self, call: Call<'a>) -> BoxFuture<'a, Outcome<Called>> {
        let (tell, told) = tokio::sync::oneshot::channel();
        self.waiting.lock().push(Waiting { written: written(&call), tell });
        Box::pin(async move {
            told.await.unwrap_or_else(|_| Err(Thrown::exception("A function of the schema was not called.")))
        })
    }
}

impl Together for Calls<'_> {
    fn has_waiting(&self) -> bool {
        !self.waiting.lock().is_empty()
    }

    fn make(&self) -> BoxFuture<'_, ()> {
        Box::pin(self.made())
    }

    fn as_functions(&self) -> &dyn Functions {
        self
    }
}

/// The answer of one of the calls which were made together : a call which failed as a whole says so in its
/// place.
fn read_one(answer: Bson) -> Outcome<Called> {
    if let Bson::Document(answer) = &answer
        && let Some(Bson::Document(failed)) = answer.get("failed")
    {
        return Err(Thrown::from(Exception {
            message: failed.get("message").map(to_text).unwrap_or_default(),
            stack: failed.get_str("stack").ok().map(str::to_owned),
            fields: Document::new(),
        }));
    }
    Ok(read(answer))
}

/// A call as the runner reads it : nothing of the row is copied to be sent.
fn written(call: &Call<'_>) -> Vec<u8> {
    // `'return ' + funcJSON.code` : whatever the schema has there, as the text JavaScript makes of it.
    let part = |name: &str| {
        let part = call.function.as_document().and_then(|function| function.get(name));
        part.map_or_else(|| "undefined".to_owned(), to_text)
    };
    let mut out = Vec::with_capacity(512);
    out.extend_from_slice(br#"{"code":"#);
    write_string(&mut out, &part("code"));
    out.extend_from_slice(br#","hash":"#);
    write_string(&mut out, &part("hash"));
    out.extend_from_slice(br#","file":"#);
    write_string(&mut out, call.kind.file());
    out.extend_from_slice(br#","name":"#);
    write_string(&mut out, call.kind.name());
    match call.value {
        Some(value) => {
            out.extend_from_slice(br#","value":"#);
            am_sandbox::value::write(&mut out, value);
        }
        // A function which is called with the row only.
        None => out.extend_from_slice(br#","lone":true"#),
    }
    out.extend_from_slice(br#","data":"#);
    am_sandbox::value::write(&mut out, call.row);
    out.push(b'}');
    out
}

/// What the runner answered a call with.
fn read(answer: Bson) -> Called {
    let Bson::Document(mut answer) = answer else {
        return Called::Returned { output: Bson::Undefined, changed: Document::new(), removed: Vec::new() };
    };
    if answer.get("threw") == Some(&Bson::Boolean(true)) {
        return Called::Threw(answer.remove("message").unwrap_or(Bson::Undefined));
    }
    let changed = match answer.remove("changed") {
        Some(Bson::Document(changed)) => changed,
        _ => Document::new(),
    };
    let removed = match answer.remove("removed") {
        Some(Bson::Array(names)) => names
            .into_iter()
            .filter_map(|name| match name {
                Bson::String(name) => Some(name),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    Called::Returned { output: answer.remove("output").unwrap_or(Bson::Undefined), changed, removed }
}

#[cfg(test)]
mod tests {
    use bson::{bson, doc};

    use super::*;
    use crate::instance::to_row::Kind;

    fn text(call: &Call<'_>) -> String {
        String::from_utf8(written(call)).unwrap_or_default()
    }

    #[test]
    fn a_call_is_written_as_the_runner_reads_it() {
        let function = bson!({ "code": "(value) => value.trim()", "hash": "-12" });
        let row = bson!({ "name": " a ", "at": bson::DateTime::from_millis(5), "none": Bson::Undefined });
        let value = bson!(" a ");
        let call = Call { function: &function, kind: Kind::Conversion, value: Some(&value), row: &row };
        assert_eq!(
            text(&call),
            concat!(
                r#"{"code":"(value) => value.trim()","hash":"-12","file":"ConversionMain.ts","name":"conversionFunc","#,
                r#""value":" a ","data":{"name":" a ","at":{"$am":"d","v":5},"none":{"$am":"u"}}}"#
            )
        );
        // A default is made of the row alone, and a function which is no function is still called.
        let nothing = bson!(5);
        let call = Call { function: &nothing, kind: Kind::Default, value: None, row: &bson!({}) };
        assert_eq!(
            text(&call),
            r#"{"code":"undefined","hash":"undefined","file":"ConversionMain.ts","name":"defaultFun","lone":true,"data":{}}"#
        );
        let validator = Call { function: &function, kind: Kind::Validator, value: Some(&Bson::Undefined), row: &row };
        assert!(text(&validator).contains(r#""file":"ValidationMain.ts","name":"validatorFunc","value":{"$am":"u"}"#));
    }

    #[test]
    fn the_answer_of_a_call_is_read() {
        assert_eq!(
            read(bson!({ "output": "A", "changed": { "seen": true }, "removed": ["draft", 5] })),
            Called::Returned { output: bson!("A"), changed: doc! { "seen": true }, removed: vec!["draft".to_owned()] }
        );
        // A function which returned nothing.
        assert_eq!(
            read(bson!({ "output": Bson::Undefined })),
            Called::Returned { output: Bson::Undefined, changed: doc! {}, removed: Vec::new() }
        );
        assert_eq!(read(bson!({ "threw": true, "message": "no" })), Called::Threw(bson!("no")));
        // What was thrown had no message.
        assert_eq!(read(bson!({ "threw": true })), Called::Threw(Bson::Undefined));
        // One of the calls which were made together : it was made, or it failed as a whole.
        assert_eq!(read_one(bson!({ "threw": true, "message": "no" })), Ok(Called::Threw(bson!("no"))));
        let Err(Thrown::Exception(failed)) = read_one(bson!({ "failed": { "message": "gone", "stack": "at x" } }))
        else {
            panic!("an exception")
        };
        assert_eq!((failed.message.as_str(), failed.stack.as_deref()), ("gone", Some("at x")));
    }

    #[test]
    fn a_request_knows_where_its_functions_run() {
        let place = Place::of(None);
        assert!(place.there().is_none());
        assert_eq!(place.waited_ms(), 0);
        assert!(format!("{place:?}").contains("reached: false"));
    }
}
