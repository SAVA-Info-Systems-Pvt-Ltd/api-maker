//! The code of the accounts : hooks, custom APIs, the functions of schemas, schedulers, events, test cases.
//!
//! That code runs in a **runner** : a process of the language the code is written in, which hands the code `g`.
//! What the code asks of `g.sys` is answered by the agent of the runner, in the process of the runner (see « The
//! agent » below), wherever the runner runs. A runner without an agent passes every such call back to the backend
//! ([`Calls`]), where it is done : a run which collects coverage, a runner whose library was not found. The few things which have to happen where the code is (a request of HTTP the code asks for leaves from
//! its sandbox) the backend asks the runner to do ([`There`]).
//!
//! # Where a runner runs
//!
//! - On the machine of the backend, as a process of its own ([`native`]) : the code of an account which was
//!   marked to run that way (`runOnNativeProcess`). One runner per runtime, and one agent in it, for every account.
//! - In a container of the account ([`docker`]), whose program is the launcher `am_agent` (crate `am-agent`,
//!   [`agent`]) with the agent library of its language next to its runner : everything else. The server is never a
//!   file of a container.
//!
//! Both are reached through a [`Link`], and the backend can not tell them apart.
//!
//! # A new language
//!
//! A runtime is a [`Runtime`] : the files of its runner, the command which starts it, the image of Docker it runs in
//! and how packages are installed there. The runner itself is a program in that language which speaks the frames
//! below. Then one line in [`Runtimes::built_in`]. Nothing else in the backend names a runtime.
//!
//! # Where the sandboxes run
//!
//! A [`Host`] makes the images ready and starts the sandboxes : the engine of Docker ([`docker::DockerHost`]), or
//! agents of this process ([`LocalHost`]). The pools of sandboxes of the accounts ([`Sandboxes`]) are the same on
//! both.
//!
//! # The frames
//!
//! A runner reads frames from its standard input and writes frames to its standard output. A frame is 4 bytes
//! (the length, big endian) and that many bytes of UTF-8 JSON. What the code prints goes to the error output.
//!
//! | From | Frame | Meaning |
//! |---|---|---|
//! | backend | `{t:'hello', v}` | Who is there. Answered with `{t:'hello', v, runtime}`. |
//! | backend | `{t:'run', id, admin, adminPath, codes, req, res, plain?, classes?, classesVersion?}` | Run these pieces of code, one after the other, on one request. Answered with `{t:'done', id, req, res}` : the parts of `req` the code changed, and `res`. A runner which does not have the utility classes of the account in the state `classesVersion` names, and is given none, runs nothing and answers `{t:'done', id, missing:'classes'}`. |
//! | runner | `{t:'call', id, run, api, args}` | The code of run `run` called `g.sys.<api>` with `args`. |
//! | backend | `{t:'result', id, ok, value \| errors, logs}` | The answer of call `id`. |
//! | backend | `{t:'evict', admin}` | The utility classes of an account changed : forget them, and what was compiled with them. |
//! | backend | `{t:'ask', id, what, of}` | Do this where the code runs ([`There`]) : `http` is a request of HTTP which has to leave from the sandbox, `rows` hands rows which arrive to the function of the code which takes them, `function` calls a function a schema has for a column and `functions` several of them, one after the other, `types` reads the declarations of packages of the account for the code editors (`{directories:[{path, extArr}]}`, answered with the files by their names for the editors). Answered with `{t:'told', id, ok, value}`, or with `errors` (a list the code threw) or `exception` (`{message, stack}`) when it went wrong. |
//!
//! A runner serves many runs at once. Values keep their kind on the way ([`value`]) : a date arrives as a date,
//! `undefined` as `undefined`, the id of a document as an id. A run marked `plain` is the exception : its `req`
//! and `res` are plain JSON both ways ([`Job::plain`]).
//!
//! A runner which says `parts` in its `hello` is sent a run in another form : a frame which starts with `=`, with
//! every part of `req` as a text of its own after what the frame of a run says ([`Hello::parts`]). It reads a part
//! when its code does, and answers with a `done` as any other run.
//!
//! What a runner writes is read by `am_value::json`, which takes neither bytes which are no UTF-8, nor an escaped
//! half of a surrogate pair, nor anything nested deeper than 512. A `done` it does not take is an error of its run
//! (`The answer of the code could not be read`), never an answer which says that the code did nothing ; a `call` it
//! does not take is answered with an error, so that the code which made it does not wait for nothing.
//!
//! # The agent
//!
//! Every runner has the core of API Maker in its own process : the agent, a library the runner loads
//! ([`agent::CoreKind`]) : an addon of Node-API for Node.js, Bun
//! and Deno (crate `am-napi`), and a library of functions of C (`am-ffi`). That last one is the core (the crate `am-embed`),
//! once : the addon is a thin door to it, and a runner which loads the door has the core next to it. A runner
//! which has its library hands it the pipe when it starts, before it read a frame : the agent reads and writes the
//! pipe from then on. The runner says so when it says who it is (`agent` of its `hello`), and is then handed what
//! the backend is started with and what it runs in (`{t:'agent', brief, sandbox}`, answered with
//! `{t:'agent', ok}`) : the agent connects to the databases from where its runner is.
//!
//! The runner of a sandbox finds its library next to it, in the image ([`docker`]). A runner of this machine
//! ([`native`]) is handed the library of its kind built for this machine ([`native::Cores`], named by the variable
//! its language reads : [`agent::CoreKind::variable`]), and its agent is told that it is one (`native` of `sandbox`) :
//! it runs the code of every account which runs on this machine in its runtime, where the agent of a sandbox runs the
//! code of one account.
//!
//! From then on the code of a run still arrives as a `run` and leaves as a `done`, and what it asks of `g.sys` in
//! between is a call of a function of the agent : no `call` frame goes to the backend. The backend says with the
//! `category` of a `run` that the agent may answer its calls ([`Calls::category`]) : it says so for every run but
//! the ones of a test case and the ones which collect coverage.
//!
//! | From | Frame | Meaning |
//! |---|---|---|
//! | backend | `{t:'changed', collection?}` | API Maker's own data changed : the agent reads it again. It comes before the next run on the same pipe, so a run never meets what was there before a change this backend made. |
//! | backend | `{t:'settle', id}` | Finish what the calls the agent answered left behind (entries of the logs, what was counted). Answered with `{t:'settled', id}`. |
//! | agent | `{t:'call', id, run, api:'agent.…', args}` | What the agent can not do where it is, asked of its backend : code which does not run in its own runner (`agent.run`), a call for a database the sandbox does not reach (`agent.sys`). Answered with `result`, as a call of code. |
//!
//! A runner which keeps the code it was sent says so too (`refs` of its `hello`) : a piece of code then goes once with
//! a number (`ref`), and is that number from then on.

pub mod agent;
pub mod docker;
mod environment;
pub mod host;
pub mod house;
mod javascript;
mod link;
pub mod native;
pub mod permissions;
pub mod resources;
mod runtime;
mod sandbox;
pub mod sandboxes;
mod text;
pub mod through;
pub mod usage;
pub mod value;

use std::sync::Arc;

use bson::{Bson, Document};
use futures_util::future::BoxFuture;

pub use environment::{Environment, MARK_BASE_IMAGE, MARK_PACKAGES, MARK_RUNNER};
pub use host::{Builds, Host, LocalHost, Nowhere, Start, Started};
pub use javascript::{Bun, DENO_QUIET, DENO_VERSION, Deno, Node, TYPES_JS};
pub use link::{
    ASKED_BY_AGENT, HELD, Hello, IN_PARTS, Link, Printed, Reader, Writer, framed, head, kind_and_id, members,
    read_bytes, write_called,
};
pub use resources::{Needs, OutOfMemory, Resources, Told};
pub use runtime::{
    Family, How, Launch, NativeInstall, NativeStep, Package, Registry, Runtime, Runtimes, folder_of, install_one,
    launch_file, launch_file_with, quoted,
};
pub use sandbox::Sandbox;
pub use sandboxes::{
    Account, Agents, Brief, Config, Decision, Fresh, Inside, Output, Place, RanBy, Reached, SandboxInfo, Sandboxes,
    Starting, Taking, decide,
};
pub use text::Text;

/// The version of the frames. A runner of another version is not used.
pub const VERSION: i64 = 1;

/// One piece of code to run (`ICodeToRun`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Code {
    /// The category of the API it belongs to.
    pub api_category: String,
    /// The code, as its runner takes it : compiled JavaScript for what was written in TypeScript.
    pub code: Text,
    /// The hash of the code : what was compiled for it is kept. Absent for code which is being tried out.
    pub hash: Option<String>,
    /// The source map of the code : the lines of an error are the ones of the source then.
    pub source_map: Option<Text>,
    /// `pre_hook` or `post_hook`, and the name of the hook : named in the first line of an error.
    pub kind: Option<String>,
    #[allow(missing_docs, reason = "see kind")]
    pub name: Option<String>,
    /// The name the code runs under in its stack traces. `MainSandbox.ts` when absent.
    pub source_file: Option<String>,
    /// What this code returns does not end the run (the code of an API before its post hooks).
    pub do_not_return_on_output: bool,
}

/// What a runner is asked to run : the pieces of code, one after the other, on one request.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Job {
    /// The account the code belongs to : its id, and its path.
    pub admin: String,
    #[allow(missing_docs, reason = "see admin")]
    pub admin_path: String,
    /// The code.
    pub codes: Vec<Code>,
    /// `g.req` : the request as the code sees it (`ISandboxRequest`).
    pub req: Document,
    /// `g.res` : what was answered so far (`ISandboxResponse`).
    pub res: Document,
    /// The utility classes of the account, when the runner does not have them yet (or has others).
    pub classes: Option<Vec<Document>>,
    /// `g.req` and `g.res` go to the runner, and come back, as JSON has them : a date is a text, what is
    /// `undefined` is not there. That is what code in a sandbox of the Node.js backend sees, which is reached over
    /// JSON. Without it values keep their kind, as for code which runs inside the Node.js backend itself. What
    /// `g.sys` gives keeps its kind either way.
    pub plain: bool,
    /// A name for the state the utility classes of the account are in. A runner which has other ones, and is
    /// given none with the job, runs nothing and says so ([`Ran::missing_classes`]) : the job is sent again with
    /// the classes then. Without a name the runner uses what it has.
    pub classes_version: Option<String>,
    /// Parts of `g.req` which are kept ([`Kept`]) : `req` holds `null` under the name of each, where the part stands
    /// among the others, and what the part is comes from here.
    pub kept: Vec<Kept>,
    /// Who asks writes what the code answers with as it is : a list the code leaves as the `output` of `g.res` comes
    /// back as JSON ([`Ran::output`]), not as values made of it : the runner of JavaScript writes JSON as this server
    /// does ([`Hello::parts`]). The list of a plain run is the JSON it wrote ; the one of a run which is not plain,
    /// whose values say what they are, is written from its text as this server writes the values it stands for
    /// ([`value::read_text`]).
    pub keeps_output: bool,
}

/// A part of `g.req` which is the same for every request of its kind (who calls, with the groups it is in) : kept as
/// the value it is and as the JSON a plain run is sent. A run is written from there : nothing is copied, written
/// from its values or dropped for a request.
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    /// The name of the part in `g.req`.
    pub name: &'static str,
    /// What the part is.
    pub value: Arc<Bson>,
    /// The part as the JSON of a plain run (`am_value::json::write_bson`).
    pub plain: Arc<str>,
}

impl Kept {
    /// A part which is kept from now on.
    #[must_use]
    pub fn new(name: &'static str, value: Bson) -> Self {
        let mut plain = Vec::with_capacity(512);
        am_value::json::write_bson(&mut plain, &value);
        Self { name, value: Arc::new(value), plain: String::from_utf8(plain).unwrap_or_default().into() }
    }

    /// The kept part of a name, among the ones of a run.
    #[must_use]
    pub fn of<'a>(kept: &'a [Self], name: &str) -> Option<&'a Self> {
        // (One or two parts : nothing is looked up faster.)
        kept.iter().find(|part| part.name == name)
    }

    /// Puts the parts where they stand in `req`, as the values they are : for who needs `g.req` whole. Nothing is
    /// kept afterwards.
    pub fn fill(kept: &mut Vec<Self>, req: &mut Document) {
        for part in kept.drain(..) {
            if let Some(place) = req.get_mut(part.name) {
                *place = Arc::unwrap_or_clone(part.value);
            }
        }
    }
}

/// What a run left behind.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ran {
    /// The parts of the request the code changed, by their names.
    pub req: Document,
    /// `g.res` after the run : `output`, `errors`, `logs`, `headers`, `statusCode`, ... Of a run whose answer this
    /// server could not read : `errors` alone, with the one error which says so.
    pub res: Document,
    /// Nothing ran : the runner does not have the utility classes of the account in the state the job names.
    pub missing_classes: bool,
    /// The `output` of `g.res` as JSON, for a job which keeps it so ([`Job::keeps_output`]). `res` says `null` in its
    /// place.
    pub output: Option<KeptList>,
}

/// A list a run answered with, kept as JSON ([`Job::keeps_output`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeptList {
    /// The JSON of the list : as its runner wrote it, or as this server writes the values it stands for.
    pub json: Vec<u8>,
    /// How many items it holds.
    pub items: usize,
    /// The list as its runner wrote it, when its values say what they are ([`value`]) : who needs its items as values
    /// reads them from there, as the dates and ids they are. `None` when the JSON is what they are.
    pub tagged: Option<Vec<u8>>,
}

/// The answer of a call of `g.sys`.
#[derive(Debug, Clone, PartialEq)]
pub struct Called {
    /// What the call gives, or the errors it throws.
    pub outcome: Result<Bson, Vec<Bson>>,
    /// What the call logged : it goes to the logs of the run.
    pub logs: Vec<String>,
    /// What a call which succeeded gives, written already as JSON : rows straight from a database. The value of
    /// `outcome` is not looked at then.
    pub written: Option<Written>,
}

/// What a call gives, written already as JSON for the runner of its code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    /// The JSON.
    pub json: Vec<u8>,
    /// It is plain JSON, as a page of an SSR website reads it : a date is a text, what is `undefined` is not there.
    /// Else it is in the form which keeps the kinds of the values ([`value`]) : a date is an object with the one key
    /// `$am`.
    pub plain: bool,
}

impl Written {
    /// JSON which keeps the kinds of its values, as the runner of JavaScript reads it ([`value`]).
    #[must_use]
    pub fn tagged(json: Vec<u8>) -> Self {
        Self { json, plain: false }
    }
}

/// What the backend can ask of the place the code runs in while it answers a call of that code : what has to
/// happen there, and not where the backend is. A request of HTTP the code asks for leaves from its sandbox,
/// which reaches other machines than the backend does.
pub trait There: Send + Sync + std::fmt::Debug {
    /// The runtime of the runner which is asked (`node`, `bun`) : what is code itself (a function of a
    /// schema) can only be handed to a runner of its family of languages.
    fn runtime(&self) -> &str;

    /// Asks the runner of the code to do `what` (`http`, `rows`, `function`, `types`) with what that needs. Gives what
    /// the runner answers, or what went wrong there.
    fn ask<'a>(&'a self, what: &'a str, of: Bson) -> BoxFuture<'a, Result<Bson, Wrong>>;

    /// Whether the place reads plain JSON : nothing in what it is asked is tagged with `$am` (a page of an SSR
    /// website). A runner reads the form which keeps the kinds of the values.
    fn is_plain(&self) -> bool {
        false
    }

    /// [`There::ask`] with what it needs written already, in the form the runner reads ([`value::write`]) :
    /// nothing is copied to be sent.
    fn ask_written<'a>(&'a self, what: &'a str, of: Vec<u8>) -> BoxFuture<'a, Result<Bson, Wrong>> {
        let of = std::str::from_utf8(&of).ok().and_then(|text| am_value::json::parse(text).ok());
        self.ask(what, of.map_or(Bson::Null, value::read))
    }

    /// Whether [`There::ask_written`] hands what it is given to the runner as it is : the text is the message the
    /// runner reads, in its own form (plain JSON when [`There::is_plain`]). Rows straight from a database are then
    /// written once, in that form, and never made into values on the way. `false` : what is written is read back
    /// into values first, the way [`value::read`] reads it.
    fn takes_written(&self) -> bool {
        false
    }

    /// What the backend started the agent of this runner for ([`Link::start_agent`]) : kept by the backend when it
    /// started the agent, never read from what the runner says. `None` : the backend started no agent in this runner.
    fn agent(&self) -> Option<&AgentOf> {
        None
    }

    /// The request is over whose code ran here as `run`, and left a transaction open in the agent of this runner
    /// ([`Calls::left_open_there`]).
    fn is_over(&self, run: u64) {
        let _ = run;
    }
}

/// What the backend started the agent of a runner for ([`Link::start_agent`]) : the account of its sandbox, or every
/// account for a runner of this machine ([`native`]). The backend answers what the agent asks for that account only.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AgentOf {
    /// The id of the account the sandbox of the runner belongs to. Empty for a runner of this machine.
    pub account: String,
    /// The runner is one of this machine (`runOnNativeProcess`) : it runs the code of every account.
    pub native: bool,
}

impl AgentOf {
    /// What the backend told an agent it runs in (`sandbox` of the frame which starts it, JSON : `account`, `native`).
    /// Nothing which can be read : an agent of no account.
    #[must_use]
    pub fn of_told(told: &[u8]) -> Self {
        let read = std::str::from_utf8(told).ok().and_then(|text| am_value::json::parse(text).ok());
        let Some(Bson::Document(told)) = read else { return Self::default() };
        Self {
            account: told.get_str("account").unwrap_or_default().to_owned(),
            native: told.get_bool("native").unwrap_or(false),
        }
    }
}

/// What went wrong where the code runs, while the runner did what the backend asked of it.
#[derive(Debug, Clone, PartialEq)]
pub enum Wrong {
    /// Code threw a list of errors : they are errors for the caller as they are.
    Errors(Vec<Bson>),
    /// Something threw an error of the language.
    Exception {
        /// What it says.
        message: String,
        /// Where it was thrown, when the language says.
        stack: Option<String>,
    },
}

impl Wrong {
    /// An exception which only says something.
    #[must_use]
    pub fn said(message: &str) -> Self {
        Self::Exception { message: message.to_owned(), stack: None }
    }
}

impl Called {
    /// The answer of a call nothing answered : an error of the server, in words.
    #[must_use]
    pub fn refused(message: &str) -> Self {
        Self {
            outcome: Err(vec![Bson::Document(bson::doc! { "code": 500, "message": message })]),
            logs: Vec::new(),
            written: None,
        }
    }
}

/// Makes a call of the code of a run, and answers it whatever happens : a call which panics is answered with an
/// error of the server.
///
/// Code waits for the answer of each of its calls. An answer which never comes holds the code, and its runner,
/// until the time of its request is over : the request is refused then, and its sandbox removed, with every other
/// run in it. One call which meets a value nobody expected would cost all of that.
pub async fn call(calls: &dyn Calls, api: &str, args: Vec<Bson>, there: std::sync::Arc<dyn There>) -> Called {
    call_written(calls, api, args, None, there).await
}

/// [`call`], for a call whose arguments came as a text : `written` is the list of values the runner wrote, whose values
/// `args` are ([`Calls::call_written`]).
pub async fn call_written(
    calls: &dyn Calls,
    api: &str,
    args: Vec<Bson>,
    written: Option<&str>,
    there: std::sync::Arc<dyn There>,
) -> Called {
    use futures_util::FutureExt as _;

    let making = || match written {
        Some(written) => calls.call_written(api, args, written, there),
        None => calls.call(api, args, there),
    };
    // A call which panics while it is made is no other than one which panics while it goes on.
    let answered = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(making)) {
        Ok(calling) => std::panic::AssertUnwindSafe(calling).catch_unwind().await,
        Err(panic) => Err(panic),
    };
    match answered {
        Ok(called) => called,
        Err(_) => {
            tracing::error!(api, "a call of the code of an account panicked : it is answered with an error");
            Called::refused("Internal server error.")
        }
    }
}

/// What answers the calls the code of a run makes (`g.sys.db.getAll(...)` is the call `db.getAll`).
pub trait Calls: Send + Sync {
    /// Does what the code asked for. `there` is the place the code runs in.
    fn call<'a>(&'a self, api: &'a str, args: Vec<Bson>, there: std::sync::Arc<dyn There>) -> BoxFuture<'a, Called>;

    /// [`Calls::call`], for a call whose arguments came as a text : `written` is the list of values the runner wrote (a
    /// list of JSON, as [`value::write`] writes values), and `args` are its values. What has to hand the call on as it
    /// was made (the agent of a runner hands its server a call it can not answer where it is) sends that text on, and
    /// keeps no copy of the arguments for it. Anything else answers the call as [`Calls::call`] does.
    fn call_written<'a>(
        &'a self,
        api: &'a str,
        args: Vec<Bson>,
        written: &'a str,
        there: std::sync::Arc<dyn There>,
    ) -> BoxFuture<'a, Called> {
        let _ = written;
        self.call(api, args, there)
    }

    /// The category of the API the code runs for, when the agent of its runner may answer its calls in the place of
    /// this : the agent makes the same of the request the code runs on. `None` for calls only this can answer.
    fn category(&self) -> Option<&str> {
        None
    }

    /// The answers the code runs for, which are kept once they are made : their ids, apart from each other by a space. An
    /// agent which answers the calls in the place of this makes them for the same answers. `None` when none is kept.
    fn for_answers(&self) -> Option<&str> {
        None
    }

    /// What is known of the tables these answers are made of, for an agent which answers the calls in the place of this : it
    /// notes the ones it reads, and says them once the run is over ([`Calls::read_there`]). `None` when nobody asks for them.
    fn made_of(&self) -> Option<Bson> {
        None
    }

    /// What the agent of the runner read for these answers ([`Calls::made_of`]).
    fn read_there(&self, noted: &Bson) {
        let _ = noted;
    }

    /// The code left a transaction open on a database, in the agent of its runner : the rest of its request can go on in it.
    /// `there` is told once that request is over ([`There::is_over`]).
    fn left_open_there(&self, run: u64, there: std::sync::Arc<dyn There>) {
        let _ = (run, there);
    }

    /// Whether what the code logs (`g.logger`) is kept by who started the run. When nobody keeps it the runner keeps
    /// none of it, and the answers of the calls carry no logs : a log nobody reads costs what it is made of.
    fn keeps_logs(&self) -> bool {
        true
    }
}

/// Calls are refused : for code which is not given `g.sys`.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoCalls;

impl Calls for NoCalls {
    fn call<'a>(&'a self, api: &'a str, _args: Vec<Bson>, _there: std::sync::Arc<dyn There>) -> BoxFuture<'a, Called> {
        Box::pin(async move {
            let error = bson::doc! { "code": 500, "message": format!("g.sys.{api} is not available here.") };
            Called { outcome: Err(vec![Bson::Document(error)]), logs: Vec::new(), written: None }
        })
    }
}

/// Why a run gave nothing.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The runner could not be started, or did not say what it is in time.
    #[error("the process for the code of the accounts could not be started : {0}")]
    Start(String),
    /// The runner ended before the run did.
    #[error("the process which ran the code ended before the code did")]
    Gone,
    /// The runner ended before the run did, because the code took more memory than it may ([`Resources`]).
    #[error("{0}")]
    OutOfMemory(OutOfMemory),
    /// The run took longer than it may.
    #[error("the code did not end in {0} ms")]
    TimedOut(u64),
    /// The runner holds code which did not end in time, and takes no more runs : nothing was sent to it, the run can go
    /// to another runner ([`Link::hold`]).
    #[error("the runner holds code which did not end in time : it takes no more runs")]
    Aside,
    /// No runner is known for the language of the code.
    #[error("code in '{0}' can not be run here : no runner for that language")]
    Language(String),
    /// The containers of the accounts can not be reached, made or started.
    #[error("the sandbox of the account could not be made ready : {0}")]
    Sandbox(String),
    /// The image of the sandboxes is not on the machine any more : someone removed it since it was built.
    #[error("the image '{0}' of the sandboxes is not on the machine any more")]
    NoImage(String),
    /// The port a sandbox was to answer on was taken by something else meanwhile : another port is tried.
    #[error("the port {0} of this machine was taken by something else")]
    PortTaken(u16),
    /// The run is longer than a frame can hold (its length is said in four bytes : 4 GiB at most) : nothing of it was
    /// sent, and the runner goes on with the other runs. The bytes it would have taken.
    #[error("the request is too large for the runner of the code : {0} bytes, where a run holds 4 GiB at most")]
    TooLarge(u64),
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    /// A place code runs in which is asked nothing.
    #[derive(Debug)]
    struct Nowhere;

    impl There for Nowhere {
        fn runtime(&self) -> &str {
            "node"
        }

        fn ask<'a>(&'a self, _what: &'a str, _of: Bson) -> BoxFuture<'a, Result<Bson, Wrong>> {
            Box::pin(async { Ok(Bson::Null) })
        }
    }

    /// Calls which meet what nobody expected : `db.panics` at once, `db.panics_later` after it waited.
    struct Brittle;

    impl Calls for Brittle {
        fn call<'a>(&'a self, api: &'a str, args: Vec<Bson>, _there: Arc<dyn There>) -> BoxFuture<'a, Called> {
            assert!(api != "db.panics", "on purpose");
            Box::pin(async move {
                tokio::task::yield_now().await;
                assert!(api != "db.panics_later", "on purpose, later");
                Called { outcome: Ok(Bson::Array(args)), logs: vec!["asked".to_owned()], written: None }
            })
        }
    }

    #[tokio::test]
    async fn a_call_which_panics_is_answered_with_an_error() {
        let there: Arc<dyn There> = Arc::new(Nowhere);
        // A call which is answered is answered as it was.
        let answered = call(&Brittle, "db.getAll", vec![Bson::Int32(1)], Arc::clone(&there)).await;
        assert_eq!(
            answered,
            Called { outcome: Ok(Bson::Array(vec![Bson::Int32(1)])), logs: vec!["asked".to_owned()], written: None }
        );
        // One which panics, while it is made or while it goes on, is answered too : the code which waits for it goes on.
        for api in ["db.panics", "db.panics_later"] {
            let answered = call(&Brittle, api, Vec::new(), Arc::clone(&there)).await;
            assert_eq!(answered, Called::refused("Internal server error."), "{api}");
            assert_eq!(
                answered.outcome,
                Err(vec![Bson::Document(bson::doc! { "code": 500, "message": "Internal server error." })])
            );
        }
        // And the calls after it are answered as before.
        assert!(call(&Brittle, "db.getAll", Vec::new(), there).await.outcome.is_ok());
    }

    /// Calls which answer the text the arguments came as, when they came as one.
    struct Reading;

    impl Calls for Reading {
        fn call<'a>(&'a self, _api: &'a str, args: Vec<Bson>, _there: Arc<dyn There>) -> BoxFuture<'a, Called> {
            Box::pin(async move { Called { outcome: Ok(Bson::Array(args)), logs: Vec::new(), written: None } })
        }

        fn call_written<'a>(
            &'a self,
            api: &'a str,
            _args: Vec<Bson>,
            written: &'a str,
            _there: Arc<dyn There>,
        ) -> BoxFuture<'a, Called> {
            assert!(api != "db.panics", "on purpose");
            Box::pin(async move {
                Called { outcome: Ok(Bson::String(written.to_owned())), logs: Vec::new(), written: None }
            })
        }
    }

    #[tokio::test]
    async fn a_call_made_with_the_text_of_its_arguments_reaches_what_reads_it_and_is_a_call_for_the_rest() {
        let there: Arc<dyn There> = Arc::new(Nowhere);
        let written = r#"[1, {"$am":"u"}]"#;
        let args = vec![Bson::Int32(1), Bson::Undefined];
        // What reads the text gets it as it came ; without one, it is called as for any call.
        let answered = call_written(&Reading, "db.getAll", args.clone(), Some(written), Arc::clone(&there)).await;
        assert_eq!(answered.outcome, Ok(Bson::String(written.to_owned())));
        let answered = call_written(&Reading, "db.getAll", args.clone(), None, Arc::clone(&there)).await;
        assert_eq!(answered.outcome, Ok(Bson::Array(args.clone())));
        // What has no use for the text answers as it answers a call : the values.
        let answered = call_written(&Brittle, "db.getAll", args.clone(), Some(written), Arc::clone(&there)).await;
        assert_eq!(answered.outcome, Ok(Bson::Array(args)));
        // A call which panics is answered with an error, the text or not.
        for (calls, api) in
            [(&Reading as &dyn Calls, "db.panics"), (&Brittle, "db.panics"), (&Brittle, "db.panics_later")]
        {
            let answered = call_written(calls, api, Vec::new(), Some("[]"), Arc::clone(&there)).await;
            assert_eq!(answered, Called::refused("Internal server error."), "{api}");
        }
    }
}
