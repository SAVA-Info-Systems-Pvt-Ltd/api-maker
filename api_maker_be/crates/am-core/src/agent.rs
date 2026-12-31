//! The agent : the core of API Maker inside a sandbox.
//!
//! The code of an account runs in a sandbox, and almost everything that code does is ask API Maker for something :
//! rows of a table, a secret, a key of the cache. An **agent** is this core itself inside the runner of the sandbox,
//! loaded through the native package of the language of the runner (crate `am-embed` in the library `am-ffi`, and the
//! door `am-napi` to it). It is handed what the server is started with ([`brief`]), connects to the
//! databases on its own, and answers what the code asks right where the code runs. Every sandbox of a server has
//! one, and so has every runner of the machine of the server ([`enable`]) : no setting turns that off.
//!
//! - The server answers every request. The code of a request which needs a sandbox goes there as one `run`, and
//!   comes back as one `done`.
//! - What that code asks of `g.sys` (`g.sys.db.getAll`) is a call into the agent, in the process of the runner : the
//!   agent reads the database from inside the sandbox, and no frame goes to the server for it.
//! - Code marked `runOnNativeProcess` runs in a runner of the machine of the server, one per runtime for every
//!   account (`am_sandbox::native`), and that runner has an agent as well, built for that machine : the server tells
//!   it that it is one ([`Agent::native`]). It answers what the code of every account its runner runs asks of
//!   `g.sys`, from the databases and the Redis it reaches itself, and only what the code left goes back to the
//!   server, as for a sandbox.
//! - The server answers such a call itself only where the agent can not : for a run which collects coverage or runs a
//!   test case (`Sys::category`), for a database the sandbox does not reach (a certificate is a file on the machine of
//!   the server, a firewall lets the server through and not its containers : found out before anything is asked of
//!   it, [`reaches`], and asked of the server, [`SYS_ELSEWHERE`]), and for a runner which has no library of its
//!   language (an image built without one, a machine of the server none was found for : the server says so in its
//!   log).
//! - Code an agent has to run for a call (the hooks of the table a call reads) runs in the runner the agent is in
//!   ([`Local`]). What can not run there (code for another runtime, code of another group of sandboxes,
//!   code marked `runOnNativeProcess` for the agent of a sandbox, code which is not for the agent of a runner of the
//!   machine of the server) the agent asks its server to run ([`Asked`], [`RUN_ELSEWHERE`]).
//! - A function of a schema is JavaScript : the agent has its runner call it, and nothing is asked of the server for
//!   it.
//! - Inside a container, what the settings place on `127.0.0.1` or `localhost` is on the machine of the server
//!   ([`Reach`]), as in a sandbox of the Node.js edition (`replaceLocalhostInString`).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, Weak};
use std::time::{Duration, Instant};

use am_sandbox::{Account, Called, Calls, Code, Job, Place, Ran, RanBy, There};
use am_settings::{EnvMap, Settings};
use am_value::js::value::as_number;
use bson::{Bson, Document, doc};
use futures_util::future::BoxFuture;

use crate::app::{App, collection};
use crate::cache::MadeOf;
use crate::code::{CodeToRun, Exchange};
use crate::error::{Exception, Outcome, Thrown};

/// What the agent of a sandbox asks its server to run by the name of this call : pieces of code which do not run in
/// its own runner.
pub const RUN_ELSEWHERE: &str = "agent.run";
/// A call of `g.sys` an agent can not answer where it is : its server answers it, for the same code.
pub const SYS_ELSEWHERE: &str = "agent.sys";
/// An ask of the program `am_tools` (the compiler of TypeScript, the libraries : [`crate::tools`]), which no sandbox
/// has : its server asks its own program.
pub const TOOLS_ELSEWHERE: &str = "agent.tools";
/// What an agent reads and writes of API Maker's own data (the main store, or the one of the logs) : its server runs
/// it on its own store (`crate::data_store`). An agent opens no store itself.
pub const STORE_ELSEWHERE: &str = "agent.store";
/// Whether a token of another account stands for a user of the account of a sandbox (the root user lets tokens go
/// across accounts, `allowApiUserTokenAcrossAdminUsers`) : the other account is no part of what the agent of a sandbox
/// reads, so its server checks the token for it (`crate::instance::across`).
pub const ACROSS_ELSEWHERE: &str = "agent.across";
/// Whether the person of a token of the admin panel is the one the token was made for, as it is now : an agent is given
/// no password of a person, so its server checks the person for it (`crate::sites::person_for_an_agent`).
pub const PERSON_ELSEWHERE: &str = "agent.person";
/// The part of the answer to [`PERSON_ELSEWHERE`] which says that the person is the root user.
pub const IS_ROOT: &str = "root";
/// The part of what an agent and its server tell each other (and the servers of an installation : [`crate::oldest`]) which
/// says what an answer that is to be kept is made of : what is known of it, with what is asked ([`MadeOf::told`]), and what
/// was read for it, with what is answered ([`MadeOf::noted`]).
pub(crate) const MADE_OF: &str = "madeOf";
/// The number of the request a call is made for, or code which is handed over runs for, when it is not the one of the id the
/// code was told (the code of a hook runs for the request which called its API, some code is told none) : its calls are the
/// ones of one sender there as well ([`crate::request::Sender`]).
pub(crate) const FOR_REQUEST: &str = "forRequest";
/// What an agent says of a call for a database its sandbox does not reach.
pub const NOT_REACHED: &str = "a database the sandbox does not reach";
/// How long a database an agent did not reach is left to the server before the agent looks again.
const LOOK_AGAIN: Duration = Duration::from_secs(60);
/// How long an agent waits for a database to answer, when it looks whether its sandbox reaches it. A database
/// which does not answer may keep a driver waiting longer than a call may take (MongoDB chooses a server for 30 s) :
/// the first call for it would fail, where the server answers for it.
const REACH_PATIENCE: Duration = Duration::from_secs(5);

/// How long an agent may take to start : it connects to the main database and to Redis.
const START_PATIENCE: Duration = Duration::from_secs(60);
/// How long a connection to a port of the gateway may take, when an agent looks where a database is.
const LOOK_PATIENCE: Duration = Duration::from_millis(300);
/// The name the machine of the server has inside a container.
const HOST_OF_SERVER: &str = "host.docker.internal";

/// The sources this program was built from, as it says itself (`am_build::BUILD`).
static BUILD: OnceLock<String> = OnceLock::new();

/// Says which sources this program was built from : a server puts only a core built from the same sources into its
/// sandboxes, and starts only such an agent. Said once, by the program, before anything else.
pub fn built_from(build: &str) {
    let _ = BUILD.set(build.to_owned());
}

/// The sources this program was built from, when it said ([`built_from`]).
#[must_use]
pub fn build() -> Option<&'static str> {
    BUILD.get().map(String::as_str)
}

/// The build the core of the sandboxes of a server has to be : its own, unless the environment says that any will
/// do (`AM_SANDBOX_CORE_ANY`, for who builds the two apart and knows they match).
#[must_use]
pub fn wanted_build(settings: &Settings) -> Option<String> {
    let any = settings.env.get("AM_SANDBOX_CORE_ANY").is_some_and(|any| !any.is_empty() && any != "0");
    if any { None } else { build().map(str::to_owned) }
}

/// What the backend which started the sandbox of an agent does for it.
pub trait Backend: Send + Sync + std::fmt::Debug {
    /// Asks the backend for `api` with `args` : what it gives, or the errors it throws.
    fn ask<'a>(&'a self, api: &'a str, args: Vec<Bson>) -> BoxFuture<'a, Called>;

    /// [`Backend::ask`] with one argument more after `args` : a list of values given as the text it was written in (JSON,
    /// as `am_sandbox::value` writes values : the arguments of a call of code, as its runner wrote them), which reaches
    /// the backend as it is. A backend which can not send a text as it is reads it here.
    fn ask_written<'a>(&'a self, api: &'a str, args: Vec<Bson>, written: &'a str) -> BoxFuture<'a, Called> {
        Box::pin(async move {
            let mut args = args;
            let read = am_value::json::parse(written).map(am_sandbox::value::read);
            args.push(read.ok().filter(|read| matches!(read, Bson::Array(_))).unwrap_or(Bson::Array(Vec::new())));
            self.ask(api, args).await
        })
    }
}

/// What the core knows of the sandbox it is the agent of.
pub struct Agent {
    /// The account the sandbox belongs to. Empty for the agent of a runner of the machine of the server.
    pub account: String,
    /// The environment of the account the sandbox is one of (`node`, `group:reports`). For the agent of a runner of
    /// the machine of the server : the packages its runner has (`am_sandbox::native::packages_key`), empty for none.
    pub environment: String,
    /// The runtime of the runner the agent is in.
    pub runtime: String,
    /// The port of the machine of the server the sandbox answers on. 0 for the agent of a runner of the machine of the
    /// server.
    pub port: u16,
    /// The agent is in a runner of the machine of the server (`am_sandbox::native`), not in a sandbox : one runner of
    /// its runtime for every account, which runs the code marked `runOnNativeProcess`. Its agent answers what that
    /// code asks, whoever its account is.
    pub native: bool,
    /// The server which started the sandbox : what the agent counts and logs is counted and logged for it.
    pub server: crate::servers::Server,
    /// The runner the agent is in.
    link: OnceLock<Arc<am_sandbox::Link>>,
    backend: Arc<dyn Backend>,
    /// Where what the settings place on the machine of the server is found from inside a container.
    reach: Option<Reach>,
}

impl std::fmt::Debug for Agent {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Agent")
            .field("account", &self.account)
            .field("environment", &self.environment)
            .field("runtime", &self.runtime)
            .field("port", &self.port)
            .field("native", &self.native)
            .finish_non_exhaustive()
    }
}

impl Agent {
    /// The runner the agent is in is open : code runs in it from now on.
    pub fn runs_in(&self, link: Arc<am_sandbox::Link>) {
        let _ = self.link.set(link);
    }

    /// The program `am_tools` as this agent reaches it : through the server which started the sandbox
    /// ([`TOOLS_ELSEWHERE`]).
    pub(crate) fn tools_of_the_server(&self) -> Arc<dyn am_tools_client::Elsewhere> {
        Arc::new(ToolsOfTheServer(Arc::clone(&self.backend)))
    }

    /// The runner the agent is in, once it is open.
    #[must_use]
    pub fn runner(&self) -> Option<&Arc<am_sandbox::Link>> {
        self.link.get()
    }

    /// Whether code which is to run in `place` for `account` runs in the runner of this agent : code of the account
    /// of the sandbox, for the environment of the sandbox. The agent of a runner of the machine of the server runs the
    /// code of any account which is marked to run on that machine, in the runtime of its runner and with the packages
    /// it has : where the server runs it. Anything else is run by the server.
    #[must_use]
    pub fn runs_here(&self, place: Place, account: &Account) -> bool {
        if self.native {
            let runtime = account.environment.runtime.as_ref();
            return place == Place::Native
                && runtime.name() == self.runtime
                && am_sandbox::native::packages_key(runtime, &account.environment.packages) == self.environment;
        }
        place == Place::Sandbox && account.id == self.account && account.environment.key == self.environment
    }

    /// The account whose console takes what the code of the runner prints : the account of the sandbox. `None` for the
    /// agent of a runner of the machine of the server : what the code prints there goes to the log of the server, as
    /// it does for a runner of that machine without an agent.
    #[must_use]
    pub fn console(&self) -> Option<&str> {
        (!self.native).then_some(self.account.as_str())
    }

    /// Where the agent finds what the settings place on the machine of the server. `None` outside of a container.
    #[must_use]
    pub fn reach(&self) -> Option<&Reach> {
        self.reach.as_ref()
    }

    /// What reaches the server of the agent (its stores are asked through it : `crate::data_store`).
    pub(crate) fn backend(&self) -> Arc<dyn Backend> {
        Arc::clone(&self.backend)
    }

    /// The agent which the server describes in the frame which starts it (`sandbox` of `{t:'agent', brief, sandbox}`,
    /// JSON) : the account, the environment, the runtime and the port of its sandbox, or `native` for a runner of the
    /// machine of the server.
    fn told(
        sandbox: &serde_json::Value,
        server: crate::servers::Server,
        backend: Arc<dyn Backend>,
        reach: Option<Reach>,
    ) -> Self {
        let text = |value: &serde_json::Value| value.as_str().unwrap_or_default().to_owned();
        let runtime = text(&sandbox["runtime"]);
        Self {
            account: text(&sandbox["account"]),
            environment: text(&sandbox["environment"]),
            runtime,
            port: sandbox["port"].as_u64().and_then(|port| u16::try_from(port).ok()).unwrap_or_default(),
            native: sandbox["native"].as_bool().unwrap_or(false),
            server,
            link: OnceLock::new(),
            backend,
            reach,
        }
    }

    /// Has the server run pieces of code which do not run here, on the request the pieces before them left
    /// (`code::run` of the server, with what it changes of `g.req` and `g.res`).
    pub(crate) async fn run_elsewhere(
        &self,
        category: &str,
        user: &Document,
        codes: &[CodeToRun],
        exchange: (&mut Document, &mut Document, &mut u64, &mut Vec<(String, Bson)>),
        (as_is, for_answers, made_of, for_request): (bool, Option<&str>, Option<&MadeOf>, Option<u64>),
        timeout_ms: u64,
    ) -> Outcome<()> {
        let (req, res, waited_ms, was) = exchange;
        // The request and what was made of it stay here as they are until the server said what the code left : a
        // server which does not answer leaves them what they were.
        let mut asked = doc! {
            "category": category,
            "user": user.get_object_id("_id").map(|id| id.to_hex()).unwrap_or_default(),
            "codes": codes.iter().map(|code| Bson::Document(written_code(code))).collect::<Vec<Bson>>(),
            "req": req.clone(),
            "res": res.clone(),
            "asIs": as_is,
            "timeoutMs": i64::try_from(timeout_ms).unwrap_or(i64::MAX),
        };
        if let Some(ids) = for_answers {
            asked.insert("forAnswers", ids);
        }
        if let Some(made_of) = made_of {
            asked.insert(MADE_OF, made_of.told());
        }
        if let Some(number) = for_request {
            tell_request(&mut asked, number);
        }
        let called = self.backend.ask(RUN_ELSEWHERE, vec![Bson::Document(asked)]).await;
        if let Some(made_of) = made_of {
            let answered = called.outcome.as_ref().ok().and_then(Bson::as_document);
            made_of.note_elsewhere(answered.and_then(|answered| answered.get(MADE_OF)).unwrap_or(&Bson::Null));
        }
        let mut answered = match called.outcome {
            Ok(Bson::Document(answered)) => answered,
            Ok(_) => return Err(Thrown::exception("The server did not say what the code left.")),
            Err(errors) => {
                return Err(Thrown::Errors(
                    errors.into_iter().filter_map(|error| error.as_document().cloned()).collect(),
                ));
            }
        };
        let part = |answered: &mut Document, name: &str| match answered.remove(name) {
            Some(Bson::Document(part)) => part,
            _ => Document::new(),
        };
        // The whole request comes back, with what the code changed of it : no part of it is ever taken away.
        crate::code::changed_into(req, part(&mut answered, "req"), was, &mut Vec::new());
        *res = part(&mut answered, "res");
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "milliseconds a run waited")]
        let waited = answered.get("waitedMs").and_then(as_number).map_or(0, |waited| waited.max(0.0) as u64);
        *waited_ms = waited_ms.saturating_add(waited);
        match answered.remove("thrown") {
            Some(Bson::Document(thrown)) => Err(read_thrown(thrown)),
            _ => Ok(()),
        }
    }

    /// Has the server answer a call of `g.sys` this agent can not answer where it is ([`SYS_ELSEWHERE`]) : `of` is
    /// what `g.sys` of the code is made of (its category, the path of its account, the request it runs on).
    pub(crate) async fn sys_elsewhere(&self, of: Document, api: &str, args: Vec<Bson>) -> Called {
        self.backend.ask(SYS_ELSEWHERE, vec![Bson::Document(of), Bson::String(api.to_owned()), Bson::Array(args)]).await
    }

    /// [`Agent::sys_elsewhere`] for a call whose arguments came as a text (`written`, the list its runner wrote) : the
    /// text goes to the server as it is, nothing of the call was kept for it.
    pub(crate) async fn sys_elsewhere_written(&self, of: Document, api: &str, written: &str) -> Called {
        self.backend.ask_written(SYS_ELSEWHERE, vec![Bson::Document(of), Bson::String(api.to_owned())], written).await
    }

    /// Has the server check a token of another account for the account of this sandbox ([`ACROSS_ELSEWHERE`]) : what
    /// the check gave, or what it threw.
    pub(crate) async fn across_elsewhere(&self, asked: Document) -> Outcome<Bson> {
        let called = self.backend.ask(ACROSS_ELSEWHERE, vec![Bson::Document(asked)]).await;
        match called.outcome {
            Ok(Bson::Document(mut answered)) => match answered.remove("thrown") {
                Some(Bson::Document(thrown)) => Err(read_thrown(thrown)),
                _ => Ok(answered.remove("answer").unwrap_or(Bson::Null)),
            },
            Ok(_) => Err(Thrown::exception("The server did not say what the check of the token gave.")),
            Err(errors) => {
                Err(Thrown::Errors(errors.into_iter().filter_map(|error| error.as_document().cloned()).collect()))
            }
        }
    }

    /// Has the server check the person of a token of the admin panel ([`PERSON_ELSEWHERE`]) : the agent checked the
    /// token, its server checks that its person is still there, in use, with the password the token says, and says whether it
    /// is the root user. A server which could not be asked refuses the token, as for a person who could not be read.
    pub(crate) async fn is_root_elsewhere(&self, token: &str) -> Result<bool, crate::sites::PersonRefused> {
        let called = self.backend.ask(PERSON_ELSEWHERE, vec![Bson::Document(doc! { "token": token })]).await;
        match called.outcome {
            Ok(Bson::Document(answered)) => match crate::sites::PersonRefused::of_said(&answered) {
                Some(refused) => Err(refused),
                None => Ok(answered.get_bool(IS_ROOT).unwrap_or(false)),
            },
            outcome => {
                tracing::warn!(?outcome, "the server of this agent did not check the person of a token of the panel");
                Err(crate::sites::PersonRefused::Gone)
            }
        }
    }
}

#[cfg(test)]
impl Agent {
    /// The agent of the sandbox of `account`, whose server is `backend` : for the tests of what an agent asks of its
    /// server.
    pub(crate) fn of_a_sandbox(account: &str, backend: Arc<dyn Backend>) -> Self {
        let sandbox = serde_json::json!({ "account": account, "environment": "node", "runtime": "node", "port": 4400 });
        Self::told(&sandbox, crate::servers::Server::default(), backend, None)
    }

    /// The agent of a runner of the machine of the server, whose server is `backend` : it runs the code of every
    /// account. For the tests of what an agent asks of its server.
    pub(crate) fn of_a_native_runner(backend: Arc<dyn Backend>) -> Self {
        let runner =
            serde_json::json!({ "account": "", "environment": "", "runtime": "node", "port": 0, "native": true });
        Self::told(&runner, crate::servers::Server::default(), backend, None)
    }
}

/// The program `am_tools` of the server, as its agents ask it ([`TOOLS_ELSEWHERE`]) : the ask as its JSON, its body in
/// Base64, and so the answer.
struct ToolsOfTheServer(Arc<dyn Backend>);

impl am_tools_client::Elsewhere for ToolsOfTheServer {
    fn ask(
        &self,
        ask: am_tools_client::Ask,
        body: Vec<u8>,
    ) -> am_tools_client::Pending<'_, Result<(am_tools_client::Answer, Vec<u8>), String>> {
        Box::pin(async move {
            let asked = serde_json::to_string(&ask).map_err(|error| error.to_string())?;
            let asked = doc! { "ask": asked, "body": am_value::base64::encode(&body) };
            let called = self.0.ask(TOOLS_ELSEWHERE, vec![Bson::Document(asked)]).await;
            match called.outcome {
                Ok(Bson::Document(answered)) => {
                    let answer = serde_json::from_str(answered.get_str("answer").unwrap_or_default())
                        .map_err(|error| format!("the server answered what is no answer of the tools : {error}"))?;
                    Ok((answer, am_value::base64::decode_like_node(answered.get_str("body").unwrap_or_default())))
                }
                Ok(_) => Err("the server answered nothing for the tools".to_owned()),
                Err(errors) => Err(errors
                    .iter()
                    .filter_map(Bson::as_document)
                    .find_map(|error| error.get_str("message").ok())
                    .unwrap_or("the server could not answer for the tools")
                    .to_owned()),
            }
        })
    }
}

/// What the program `am_tools` of this server answers an ask of an agent ([`ToolsOfTheServer`]).
async fn tools_for_an_agent(asked: &Document) -> Result<Document, String> {
    let ask: am_tools_client::Ask = serde_json::from_str(asked.get_str("ask").unwrap_or_default())
        .map_err(|error| format!("An ask of the tools which is none : {error}"))?;
    let body = am_value::base64::decode_like_node(asked.get_str("body").unwrap_or_default());
    let (answer, body) = crate::tools::tools().answer(ask, body).await.map_err(|unavailable| unavailable.0)?;
    let answer = serde_json::to_string(&answer).map_err(|error| error.to_string())?;
    Ok(doc! { "answer": answer, "body": am_value::base64::encode(&body) })
}

/// The databases the sandbox of this agent did not reach, by the instance and the database of the request, and when
/// that was found out.
static NOT_REACHED_SINCE: OnceLock<parking_lot::Mutex<HashMap<String, Instant>>> = OnceLock::new();
/// The databases the sandbox of this agent reached : the documents of their instances, as the cache holds them.
static REACHED: OnceLock<parking_lot::Mutex<HashMap<String, Weak<Document>>>> = OnceLock::new();

/// Whether the sandbox of this agent reaches the database of a request : a connection is opened to it the first
/// time a request names it (and again when its instance was saved), outside of every pool. A database which was not
/// reached, or which did not answer in [`REACH_PATIENCE`], is left to the server for a minute, then looked for again.
pub(crate) async fn reaches(app: &App, am: &crate::request::AmData) -> bool {
    let instance = am.instance.get("_id").map(am_value::js::value::to_text).unwrap_or_default();
    let key = format!("{instance}\u{0}{}", am.common.base_param("dbEnvironment"));
    let reached = REACHED.get_or_init(parking_lot::Mutex::default);
    if reached.lock().get(&key).and_then(Weak::upgrade).is_some_and(|instance| Arc::ptr_eq(&instance, &am.instance)) {
        return true;
    }
    let not_reached = NOT_REACHED_SINCE.get_or_init(parking_lot::Mutex::default);
    if not_reached.lock().get(&key).is_some_and(|since| since.elapsed() < LOOK_AGAIN) {
        return false;
    }
    let tried = tokio::time::timeout(REACH_PATIENCE, am.engine.try_connection(app, am)).await;
    match tried.unwrap_or_else(|_| {
        Err(Thrown::exception(format!("the database did not answer in {} s", REACH_PATIENCE.as_secs())))
    }) {
        Ok(()) => {
            not_reached.lock().remove(&key);
            reached.lock().insert(key, Arc::downgrade(&am.instance));
            true
        }
        Err(thrown) => {
            let (instance, why) =
                (am.instance.get_str("name").unwrap_or_default(), crate::system::indexes::said(&thrown));
            // Said once, when it is found out : looking again every minute finds the same, most of the time.
            if not_reached.lock().insert(key, Instant::now()).is_none() {
                tracing::warn!(instance, %why, "a database this sandbox does not reach : its server answers for it");
            } else {
                tracing::debug!(instance, %why, "a database this sandbox still does not reach");
            }
            false
        }
    }
}

/// The runner an agent is in, as what runs the code of its core ([`am_sandbox::Inside`]).
#[derive(Debug)]
pub struct Local(Arc<Agent>);

impl Local {
    /// The runner of this agent.
    #[must_use]
    pub fn of(agent: Arc<Agent>) -> Self {
        Self(agent)
    }

    fn link(&self) -> Result<&Arc<am_sandbox::Link>, am_sandbox::Error> {
        self.0
            .link
            .get()
            .ok_or_else(|| am_sandbox::Error::Sandbox("the runner of the agent is not open yet".to_owned()))
    }
}

impl am_sandbox::Inside for Local {
    fn run<'a>(
        &'a self,
        place: Place,
        account: &'a Account,
        job: &'a Job,
        calls: Arc<dyn Calls>,
        patience: Duration,
    ) -> BoxFuture<'a, Result<(Ran, RanBy), am_sandbox::Error>> {
        Box::pin(async move {
            if !self.0.runs_here(place, account) {
                return Err(am_sandbox::Error::Sandbox(
                    "this code does not run in the sandbox it was sent to".to_owned(),
                ));
            }
            // The code may take the time of what holds it here too, in a runner of a sandbox and in a runner of the
            // machine of the server alike, as the server gives it ; a runner of the machine of the server has no port.
            let port = (!self.0.native).then_some(self.0.port);
            match self.link()?.run(job, calls, Some(patience)).await {
                Ok(ran) => Ok((ran, RanBy { port, handed: account.among_oldest.is_some(), waited: Duration::ZERO })),
                Err(error) => {
                    // Code which did not end may hold the runner, and every request in it : the server is told, gives
                    // the runner no more runs, and ends it once the runs on it are over, each in its own time.
                    if matches!(error, am_sandbox::Error::TimedOut(_)) {
                        am_sandbox::Inside::give_up(self);
                    }
                    Err(error)
                }
            }
        })
    }

    fn reach<'a>(&'a self, _account: &'a Account) -> BoxFuture<'a, Result<Arc<dyn There>, am_sandbox::Error>> {
        // What is asked of a runner of an account is code itself : the runner of this process takes it. No other
        // runner is reached from here.
        Box::pin(async move { Ok(self.link()?.there()) })
    }

    fn here<'a>(&'a self, _runtime: &'a str) -> BoxFuture<'a, Result<Arc<dyn There>, am_sandbox::Error>> {
        Box::pin(async move { Ok(self.link()?.there()) })
    }

    fn give_up(&self) {
        if GIVEN_UP.swap(true, std::sync::atomic::Ordering::AcqRel) {
            return;
        }
        if self.0.native {
            // The server starts another runner of the runtime for the next code which runs on its machine.
            tracing::warn!(runtime = %self.0.runtime, "code of a runner of the machine of the server did not end in time : the runner takes no more runs, and ends once the runs on it are over");
        } else {
            tracing::warn!(account = %self.0.account, "code of a runner of a sandbox did not end in time : the runner takes no more runs, and ends once the runs on it are over");
        }
        // The server is told : it gives this runner no more runs, and lets it go once the runs on it are over, each in
        // its own time ([`am_sandbox::HELD`]). Should the server not be told, the process ends by itself.
        let agent = Arc::clone(&self.0);
        let told = async move { agent.backend.ask(am_sandbox::HELD, Vec::new()).await.outcome.is_ok() };
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => {
                runtime.spawn(async move {
                    if !told.await {
                        end_alone();
                    }
                });
            }
            Err(_) => end_alone(),
        }
    }
}

/// Ends the process of a runner whose code did not end in time, and whose server could not be told : after a while,
/// for its server to take it away first.
fn end_alone() {
    let ending = std::thread::Builder::new().name("am-agent-end".to_owned()).spawn(|| {
        std::thread::sleep(LEFT_ALONE);
        std::process::exit(70);
    });
    if ending.is_err() {
        std::process::exit(70);
    }
}

/// Code of this runner did not end in time ([`Local`]) : its server is told, once.
static GIVEN_UP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// How long a runner whose code did not end in time, and whose server could not be told, waits for its server to take
/// it away.
const LEFT_ALONE: Duration = Duration::from_secs(20);

// ───────────────────────────────────────── the server : its agents ─────────────────────────────────────────

/// What a server hands the agents of its sandboxes : the `am` block it was started with, the token it accepts
/// without a check, who it is, and the folder it runs in (for the agents of its runners of its own machine).
#[must_use]
pub fn brief(app: &App) -> am_sandbox::Brief {
    let server = &app.server;
    // The agent asks its server for the data of API Maker : no URL of a store (no password of a database) is in it.
    let mut am = app.settings.raw.clone();
    crate::data_store::without_stores(&mut am);
    let brief = serde_json::json!({
        "am": am,
        "accessToken": app.settings.access_token,
        "appRoot": app.settings.app_root.to_string_lossy(),
        "server": {
            "id": server.id, "name": server.name, "address": server.address, "version": server.version,
            "startedAt": server.started_at, "threads": server.threads, "process": server.process,
        },
    });
    am_sandbox::Brief::new(brief.to_string().into_bytes())
}

/// Gives the sandboxes of a server agents, and its runners of the machine of the server (`runOnNativeProcess`) as
/// well : a runner which has the core of API Maker in its process (an image built with the library of its language ;
/// the library for the machine of the server, which a runner of that machine is handed) is started as an agent, when
/// it is of the build of the server. What the code of a run asks of `g.sys` is answered by the agent of its runner
/// from then on. Every server does this : no setting turns it off.
pub fn enable(app: &Arc<App>) {
    // An agent has no sandboxes of its own.
    if app.agent.is_some() {
        return;
    }
    let asks: Arc<dyn Calls> = Arc::new(Asked::of(app));
    let build = wanted_build(&app.settings);
    app.sandboxes.with_agents(am_sandbox::Agents {
        brief: brief(app),
        build,
        patience: START_PATIENCE,
        asks: Some(asks),
    });
}

/// The runners in whose agents the code of a request left a transaction open on a database (`BEGIN`), for the rest of the
/// request : an agent does not hear by itself when that is over ([`There::is_over`]).
#[derive(Debug, Default)]
pub(crate) struct OpenThere {
    any: AtomicBool,
    runs: parking_lot::Mutex<Vec<OpenRun>>,
}

#[derive(Debug)]
struct OpenRun {
    /// The number of the request ([`crate::request::Sender::request`]).
    request: u64,
    run: u64,
    there: Arc<dyn There>,
    since: Instant,
}

/// How long it is known that code left something open : the agent ended it long before.
const OPEN_FOR: Duration = Duration::from_secs(600);

impl OpenThere {
    pub(crate) fn any(&self) -> bool {
        self.any.load(Ordering::Acquire)
    }

    pub(crate) fn note(&self, request: u64, run: u64, there: Arc<dyn There>) {
        let mut runs = self.runs.lock();
        runs.retain(|open| open.since.elapsed() < OPEN_FOR);
        runs.push(OpenRun { request, run, there, since: Instant::now() });
        self.any.store(true, Ordering::Release);
    }

    pub(crate) fn request_is_over(&self, request: u64) {
        if !self.any() {
            return;
        }
        let mut runs = self.runs.lock();
        for open in runs.extract_if(.., |open| open.request == request) {
            open.there.is_over(open.run);
        }
        self.any.store(!runs.is_empty(), Ordering::Release);
    }
}

/// What the agents of the sandboxes ask of their server ([`Backend`]).
#[derive(Debug)]
pub struct Asked {
    app: Weak<App>,
}

impl Asked {
    /// What answers the agents of the runners of `app` : the server itself, while it is there.
    #[must_use]
    pub fn of(app: &Arc<App>) -> Self {
        Self { app: Arc::downgrade(app) }
    }
}

impl Calls for Asked {
    fn call<'a>(&'a self, api: &'a str, mut args: Vec<Bson>, there: Arc<dyn There>) -> BoxFuture<'a, Called> {
        Box::pin(async move {
            let refused = |message: String| Called {
                outcome: Err(vec![Bson::Document(
                    doc! { "code": crate::consts::status::INTERNAL_SERVER_ERROR, "message": message },
                )]),
                logs: Vec::new(),
                written: None,
            };
            let Some(app) = self.app.upgrade() else { return refused("The server is stopping.".to_owned()) };
            let asked = match args.first_mut().map(std::mem::take) {
                Some(Bson::Document(asked)) => asked,
                _ => Document::new(),
            };
            // What the agent of a sandbox asks is done for the account the server started it for : code and calls of
            // `g.sys` which name another account are refused, whatever the agent says ([`account_of_sandbox`]).
            let of_another = |why: String| {
                let account = there.agent().map(|agent| agent.account.clone()).unwrap_or_default();
                tracing::warn!(%account, %why, "the agent of a sandbox asked its server for another account");
                refused(why)
            };
            match api {
                RUN_ELSEWHERE => {
                    let named = asked.get_str("user").ok().and_then(|user| bson::oid::ObjectId::parse_str(user).ok());
                    match account_of_sandbox(there.as_ref()) {
                        Some(Err(why)) => return of_another(why),
                        Some(Ok(account)) if named.is_some_and(|named| named != account) => {
                            return of_another(
                                "The server runs the code of the account of a sandbox only, for its agent.".to_owned(),
                            );
                        }
                        _ => {}
                    }
                    Called {
                        outcome: Ok(Bson::Document(ran_elsewhere(&app, asked).await)),
                        logs: Vec::new(),
                        written: None,
                    }
                }
                // A call of `g.sys` the agent could not answer : answered here, by `g.sys` of the same code.
                SYS_ELSEWHERE => {
                    let mut rest = args.into_iter().skip(1);
                    let (Some(Bson::String(call)), Some(Bson::Array(of_call))) = (rest.next(), rest.next()) else {
                        return refused("A call of g.sys which names no call.".to_owned());
                    };
                    let req = asked.get_document("req").cloned().unwrap_or_default();
                    let (category, admin_path) =
                        (asked.get_str("category").unwrap_or_default(), asked.get_str("adminPath").unwrap_or_default());
                    let checked = match account_of_sandbox(there.as_ref()) {
                        Some(Ok(account)) => paths_of_sandbox(&app, account, admin_path, &req).await,
                        Some(Err(why)) => Err(why),
                        None => Ok(()),
                    };
                    if let Err(why) = checked {
                        return of_another(why);
                    }
                    let made_of = MadeOf::for_another(asked.get(MADE_OF));
                    let sys = crate::sys::Sys::new(Arc::clone(&app), category, admin_path, &req)
                        .quiet(asked.get_bool("quiet").unwrap_or(false))
                        .for_answers(asked.get_str("forAnswers").ok().map(Arc::from))
                        .made_of(made_of.clone())
                        .for_request(request_told(&asked))
                        .on_the_machine(there.agent().is_some_and(|agent| agent.native));
                    let called = sys.call(&call, of_call, there).await;
                    // (Only the agent knows how long code goes on whose request has no id here.)
                    if let Some(number) = request_told(&asked) {
                        app.engines.request_can_be_over(number);
                    }
                    match made_of {
                        Some(made_of) => together(called, &made_of.noted()),
                        None => called,
                    }
                }
                // API Maker's own data : run on the store of this server, for what the server started the agent of
                // the runner for (the account of its sandbox), and only what an agent may ask.
                STORE_ELSEWHERE => Called {
                    outcome: Ok(Bson::Document(crate::data_store::for_an_agent(&app, there.agent(), &asked).await)),
                    logs: Vec::new(),
                    written: None,
                },
                // A token of another account, for the account the server started the agent of the runner for : the
                // other account is read here, and only what the check gives goes back.
                ACROSS_ELSEWHERE => match crate::instance::across::for_an_agent(&app, there.agent(), &asked).await {
                    Ok(checked) => Called {
                        outcome: Ok(Bson::Document(match checked {
                            Ok(answer) => doc! { "answer": answer },
                            Err(thrown) => doc! { "thrown": written_thrown(thrown) },
                        })),
                        logs: Vec::new(),
                        written: None,
                    },
                    Err(why) => {
                        tracing::warn!(%why, "an agent asked for the check of a token of another account it may not");
                        refused(why)
                    }
                },
                // The person of a token of the admin panel : checked here, where the passwords are ; only what the
                // check gave goes back.
                PERSON_ELSEWHERE => match crate::sites::person_for_an_agent(&app, there.agent(), &asked).await {
                    Ok(answered) => Called { outcome: Ok(Bson::Document(answered)), logs: Vec::new(), written: None },
                    Err(why) => {
                        tracing::warn!(%why, "an agent asked for the check of a token of the panel it may not");
                        refused(why)
                    }
                },
                // The compilers and the libraries the sandbox has not : asked of the program of this server.
                TOOLS_ELSEWHERE => match tools_for_an_agent(&asked).await {
                    Ok(answered) => Called { outcome: Ok(Bson::Document(answered)), logs: Vec::new(), written: None },
                    Err(why) => refused(why),
                },
                other => refused(format!("A server does not do '{other}' for the agents of its sandboxes.")),
            }
        })
    }
}

/// The account the server started the agent of a runner for, when the agent is the one of a sandbox : the only account
/// that agent may ask its server to run code or calls of `g.sys` for. `None` for the agent of a runner of the machine of
/// the server, which runs the code of every account, and for a runner the server started no agent in (its link hands
/// no ask of an agent to the server).
fn account_of_sandbox(there: &dyn There) -> Option<Result<bson::oid::ObjectId, String>> {
    let agent = there.agent().filter(|agent| !agent.native)?;
    Some(bson::oid::ObjectId::parse_str(&agent.account).map_err(|_| {
        "The agent of this sandbox was started for no account : its server runs nothing for it.".to_owned()
    }))
}

/// Refuses a call of `g.sys` the agent of the sandbox of `account` hands its server for another account : the path of
/// the account of the code (`adminPath`) and the path of the request the code runs on (`params.apiPath`, where the
/// calls of tables and of APIs go) are the path of that account, or of none.
async fn paths_of_sandbox(
    app: &App,
    account: bson::oid::ObjectId,
    admin_path: &str,
    req: &Document,
) -> Result<(), String> {
    let of_request = req.get_document("params").ok().and_then(|params| params.get("apiPath"));
    let of_request = of_request.filter(|path| am_value::js::value::is_truthy(path)).map(am_value::js::value::to_text);
    for path in std::iter::once(admin_path.to_owned()).chain(of_request) {
        let Ok(found) = app.account_of_path(&path).await else {
            return Err(format!("The account of the path '{path}' could not be read."));
        };
        let is_of_sandbox = |found: &Document| match found.get("_id") {
            Some(Bson::ObjectId(id)) => *id == account,
            Some(Bson::String(id)) => *id == account.to_hex(),
            _ => false,
        };
        if found.is_some_and(|found| !is_of_sandbox(&found)) {
            return Err(format!(
                "The server answers g.sys for the account of a sandbox only, for its agent : '{path}' is the path of another account."
            ));
        }
    }
    Ok(())
}

/// Tells the number of the request a call is made for, or code which is handed over runs for ([`FOR_REQUEST`]).
pub(crate) fn tell_request(message: &mut Document, number: u64) {
    message.insert(FOR_REQUEST, format!("{number:x}"));
}

/// The number of the request, when a message tells it ([`tell_request`]).
fn request_told(message: &Document) -> Option<u64> {
    u64::from_str_radix(message.get_str(FOR_REQUEST).ok()?, 16).ok()
}

/// What pieces of code which were handed over run on, as an agent tells its server (and a server another one :
/// [`crate::oldest`]).
pub(crate) fn exchange_of(asked: &mut Document) -> Exchange {
    let mut part = |name: &str| match asked.remove(name) {
        Some(Bson::Document(part)) => part,
        _ => Document::new(),
    };
    Exchange {
        req: part("req"),
        res: part("res"),
        as_is: asked.get_bool("asIs").unwrap_or(false),
        quiet: asked.get_bool("quiet").unwrap_or(false),
        for_answers: asked.get_str("forAnswers").ok().map(Arc::from),
        made_of: MadeOf::for_another(asked.get(MADE_OF)),
        for_request: request_told(asked),
        ..Exchange::default()
    }
}

/// What a call was answered and what was read for it, as a server hands both to the agent which asked ([`apart`]).
fn together(called: Called, read: &Bson) -> Called {
    let Called { outcome, logs, written } = called;
    let mut whole = doc! { MADE_OF: read.clone() };
    match (outcome, written) {
        // Rows which are written already go as they are.
        (Ok(_), Some(written)) => {
            let mut json = format!("{{\"{MADE_OF}\":").into_bytes();
            am_value::json::write_bson(&mut json, read);
            json.extend_from_slice(b",\"value\":");
            json.extend_from_slice(&written.json);
            json.push(b'}');
            let written = am_sandbox::Written { json, plain: written.plain };
            return Called { outcome: Ok(Bson::Null), logs, written: Some(written) };
        }
        (Ok(value), None) => whole.insert("value", value),
        (Err(errors), _) => whole.insert("errors", errors),
    };
    Called { outcome: Ok(Bson::Document(whole)), logs, written: None }
}

/// What a call was answered by the server of an agent, which noted what it read for it ([`together`]) : that is noted here
/// too. A server which did not answer the call says nothing of it : nobody knows then.
pub(crate) fn apart(called: Called, made_of: &MadeOf) -> Called {
    let Called { outcome, logs, written } = called;
    let mut whole = match outcome {
        Ok(Bson::Document(whole)) if whole.contains_key(MADE_OF) => whole,
        outcome => {
            made_of.note_unknown();
            return Called { outcome, logs, written };
        }
    };
    made_of.note_elsewhere(&whole.remove(MADE_OF).unwrap_or(Bson::Null));
    let outcome = match whole.remove("errors") {
        Some(Bson::Array(errors)) => Err(errors),
        _ => Ok(whole.remove("value").unwrap_or(Bson::Undefined)),
    };
    Called { outcome, logs, written: None }
}

/// Runs the pieces of code an agent could not run in its own runner, and says what they left.
async fn ran_elsewhere(app: &Arc<App>, mut asked: Document) -> Document {
    let mut exchange = exchange_of(&mut asked);
    let ran = async {
        let user = bson::oid::ObjectId::parse_str(asked.get_str("user").unwrap_or_default())
            .map_err(|_| Thrown::exception("The account of the code is not named."))?;
        let user = app.find_one(collection::USERS, doc! { "_id": user }).await?;
        let user = user.ok_or_else(|| Thrown::exception("The account of the code is not there any more."))?;
        let codes: Vec<CodeToRun> = asked
            .get_array("codes")
            .map(|codes| codes.iter().filter_map(Bson::as_document).map(read_code).collect())
            .unwrap_or_default();
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "milliseconds code may take")]
        let timeout_ms = asked.get("timeoutMs").and_then(as_number).map_or(0, |timeout| timeout.max(1.0) as u64);
        let category = asked.get_str("category").unwrap_or_default();
        crate::code::run(app, category, &user, &codes, &mut exchange, timeout_ms).await
    };
    let thrown = ran.await.err();
    if let Some(number) = exchange.for_request {
        app.engines.request_can_be_over(number);
    }
    let mut answered = doc! { "req": exchange.req, "res": exchange.res, "waitedMs": i64::try_from(exchange.waited_ms).unwrap_or(i64::MAX) };
    if let Some(thrown) = thrown {
        answered.insert("thrown", written_thrown(thrown));
    }
    if let Some(made_of) = &exchange.made_of {
        answered.insert(MADE_OF, made_of.noted());
    }
    answered
}

/// A piece of code and where it runs, as an agent tells its server (and a server another one : [`crate::oldest`]).
pub(crate) fn written_code(run: &CodeToRun) -> Document {
    let text = |text: &Option<String>| text.clone().map_or(Bson::Null, Bson::String);
    let code = &run.code;
    doc! {
        "apiCategory": &code.api_category,
        "code": code.code.as_str(),
        "codeHash": text(&code.hash),
        "codeSourceMap": code.source_map.as_deref().map_or(Bson::Null, Bson::from),
        "codeType": text(&code.kind),
        "codeName": text(&code.name),
        "sourceFile": text(&code.source_file),
        "doNotReturnOnOutput": code.do_not_return_on_output,
        "native": run.native.clone(),
        "language": text(&run.language),
        "runtime": text(&run.runtime),
        "separate": run.separate.clone().map_or(Bson::Null, Bson::Document),
    }
}

pub(crate) fn read_code(told: &Document) -> CodeToRun {
    let text = |name: &str| told.get_str(name).ok().map(str::to_owned);
    CodeToRun {
        code: Code {
            api_category: text("apiCategory").unwrap_or_default(),
            code: told.get_str("code").unwrap_or_default().into(),
            hash: text("codeHash"),
            source_map: told.get_str("codeSourceMap").ok().map(Into::into),
            kind: text("codeType"),
            name: text("codeName"),
            source_file: text("sourceFile"),
            do_not_return_on_output: told.get_bool("doNotReturnOnOutput").unwrap_or(false),
        },
        native: told.get("native").cloned().unwrap_or(Bson::Undefined),
        language: text("language"),
        runtime: text("runtime"),
        separate: told.get_document("separate").ok().cloned(),
    }
}

/// What was thrown, as an agent and its server tell each other (and the servers of an installation : [`crate::oldest`]).
pub(crate) fn written_thrown(thrown: Thrown) -> Document {
    match thrown {
        Thrown::Errors(errors) => doc! { "errors": errors.into_iter().map(Bson::Document).collect::<Vec<Bson>>() },
        Thrown::Exception(exception) => {
            let Exception { message, stack, fields } = *exception;
            doc! { "message": message, "stack": stack.map_or(Bson::Null, Bson::String), "fields": fields }
        }
        Thrown::NotDone(what) => {
            doc! { "message": format!("This request needs what this server does not do yet : {what}."), "stack": Bson::Null, "fields": {} }
        }
    }
}

pub(crate) fn read_thrown(mut told: Document) -> Thrown {
    if let Some(Bson::Array(errors)) = told.remove("errors") {
        return Thrown::Errors(errors.into_iter().filter_map(|error| error.as_document().cloned()).collect());
    }
    Thrown::from(Exception {
        message: told.get_str("message").unwrap_or_default().to_owned(),
        stack: told.get_str("stack").ok().map(str::to_owned),
        fields: match told.remove("fields") {
            Some(Bson::Document(fields)) => fields,
            _ => Document::new(),
        },
    })
}

// ───────────────────────────────────────── the agent : its start ─────────────────────────────────────────

/// Starts the core as the agent of a sandbox, or of a runner of the machine of the server, from the frame the server
/// sent (`{t:'agent', brief, sandbox}`) : reads the settings of the server, connects to the main database, listens to
/// what the other processes write. `backend` reaches the server.
///
/// # Errors
///
/// What keeps the agent from starting, in words : the frame can not be read, the main database or Redis can not be
/// reached from the sandbox.
pub async fn start(frame: &str, backend: Arc<dyn Backend>) -> Result<Arc<App>, String> {
    let frame: serde_json::Value =
        serde_json::from_str(frame).map_err(|error| format!("the brief of the agent is no JSON : {error}"))?;
    let (brief, sandbox) = (&frame["brief"], &frame["sandbox"]);
    let text = |value: &serde_json::Value| value.as_str().unwrap_or_default().to_owned();
    let env: EnvMap = std::env::vars().collect();
    let reach = Reach::of(&env);

    let mut raw = brief["am"].clone();
    if let Some(reach) = &reach {
        reach.settings(&mut raw).await;
    }
    let told = &brief["server"];
    let server = crate::servers::Server {
        id: text(&told["id"]),
        name: text(&told["name"]),
        address: text(&told["address"]),
        version: text(&told["version"]),
        started_at: told["startedAt"].as_i64().unwrap_or_default(),
        threads: told["threads"].as_u64().unwrap_or(1),
        process: text(&told["process"]),
        sandbox_idle_seconds: told["sandboxIdleSeconds"].as_u64(),
        memory_mb: told["memoryMb"].as_u64(),
    };
    let settings = Settings::for_agent(raw, text(&brief["accessToken"]), &server.id, app_root_of(brief, sandbox), env)
        .map_err(|error| error.to_string())?;
    let settings = Arc::new(settings);

    // The data of API Maker is its server's : asked through the pipe of the agent.
    let meta = Arc::new(am_meta::MetaStore::new(crate::data_store::of_an_agent(Arc::clone(&backend), false)));
    meta.ping().await.map_err(|error| format!("unable to reach the data of API Maker from the sandbox : {error}"))?;
    // The cache of the store stays off until the events of the other processes are heard.
    meta.cache().set_enabled(false);
    let node = settings.am.redis_internal.nodes.first().ok_or("'redisInternal' has no nodes")?;
    let redis =
        am_meta::events::client(&node.host, node.port, &node.pass).map_err(|error| format!("Redis : {error}"))?;
    tokio::spawn(am_meta::events::listen(redis, Arc::clone(meta.cache()), settings.identity.unique_process_id.clone()));

    let agent = Arc::new(Agent::told(sandbox, server, backend, reach));
    let app = App::for_agent(settings, meta, agent);
    // The keys the code sets are kept in the Redis of the deployment settings, as the server keeps them.
    crate::cache::follow_root_settings(&app).await;
    // The clients of web socket events the code tells are found by the shapes of their conditions.
    crate::ws::start_in_agent(&app).await;
    Ok(app)
}

/// The folder an agent runs in, for what its settings place in the folder of API Maker (the uploads) : the folder of
/// its runner in a sandbox (the uploads of the server are bound there), the folder of the server itself for a runner
/// of the machine of the server, which shares it (its runner may work in another one).
fn app_root_of(brief: &serde_json::Value, sandbox: &serde_json::Value) -> std::path::PathBuf {
    let native = sandbox["native"].as_bool().unwrap_or(false);
    match brief["appRoot"].as_str().filter(|root| native && !root.is_empty()) {
        Some(root) => std::path::PathBuf::from(root),
        None => std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from(".")),
    }
}

/// Finishes what the requests of an agent left behind their answers : the work which goes on behind them, the
/// entries of the logs, what the code printed, what was counted.
pub async fn settle(app: &Arc<App>) {
    app.background.wait_for_all().await;
    app.logs.write_all(app).await;
    app.console.flush_all(app).await;
}

// ───────────────────────────────────────── the agent : where things are ─────────────────────────────────────────

/// Where an agent finds what the settings place on the machine of the server.
///
/// Inside a container `127.0.0.1` and `localhost` are the container itself. What a connection string names that
/// way is on the machine of the server : it is reached as `host.docker.internal`, as the sandboxes of the Node.js
/// edition reach it (`replaceLocalhostInString`). A port which a container of the same Docker publishes is also
/// there on the gateway of the network of the sandbox, without leaving the machine of the containers : that way is
/// taken when the port answers there (on Docker Desktop and OrbStack the machine of the server is the Mac, and
/// every packet to it crosses out of the Linux machine of the containers and back in).
#[derive(Debug)]
pub struct Reach {
    /// The gateway of the network of the sandbox.
    gateway: Option<String>,
    /// Where each port is, once it was looked for.
    found: parking_lot::Mutex<HashMap<u16, Arc<str>>>,
}

impl Reach {
    /// The reach of a process inside a sandbox (`IS_INSIDE_SANDBOX=true`). `None` anywhere else : what the settings
    /// name is what is meant.
    #[must_use]
    pub fn of(env: &EnvMap) -> Option<Self> {
        if !env.get("IS_INSIDE_SANDBOX").is_some_and(|inside| inside.eq_ignore_ascii_case("true")) {
            return None;
        }
        let routes = std::fs::read_to_string("/proc/net/route").unwrap_or_default();
        Some(Self { gateway: gateway_of(&routes), found: parking_lot::Mutex::default() })
    }

    /// The host a port of the machine of the server is reached at.
    async fn host_of(&self, port: u16) -> Arc<str> {
        if let Some(found) = self.found.lock().get(&port) {
            return Arc::clone(found);
        }
        let mut host: Arc<str> = Arc::from(HOST_OF_SERVER);
        if let Some(gateway) = &self.gateway {
            let connecting = tokio::net::TcpStream::connect((gateway.as_str(), port));
            match tokio::time::timeout(LOOK_PATIENCE, connecting).await {
                Ok(Ok(_)) => host = Arc::from(gateway.as_str()),
                looked => {
                    // Where `host.docker.internal` is the gateway itself (Docker on Linux), nothing else reaches the port :
                    // the person is told once why, and what to do (a firewall of a server dropped it : every call waited).
                    let refused =
                        matches!(looked, Ok(Err(error)) if error.kind() == std::io::ErrorKind::ConnectionRefused);
                    if names_the_gateway(gateway, port).await {
                        tracing::warn!("{}", unreached(port, gateway, refused));
                    }
                }
            }
        }
        tracing::debug!(port, %host, "where a port of the machine of the server is reached from the sandbox");
        self.found.lock().insert(port, Arc::clone(&host));
        host
    }

    /// A connection string (or a host) with every `127.0.0.1` and `localhost` replaced by where that is reached
    /// from the sandbox. `default_port` is the port of a host which names none.
    pub async fn text(&self, text: &str, default_port: u16) -> String {
        let mut out = String::with_capacity(text.len() + 16);
        let mut rest = text;
        while let Some((at, length)) = next_local(rest) {
            let after = &rest[at + length..];
            let port = port_after(after).unwrap_or(default_port);
            out.push_str(&rest[..at]);
            out.push_str(&self.host_of(port).await);
            rest = after;
        }
        out.push_str(rest);
        out
    }

    /// The settings of the server, as the agent uses them : the hosts of its connection strings and of its nodes
    /// of Redis.
    async fn settings(&self, raw: &mut serde_json::Value) {
        let mongo = u16::try_from(raw["db"]["mongo"]["defaultPort"].as_u64().unwrap_or(27017)).unwrap_or(27017);
        for path in [&["mongo_db_connection"][..], &["logs", "mongo_db_connection_logs"]] {
            let mut value = &mut *raw;
            for name in path {
                value = &mut value[*name];
            }
            if let Some(text) = value.as_str().filter(|text| !text.is_empty()) {
                *value = serde_json::Value::String(self.text(text, mongo).await);
            }
        }
        for name in ["redisInternal", "redisExternal"] {
            let Some(nodes) = raw[name]["nodes"].as_array_mut() else { continue };
            for node in nodes {
                if let Some((host, port)) = told_to_sandboxes(node).await {
                    node["host"] = serde_json::Value::String(host);
                    node["port"] = port.into();
                    continue;
                }
                let port = u16::try_from(node["port"].as_u64().unwrap_or(6379)).unwrap_or(6379);
                if let Some(host) = node["host"].as_str().filter(|host| !host.is_empty()) {
                    node["host"] = serde_json::Value::String(self.text(host, port).await);
                }
            }
        }
    }
}

/// Where the sandboxes find a node of Redis, when who started the server said so (`sandboxHost`, `sandboxPort`) and it
/// answers there : the Redis of a project runs in a container beside the sandboxes, and its port is open on 127.0.0.1 of
/// the server alone, which no container reaches on Linux.
async fn told_to_sandboxes(node: &serde_json::Value) -> Option<(String, u16)> {
    let host = node["sandboxHost"].as_str().filter(|host| !host.is_empty())?;
    let port = node["sandboxPort"].as_u64().and_then(|port| u16::try_from(port).ok())?;
    let connecting = tokio::net::TcpStream::connect((host, port));
    tokio::time::timeout(LOOK_PATIENCE, connecting).await.ok()?.ok()?;
    Some((host.to_owned(), port))
}

/// The port written right after a host : `:3307` of a URL.
fn port_after(after: &str) -> Option<u16> {
    let rest = after.strip_prefix(':')?;
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 { rest[..digits].parse().ok() } else { None }
}

/// The next `127.0.0.1` or `localhost` of a text which stands for itself (no part of a longer name or address) :
/// where it starts, and how long it is.
fn next_local(text: &str) -> Option<(usize, usize)> {
    let part_of_name = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-' || byte == b'_';
    let bytes = text.as_bytes();
    let mut from = 0;
    while from < bytes.len() {
        let found = ["127.0.0.1", "localhost"]
            .iter()
            .filter_map(|local| text[from..].find(local).map(|at| (from + at, local.len())))
            .min_by_key(|(at, _)| *at)?;
        let (at, length) = found;
        let before = at.checked_sub(1).map(|before| bytes[before]);
        let after = bytes.get(at + length).copied();
        if !before.is_some_and(part_of_name) && !after.is_some_and(part_of_name) {
            return Some(found);
        }
        from = at + length;
    }
    None
}

/// Whether `host.docker.internal` names the gateway of the sandbox itself, as Docker on Linux makes it (the address of
/// the server on the network of its containers, docker0) : a port the gateway does not answer on is then reached by no
/// name. On Docker Desktop and OrbStack it names the computer outside the machine of the containers : another way.
async fn names_the_gateway(gateway: &str, port: u16) -> bool {
    let Ok(gateway) = gateway.parse::<std::net::IpAddr>() else { return false };
    match tokio::time::timeout(LOOK_PATIENCE, tokio::net::lookup_host((HOST_OF_SERVER, port))).await {
        Ok(Ok(mut addresses)) => addresses.any(|address| address.ip() == gateway),
        _ => false,
    }
}

/// What an agent says once of a port of the server its sandbox does not reach (`gateway` : the address of the server on
/// the network of the containers). `refused` : something said no (nothing listens on that address, only on 127.0.0.1;
/// or a firewall that refuses); else nothing answered : a firewall drops what comes from the containers (ufw does), and
/// every call to that port waits for an answer that never comes.
fn unreached(port: u16, gateway: &str, refused: bool) -> String {
    let ufw = format!("ufw allow in on docker0 to any port {port} proto tcp");
    if refused {
        format!(
            "port {port} of the server refuses the sandboxes ({gateway}:{port}) : what listens on it listens on 127.0.0.1 \
             only, or a firewall of the server refuses the containers. Let it listen on {gateway} too ; with ufw : {ufw}"
        )
    } else {
        format!(
            "port {port} of the server does not answer the sandboxes ({gateway}:{port}) : a firewall of the server drops \
             what comes from the containers, and every call to it waits. With ufw, on the server : {ufw}"
        )
    }
}

/// The gateway of the default route, from the routes of Linux (`/proc/net/route`) : the address is written as its
/// four bytes in hexadecimal, the last one first.
fn gateway_of(routes: &str) -> Option<String> {
    routes.lines().skip(1).find_map(|line| {
        let mut columns = line.split_whitespace();
        let (_interface, destination, gateway) = (columns.next()?, columns.next()?, columns.next()?);
        if destination != "00000000" || gateway.len() != 8 || gateway == "00000000" {
            return None;
        }
        let byte = |at: usize| u8::from_str_radix(gateway.get(at..at + 2)?, 16).ok();
        Some(format!("{}.{}.{}.{}", byte(6)?, byte(4)?, byte(2)?, byte(0)?))
    })
}

/// The port the servers of a kind of database listen on, when a connection string names none.
#[must_use]
pub fn default_port(engine: &str) -> u16 {
    match engine {
        "MYSQL_DB" | "MARIA_DB" => 3306,
        "POSTGRE_SQL_DB" => 5432,
        _ => 27017,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_sandboxes_of_a_server_have_agents_whatever_its_settings_say() {
        // Nothing in the settings turns the agents off : what an older settings file says of them is read over.
        for said in [&[][..], &[("am__sandbox__agent", "false"), ("am__sandbox__handOver", "true")]] {
            let (app, _root) = crate::testing::app_with(said).await;
            assert!(!app.sandboxes.has_agents(), "the agents are given once the server is made");
            enable(&app);
            assert!(app.sandboxes.has_agents(), "{said:?}");
            // Once is enough.
            enable(&app);
            assert!(app.sandboxes.has_agents());
        }
    }

    fn reach(found: &[(u16, &str)]) -> Reach {
        Reach {
            gateway: None,
            found: parking_lot::Mutex::new(found.iter().map(|(port, host)| (*port, Arc::from(*host))).collect()),
        }
    }

    #[tokio::test]
    async fn what_the_settings_place_on_the_machine_of_the_server_is_found_from_a_sandbox() {
        let reach = reach(&[(27017, "172.17.0.1"), (3307, "host.docker.internal"), (6379, "172.17.0.1")]);
        assert_eq!(
            reach
                .text(
                    "mongodb://user:pa%40ss@127.0.0.1:27017/am?authSource=admin&replicaSet=rs0&directConnection=true",
                    27017
                )
                .await,
            "mongodb://user:pa%40ss@172.17.0.1:27017/am?authSource=admin&replicaSet=rs0&directConnection=true"
        );
        // Without a port : the one of its kind of database. Every host of a list is looked at.
        assert_eq!(reach.text("mongodb://localhost/am", 27017).await, "mongodb://172.17.0.1/am");
        assert_eq!(
            reach.text("mysql://root:x@localhost:3307/shop,127.0.0.1:3307", 3306).await,
            "mysql://root:x@host.docker.internal:3307/shop,host.docker.internal:3307"
        );
        assert_eq!(reach.text("127.0.0.1", 6379).await, "172.17.0.1");
        // What only holds the name is another machine : it stays.
        for other in [
            "mongodb://db.localhost.example:27017/am",
            "mongodb://10.127.0.0.1:27017/am",
            "mongodb://127.0.0.10/am",
            "mongodb://mylocalhost/am",
            "redis-localhost",
        ] {
            assert_eq!(reach.text(other, 27017).await, other);
        }
        assert_eq!(reach.text("", 27017).await, "");
        // A port nothing was found for is on the machine of the server.
        assert_eq!(reach.text("postgres://localhost:5999/x", 5432).await, "postgres://host.docker.internal:5999/x");
        // A comma of a list of hosts is followed by the next one.
        assert_eq!(
            reach.text("mongodb://127.0.0.1,10.0.0.2:27017/am", 27017).await,
            "mongodb://172.17.0.1,10.0.0.2:27017/am"
        );
        assert_eq!(
            reach.text("mongodb://localhost,127.0.0.1:3307/x", 27017).await,
            "mongodb://172.17.0.1,host.docker.internal:3307/x"
        );
    }

    #[tokio::test]
    async fn the_settings_of_an_agent_name_the_hosts_as_the_sandbox_reaches_them() {
        let reach = reach(&[(27017, "172.17.0.1"), (6379, "172.17.0.1"), (6390, "host.docker.internal")]);
        let mut raw = serde_json::json!({
            "mongo_db_connection": "mongodb://127.0.0.1:27017/am",
            "logs": { "mongo_db_connection_logs": "" },
            "redisInternal": { "nodes": [{ "port": 6379, "host": "127.0.0.1", "pass": "" }] },
            "redisExternal": { "nodes": [{ "port": 6390, "host": "localhost", "pass": "" }, { "port": 7000, "host": "10.0.0.9", "pass": "" }] },
        });
        reach.settings(&mut raw).await;
        assert_eq!(raw["mongo_db_connection"], "mongodb://172.17.0.1:27017/am");
        assert_eq!(raw["logs"]["mongo_db_connection_logs"], "");
        assert_eq!(raw["redisInternal"]["nodes"][0]["host"], "172.17.0.1");
        assert_eq!(raw["redisExternal"]["nodes"][0]["host"], "host.docker.internal");
        assert_eq!(raw["redisExternal"]["nodes"][1]["host"], "10.0.0.9");
    }

    #[tokio::test]
    async fn a_redis_beside_the_sandboxes_is_found_where_the_server_was_told() {
        let reach = reach(&[(6379, "host.docker.internal")]);
        let listening = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let port = listening.local_addr().expect("its address").port();
        let found = async || {
            let node = serde_json::json!({ "port": 6379, "host": "127.0.0.1", "pass": "", "sandboxHost": "127.0.0.1", "sandboxPort": port });
            let mut raw = serde_json::json!({ "redisInternal": { "nodes": [node] } });
            reach.settings(&mut raw).await;
            let node = &raw["redisInternal"]["nodes"][0];
            (node["host"].as_str().unwrap_or_default().to_owned(), node["port"].as_u64())
        };
        assert_eq!(found().await, ("127.0.0.1".to_owned(), Some(u64::from(port))));
        // It does not answer there any more (its container got another address) : as any port of the server.
        drop(listening);
        assert_eq!(found().await, ("host.docker.internal".to_owned(), Some(6379)));
    }

    #[test]
    fn the_gateway_of_a_sandbox_is_read_from_its_routes() {
        let routes = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
                      eth0\t00000000\t01D7A8C0\t0003\t0\t0\t0\t00000000\t0\t0\t0\n\
                      eth0\t00D7A8C0\t00000000\t0001\t0\t0\t0\t00FFFFFF\t0\t0\t0\n";
        assert_eq!(gateway_of(routes).as_deref(), Some("192.168.215.1"));
        assert_eq!(gateway_of("Iface\tDestination\tGateway\n"), None);
        assert_eq!(gateway_of(""), None);
        // Only a process inside a sandbox looks for the machine of the server.
        assert!(Reach::of(&EnvMap::new()).is_none());
        assert!(Reach::of(&[("IS_INSIDE_SANDBOX".to_owned(), "true".to_owned())].into_iter().collect()).is_some());
    }

    #[test]
    fn a_port_the_sandboxes_do_not_reach_is_told_with_what_to_do() {
        // Nothing answered : ufw drops what comes from the containers (a Redis on the network of the server).
        let dropped = unreached(7479, "172.17.0.1", false);
        assert!(
            dropped.starts_with("port 7479 of the server does not answer the sandboxes (172.17.0.1:7479) : a firewall"),
            "{dropped}"
        );
        assert!(
            dropped.ends_with("With ufw, on the server : ufw allow in on docker0 to any port 7479 proto tcp"),
            "{dropped}"
        );
        // Refused : it listens on 127.0.0.1 only, or a firewall refuses.
        let refused = unreached(38248, "172.17.0.1", true);
        assert!(refused.contains("listens on 127.0.0.1 only"), "{refused}");
        assert!(
            refused.contains(
                "Let it listen on 172.17.0.1 too ; with ufw : ufw allow in on docker0 to any port 38248 proto tcp"
            ),
            "{refused}"
        );
    }

    #[tokio::test]
    async fn only_a_gateway_host_docker_internal_names_leaves_no_other_way() {
        // (no address, or one host.docker.internal never names : there is another way, nothing is said)
        assert!(!names_the_gateway("not an address", 7479).await);
        assert!(!names_the_gateway("192.0.2.1", 7479).await);
    }

    /// A server which is asked nothing.
    #[derive(Debug)]
    struct Silent;

    impl Backend for Silent {
        fn ask<'a>(&'a self, _api: &'a str, _args: Vec<Bson>) -> BoxFuture<'a, Called> {
            Box::pin(async { Called::refused("asked nothing") })
        }
    }

    fn told(sandbox: &serde_json::Value) -> Agent {
        Agent::told(sandbox, crate::servers::Server::default(), Arc::new(Silent), None)
    }

    /// A server which notes what it is asked, and answers it.
    #[derive(Debug, Default)]
    struct Noting(parking_lot::Mutex<Vec<String>>);

    impl Backend for Noting {
        fn ask<'a>(&'a self, api: &'a str, _args: Vec<Bson>) -> BoxFuture<'a, Called> {
            self.0.lock().push(api.to_owned());
            Box::pin(async { Called { outcome: Ok(Bson::Null), logs: Vec::new(), written: None } })
        }
    }

    /// The agent of a sandbox starts without the driver of any database, as a server does : the code of the account
    /// loads the ones of the kinds of the instances it works with.
    #[tokio::test]
    async fn the_agent_of_a_sandbox_starts_without_the_driver_of_any_database() {
        let (server, _root) = crate::testing::app().await;
        let meta = am_meta::MetaStore::connect("sqlite::memory:", &am_internal_db::StoreOptions::default())
            .await
            .expect("a store");
        let sandbox = serde_json::json!({ "account": "a", "environment": "node", "runtime": "node", "port": 4400 });
        let app = App::for_agent(Arc::clone(&server.settings), Arc::new(meta), Arc::new(told(&sandbox)));
        assert!(app.agent.is_some());
        assert_eq!(app.engines.names().len(), 4);
        app.retire_pools();
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(app.engines.loaded().is_empty());
        assert!(app.engines.get("MYSQL_DB").is_some());
        assert_eq!(app.engines.loaded(), ["MYSQL_DB"]);
    }

    /// What a server was asked : the call, the values, and the text of the last argument when it came as one.
    type AskedOf = (String, Vec<Bson>, Option<String>);

    /// A server which keeps what it is asked.
    #[derive(Debug, Default)]
    struct Keeping {
        asked: parking_lot::Mutex<Vec<AskedOf>>,
    }

    impl Backend for Keeping {
        fn ask<'a>(&'a self, api: &'a str, args: Vec<Bson>) -> BoxFuture<'a, Called> {
            self.asked.lock().push((api.to_owned(), args, None));
            Box::pin(async {
                Called { outcome: Ok(Bson::String("from the server".to_owned())), logs: Vec::new(), written: None }
            })
        }

        fn ask_written<'a>(&'a self, api: &'a str, args: Vec<Bson>, written: &'a str) -> BoxFuture<'a, Called> {
            self.asked.lock().push((api.to_owned(), args, Some(written.to_owned())));
            Box::pin(async {
                Called { outcome: Ok(Bson::String("from the server".to_owned())), logs: Vec::new(), written: None }
            })
        }
    }

    /// A place of code which is asked nothing.
    #[derive(Debug)]
    struct Nowhere;

    impl There for Nowhere {
        fn runtime(&self) -> &str {
            "node"
        }

        fn ask<'a>(&'a self, what: &'a str, _of: Bson) -> BoxFuture<'a, Result<Bson, am_sandbox::Wrong>> {
            Box::pin(async move { Err(am_sandbox::Wrong::said(&format!("nothing is asked here : {what}"))) })
        }
    }

    /// The agent of a sandbox, whose server keeps what it is asked.
    async fn agent_of<B: Backend + 'static>(asked: &Arc<B>) -> (Arc<App>, tempfile::TempDir) {
        let (server, root) = crate::testing::app().await;
        let meta = am_meta::MetaStore::connect("sqlite::memory:", &am_internal_db::StoreOptions::default())
            .await
            .expect("a store");
        let sandbox = serde_json::json!({ "account": "a", "environment": "node", "runtime": "node", "port": 4400 });
        let backend = Arc::clone(asked) as Arc<dyn Backend>;
        let agent = Agent::told(&sandbox, crate::servers::Server::default(), backend, None);
        (App::for_agent(Arc::clone(&server.settings), Arc::new(meta), Arc::new(agent)), root)
    }

    /// What the code of an agent writes is written for the answers it runs for : its server is told them with a call and
    /// with a piece of code it takes over, and reads them back.
    #[tokio::test]
    async fn what_an_agent_hands_its_server_is_done_for_the_same_answers() {
        let keeping = Arc::new(Keeping::default());
        let (app, _root) = agent_of(&keeping).await;
        let there: Arc<dyn There> = Arc::new(Nowhere);
        let handed = || match keeping.asked.lock().pop().expect("the server was asked").1.swap_remove(0) {
            Bson::Document(asked) => asked,
            other => panic!("{other}"),
        };
        for ids in [None, Some("0a1b 2c3d")] {
            let sys = crate::sys::Sys::new(Arc::clone(&app), "MIGRATION_SCRIPT", "for-answers", &Document::new())
                .for_answers(ids.map(Arc::from));
            assert_eq!(Calls::for_answers(&sys), ids);
            am_sandbox::call(&sys, crate::sys::RECORDED_CHANGES, Vec::new(), Arc::clone(&there)).await;
            // (Without answers nothing is said : what a server is told is what it was told before.)
            assert_eq!(handed().get("forAnswers"), ids.map(|ids| Bson::String(ids.to_owned())).as_ref());

            let agent = app.agent.as_ref().expect("an agent");
            let (mut req, mut res, mut waited_ms) = (doc! { "body": { "a": 1 } }, doc! { "logs": [] }, 0);
            let mut was = Vec::new();
            let exchange = (&mut req, &mut res, &mut waited_ms, &mut was);
            // (The server of the test answers with a text, which is nothing code can leave.)
            let made_for = (true, ids, None, None);
            let ran = agent.run_elsewhere("CUSTOM_APIS", &Document::new(), &[], exchange, made_for, 1_000).await;
            assert!(ran.is_err());
            let mut asked = handed();
            assert_eq!(asked.get("forAnswers"), ids.map(|ids| Bson::String(ids.to_owned())).as_ref());
            assert!(!asked.contains_key(MADE_OF), "nobody asks what the code reads : {asked}");
            let read = exchange_of(&mut asked);
            assert!(read.made_of.is_none());
            assert_eq!((read.for_answers.as_deref(), read.as_is, read.quiet), (ids, true, false));
            assert_eq!((read.req, read.res), (doc! { "body": { "a": 1 } }, doc! { "logs": [] }));
        }
    }

    /// The request a call is made for, and code which is handed over runs for, is told when the server would take it for
    /// another one : their statements are the ones of one sender there as well ([`FOR_REQUEST`]).
    #[tokio::test]
    async fn what_an_agent_hands_its_server_is_done_for_the_same_request() {
        let keeping = Arc::new(Keeping::default());
        let (app, _root) = agent_of(&keeping).await;
        let there: Arc<dyn There> = Arc::new(Nowhere);
        let handed = || match keeping.asked.lock().pop().expect("the server was asked").1.swap_remove(0) {
            Bson::Document(asked) => asked,
            other => panic!("{other}"),
        };
        let calls = async |req: &Document, number: Option<u64>| {
            let sys = crate::sys::Sys::new(Arc::clone(&app), "SYSTEM_APIS", "for-request", req).for_request(number);
            let mut told = Vec::new();
            for _ in 0..2 {
                am_sandbox::call(&sys, crate::sys::RECORDED_CHANGES, Vec::new(), Arc::clone(&there)).await;
                told.push(request_told(&handed()));
            }
            assert_eq!(told[0], told[1], "one run of code is one sender");
            told[0]
        };
        let (with_id, without) = (doc! { "requestId": "a-request" }, Document::new());
        let of_the_id = crate::request::Sender::number_of("a-request");
        for (req, given, wanted) in [
            // (The server makes the same number of the id.)
            (&with_id, None, None),
            (&with_id, Some(of_the_id), None),
            (&with_id, Some(u64::MAX), Some(u64::MAX)),
            (&without, Some(5), Some(5)),
        ] {
            assert_eq!(calls(req, given).await, wanted, "{req} {given:?}");
        }
        // Code which has no request gets a number of its own.
        let first = calls(&without, None).await;
        assert!(first.is_some());
        assert_ne!(calls(&without, None).await, first);

        let agent = app.agent.as_ref().expect("an agent");
        for number in [None, Some(u64::MAX)] {
            let (mut req, mut res, mut waited_ms, mut was) = (doc! {}, doc! {}, 0, Vec::new());
            let exchange = (&mut req, &mut res, &mut waited_ms, &mut was);
            let made_for = (true, None, None, number);
            let ran = agent.run_elsewhere("SYSTEM_APIS", &Document::new(), &[], exchange, made_for, 1_000).await;
            assert!(ran.is_err(), "(The server of the test answers with a text.)");
            let mut asked = handed();
            assert_eq!(asked.contains_key(FOR_REQUEST), number.is_some(), "{asked}");
            assert_eq!(exchange_of(&mut asked).for_request, number);
        }
    }

    /// The counter of a table, as one process says it to another ([`MadeOf::noted`]).
    fn counted(table: &str, count: &str) -> Bson {
        bson::bson!([["AM:temp:user:a:instance-api:i:__changes", table, count]])
    }

    /// A server which answers what it is asked with one thing, whatever that is, and says what it read for it.
    #[derive(Debug)]
    struct Reading {
        asked: parking_lot::Mutex<Vec<Bson>>,
        answers: Called,
    }

    impl Backend for Reading {
        fn ask<'a>(&'a self, _api: &'a str, mut args: Vec<Bson>) -> BoxFuture<'a, Called> {
            self.asked.lock().push(args.swap_remove(0));
            Box::pin(async { self.answers.clone() })
        }
    }

    /// The pieces of one run are of one sender, also when it has no request : each one which goes to the server is told with the
    /// same number.
    #[tokio::test]
    async fn the_pieces_of_a_run_an_agent_hands_its_server_are_of_one_sender() {
        let left = Bson::Document(doc! { "req": {}, "res": {} });
        let answers = Called { outcome: Ok(left), logs: Vec::new(), written: None };
        let server = Arc::new(Reading { asked: parking_lot::Mutex::default(), answers });
        let (app, _root) = agent_of(&server).await;
        let user = doc! { "_id": bson::oid::ObjectId::new(), "apiPath": "of-one-sender" };
        // (Each one runs in another place than the one before it : they are handed over one by one.)
        let pieces = [true, false, true].map(|native| read_code(&doc! { "native": native }));
        let told = async |req: Document, for_request: Option<u64>| {
            let mut exchange = Exchange { req, for_request, ..Exchange::default() };
            crate::code::run(&app, "SYSTEM_APIS", &user, &pieces, &mut exchange, 1_000).await.expect("it ran");
            let asked = std::mem::take(&mut *server.asked.lock());
            let numbers: Vec<Option<u64>> = asked.iter().filter_map(Bson::as_document).map(request_told).collect();
            assert_eq!(numbers, [numbers[0]; 3]);
            numbers[0]
        };
        // (The server makes the same number of the id.)
        assert_eq!(told(doc! { "requestId": "a-request" }, None).await, None);
        assert_eq!(told(doc! { "requestId": "a-request" }, Some(5)).await, Some(5));
        assert_eq!(told(doc! {}, Some(5)).await, Some(5));
        let first = told(doc! {}, None).await;
        assert!(first.is_some());
        assert_ne!(told(doc! {}, None).await, first);
    }

    /// What a server reads for an answer an agent makes, which is to be kept : the agent says what it knows of the tables,
    /// the server says what it read with what it answers (a value, rows it wrote already, errors, what a piece of code
    /// left). The code is given what it asked for, and nothing else. A server which says nothing of it leaves nobody knowing
    /// what the answer is made of.
    #[tokio::test]
    async fn what_a_server_reads_for_an_answer_comes_back_with_what_it_answers() {
        let value = |value: Bson| Called { outcome: Ok(value), logs: vec!["a line".to_owned()], written: None };
        let errors = vec![bson::bson!({ "message": "no", "code": 400 })];
        let rows = am_sandbox::Written { json: br#"[{"_id":1}]"#.to_vec(), plain: true };
        let read = counted("db:notes", "10.a 1");
        let told = counted("db:orders", "9.b 0");
        let whole = |called: Called| {
            // (Rows which are written go over the pipe as they are, and are read there.)
            let Called { outcome, logs, written } = together(called, &read);
            let outcome = match written {
                Some(written) => Ok(am_value::json::parse(std::str::from_utf8(&written.json).unwrap()).unwrap()),
                None => outcome,
            };
            Called { outcome, logs, written: None }
        };
        let answers = [
            (value(Bson::from("found")), Ok(Bson::from("found"))),
            (value(Bson::Undefined), Ok(Bson::Undefined)),
            (value(bson::bson!({ "errors": ["of a row"] })), Ok(bson::bson!({ "errors": ["of a row"] }))),
            (Called { written: Some(rows), ..value(Bson::Null) }, Ok(bson::bson!([{ "_id": 1 }]))),
            (Called { outcome: Err(errors.clone()), ..value(Bson::Null) }, Err(errors)),
        ];
        for (answered, wanted) in answers {
            for says_what_it_read in [true, false] {
                let answers = if says_what_it_read { whole(answered.clone()) } else { answered.clone() };
                let server = Arc::new(Reading { asked: parking_lot::Mutex::default(), answers });
                let agent = Agent::of_a_sandbox("a", Arc::clone(&server) as Arc<dyn Backend>);
                let made_of = MadeOf::for_another(Some(&told)).expect("a list");
                let asked = doc! { MADE_OF: made_of.told() };
                let called = apart(agent.sys_elsewhere(asked, "db.any", Vec::new()).await, &made_of);
                if says_what_it_read {
                    assert_eq!((called.outcome, called.logs), (wanted.clone(), vec!["a line".to_owned()]));
                    assert_eq!(made_of.noted(), read);
                } else {
                    assert_eq!(made_of.noted(), Bson::Null, "nobody knows");
                }
                let asked = server.asked.lock().pop();
                assert_eq!(asked, Some(Bson::Document(doc! { MADE_OF: told.clone() })));
            }
        }
        // A piece of code the server runs in the place of the agent.
        for says_what_it_read in [true, false] {
            let mut left = doc! { "req": {}, "res": { "output": 1 } };
            if says_what_it_read {
                left.insert(MADE_OF, read.clone());
            }
            let server =
                Arc::new(Reading { asked: parking_lot::Mutex::default(), answers: value(Bson::Document(left)) });
            let agent = Agent::of_a_sandbox("a", Arc::clone(&server) as Arc<dyn Backend>);
            let made_of = MadeOf::for_another(Some(&told)).expect("a list");
            let (mut req, mut res, mut waited_ms, mut was) = (doc! {}, doc! {}, 0, Vec::new());
            let exchange = (&mut req, &mut res, &mut waited_ms, &mut was);
            let made_for = (true, None, Some(&*made_of), None);
            let ran = agent.run_elsewhere("CUSTOM_APIS", &Document::new(), &[], exchange, made_for, 1_000).await;
            assert!(ran.is_ok(), "{ran:?}");
            assert_eq!(res, doc! { "output": 1 });
            assert_eq!(made_of.noted(), if says_what_it_read { read.clone() } else { Bson::Null });
            let Some(Bson::Document(mut asked)) = server.asked.lock().pop() else { panic!("the server was asked") };
            assert_eq!(asked.get(MADE_OF), Some(&told));
            // The server notes there what its code reads.
            let exchange = exchange_of(&mut asked);
            let there = exchange.made_of.expect("a server which notes");
            assert_eq!((there.told(), there.noted()), (told.clone(), bson::bson!([])));
        }
    }

    /// What an agent can not answer where it is goes to its server as it was made : the arguments as the text the
    /// runner wrote them in, untouched, and nothing of them copied for it. A call which came without that text (none
    /// came from a runner) is copied before it is made, and goes as its values.
    #[tokio::test]
    async fn a_call_the_agent_hands_its_server_goes_as_the_text_its_arguments_came_as() {
        let keeping = Arc::new(Keeping::default());
        let (app, _root) = agent_of(&keeping).await;
        let req = doc! { "params": { "apiPath": "elsewhere" }, "headers": {}, "requestId": "a-request" };
        // The changes a migration script made in the panel are made by the server : the agent hands the call over.
        let sys = crate::sys::Sys::new(Arc::clone(&app), "MIGRATION_SCRIPT", "elsewhere", &req);
        let there: Arc<dyn There> = Arc::new(Nowhere);
        let written = r#"[ {"ids" : ["20261110-a", "20261110-b"], "at":{"$am":"d","v":5}, "none":{"$am":"u"}} ]"#;
        let Ok(Bson::Array(args)) = am_value::json::parse(written).map(am_sandbox::value::read) else {
            panic!("a list")
        };
        let kept = || crate::sys::ARGS_KEPT.lock().get("elsewhere").copied().unwrap_or_default();

        let api = crate::sys::RECORDED_CHANGES;
        let called = am_sandbox::call_written(&sys, api, args.clone(), Some(written), Arc::clone(&there)).await;
        assert_eq!(called.outcome, Ok(Bson::String("from the server".to_owned())));
        assert_eq!(kept(), 0, "nothing of the call was copied");
        let (asked, head, text) = keeping.asked.lock().pop().expect("the server was asked");
        assert_eq!((asked.as_str(), text.as_deref()), (SYS_ELSEWHERE, Some(written)), "the text as it came");
        let of = doc! {
            "category": "MIGRATION_SCRIPT", "adminPath": "elsewhere", "quiet": false,
            "req": { "params": { "apiPath": "elsewhere" }, "headers": {}, "executedEvents": Bson::Undefined, "requestId": "a-request" },
        };
        assert_eq!(head, [Bson::Document(of.clone()), Bson::String(api.to_owned())]);

        // The same call without its text : the agent copied the values before the call was made, and they go.
        let called = am_sandbox::call(&sys, api, args.clone(), Arc::clone(&there)).await;
        assert_eq!(called.outcome, Ok(Bson::String("from the server".to_owned())));
        assert_eq!(kept(), 1, "the values were copied once");
        let (asked, sent, text) = keeping.asked.lock().pop().expect("the server was asked");
        assert_eq!((asked.as_str(), text), (SYS_ELSEWHERE, None));
        assert_eq!(sent, [Bson::Document(of), Bson::String(api.to_owned()), Bson::Array(args)]);

        // What the agent answers where it is never goes to the server, the text or not.
        let called = am_sandbox::call_written(&sys, "db.nothing", Vec::new(), Some("[]"), there).await;
        assert!(called.outcome.is_err(), "{:?}", called.outcome);
        assert!(keeping.asked.lock().is_empty());
        assert_eq!(kept(), 1);
    }

    /// A server which can not send a text as it is is handed its values : read as the runner wrote them.
    #[tokio::test]
    async fn a_server_which_takes_values_only_is_handed_the_values_of_the_text() {
        #[derive(Debug, Default)]
        struct Values(parking_lot::Mutex<Vec<Vec<Bson>>>);
        impl Backend for Values {
            fn ask<'a>(&'a self, _api: &'a str, args: Vec<Bson>) -> BoxFuture<'a, Called> {
                self.0.lock().push(args);
                Box::pin(async { Called { outcome: Ok(Bson::Null), logs: Vec::new(), written: None } })
            }
        }
        let values = Values::default();
        let head = vec![Bson::String("db.getAll".to_owned())];
        values.ask_written(SYS_ELSEWHERE, head.clone(), r#"[1, {"$am":"u"}, {"at":{"$am":"d","v":5}}]"#).await;
        values.ask_written(SYS_ELSEWHERE, head.clone(), "not JSON").await;
        values.ask_written(SYS_ELSEWHERE, head.clone(), r#"{"no":"list"}"#).await;
        let read = |more: Bson| {
            let mut all = head.clone();
            all.push(more);
            all
        };
        assert_eq!(
            *values.0.lock(),
            [
                read(Bson::Array(vec![
                    Bson::Int32(1),
                    Bson::Undefined,
                    Bson::Document(doc! { "at": bson::DateTime::from_millis(5) })
                ])),
                read(Bson::Array(Vec::new())),
                read(Bson::Array(Vec::new())),
            ]
        );
    }

    #[tokio::test]
    async fn an_agent_whose_code_did_not_end_in_time_tells_its_server_and_leaves_its_runner_to_it() {
        let noting = Arc::new(Noting::default());
        let sandbox = serde_json::json!({ "account": "a", "environment": "node", "runtime": "node", "port": 4400 });
        let agent =
            Agent::told(&sandbox, crate::servers::Server::default(), Arc::clone(&noting) as Arc<dyn Backend>, None);
        let local = Local::of(Arc::new(agent));
        // Code the agent ran in its runner did not end in time, twice : the server is told once that the runner holds
        // such code. It gives the runner no more runs, and ends it once the runs on it are over : the agent ends nothing
        // itself (the process of this test goes on).
        am_sandbox::Inside::give_up(&local);
        am_sandbox::Inside::give_up(&local);
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        while noting.0.lock().is_empty() && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(*noting.0.lock(), [am_sandbox::HELD]);
        // A link of the server knows it as what an agent asks.
        assert!(am_sandbox::HELD.starts_with(am_sandbox::ASKED_BY_AGENT));
    }

    fn account(id: &str, runtime: &str, key: &str) -> Account {
        let runtime = am_sandbox::Runtimes::built_in().get(runtime).cloned().expect("a runtime");
        let mut environment = am_sandbox::Environment::plain(runtime);
        environment.key = key.to_owned();
        Account { id: id.to_owned(), max: 2, environment, among_oldest: None, restart: None }
    }

    #[test]
    fn the_agent_of_a_sandbox_runs_the_code_of_its_account_and_environment_only() {
        let agent = told(&serde_json::json!({ "account": "a", "environment": "bun", "runtime": "bun", "port": 4400 }));
        assert!(agent.runs_here(Place::Sandbox, &account("a", "bun", "bun")));
        // Another account, another environment, the machine of the server : the server runs it.
        assert!(!agent.runs_here(Place::Sandbox, &account("b", "bun", "bun")));
        assert!(!agent.runs_here(Place::Sandbox, &account("a", "bun", "group:reports")));
        assert!(!agent.runs_here(Place::Native, &account("a", "bun", "bun")));
        // What its code prints is the console of its account.
        assert_eq!(agent.console(), Some("a"));
    }

    #[test]
    fn the_agent_of_a_runner_of_the_machine_of_the_server_runs_the_native_code_of_every_account_of_its_runtime() {
        let agent = told(
            &serde_json::json!({ "account": "", "environment": "", "runtime": "node", "port": 0, "native": true }),
        );
        assert_eq!((agent.port, agent.native), (0, true));
        // Code marked `runOnNativeProcess`, of any account, in the runtime of its runner : as the server runs it.
        for id in ["a", "b"] {
            assert!(agent.runs_here(Place::Native, &account(id, "node", "node")), "{id}");
        }
        // Code of another runtime runs in the runner of its own runtime ; code of a sandbox runs in its sandbox.
        assert!(!agent.runs_here(Place::Native, &account("a", "bun", "bun")));
        assert!(!agent.runs_here(Place::Sandbox, &account("a", "node", "node")));
        assert!(!agent.runs_here(Place::Sandbox, &account("", "node", "")), "it has no sandbox");
        // Code of an account whose settings name packages runs in the runner which has them, which is another one.
        let with = |packages: &[(&str, &str)]| {
            let mut account = account("a", "node", "node");
            account.environment.packages =
                packages.iter().map(|(name, version)| am_sandbox::Package::new(name, version)).collect();
            account
        };
        assert!(!agent.runs_here(Place::Native, &with(&[("lodash", "4.17.21")])));
        let key = am_sandbox::native::packages_key(&am_sandbox::Node, &[am_sandbox::Package::new("lodash", "4.17.21")]);
        let of_lodash = told(
            &serde_json::json!({ "account": "", "environment": key, "runtime": "node", "port": 0, "native": true }),
        );
        assert!(of_lodash.runs_here(Place::Native, &with(&[("lodash", "4.17.21")])));
        assert!(!of_lodash.runs_here(Place::Native, &with(&[("lodash", "4.17.20")])), "another version");
        assert!(!of_lodash.runs_here(Place::Native, &with(&[])));
        // A package its registry does not take is installed nowhere : the code runs in the runner without packages.
        assert!(agent.runs_here(Place::Native, &with(&[("bad name!", "1")])));
        // What its code prints goes to the log of the server, as it does without an agent : no console of an account.
        assert_eq!(agent.console(), None);
        // Any other agent is the one of a sandbox, whatever is missing from what it was told.
        for sandbox in
            [serde_json::json!({}), serde_json::json!({ "native": false }), serde_json::json!({ "native": "yes" })]
        {
            assert!(!told(&sandbox).native);
        }
        assert_eq!(told(&serde_json::json!({ "port": 70000 })).port, 0, "no port");
    }

    #[test]
    fn the_agent_of_a_runner_of_the_machine_of_the_server_works_in_the_folder_of_the_server() {
        let brief = serde_json::json!({ "am": {}, "appRoot": "/opt/api-maker" });
        let native = serde_json::json!({ "runtime": "node", "native": true });
        assert_eq!(app_root_of(&brief, &native), std::path::PathBuf::from("/opt/api-maker"));
        // The agent of a sandbox works in the folder of its runner, where the uploads of the server are bound.
        let here = std::env::current_dir().expect("a folder");
        assert_eq!(app_root_of(&brief, &serde_json::json!({ "account": "a", "port": 4400 })), here);
        // A server which does not say where it runs : the folder of the runner.
        assert_eq!(app_root_of(&serde_json::json!({}), &native), here);
        assert_eq!(app_root_of(&serde_json::json!({ "appRoot": "" }), &native), here);
    }

    #[test]
    fn what_code_threw_elsewhere_is_what_it_throws_here() {
        let errors = Thrown::Errors(vec![doc! { "code": 409, "message": "closed" }]);
        assert_eq!(read_thrown(written_thrown(errors.clone())), errors);
        let mut exception = Exception::new("x is not defined");
        exception.stack = Some("ReferenceError: x is not defined\n    at main".to_owned());
        exception.fields = doc! { "code": 500 };
        let exception = Thrown::from(exception);
        assert_eq!(read_thrown(written_thrown(exception.clone())), exception);
        let Thrown::Exception(said) = read_thrown(written_thrown(Thrown::NotDone("rows as they arrive"))) else {
            panic!("an exception")
        };
        assert_eq!(said.message, "This request needs what this server does not do yet : rows as they arrive.");
    }

    #[test]
    fn what_the_agents_ask_of_their_server_starts_the_way_a_link_knows_them_by() {
        // Code which does not run in the runner of the agent, and a call for a database its sandbox does not reach :
        // nothing else is asked of a server. A function of a schema is called in the sandbox, whatever its language.
        let all = [RUN_ELSEWHERE, SYS_ELSEWHERE, TOOLS_ELSEWHERE, STORE_ELSEWHERE, ACROSS_ELSEWHERE, PERSON_ELSEWHERE];
        for asked in all {
            assert!(asked.starts_with(am_sandbox::ASKED_BY_AGENT), "{asked}");
        }
        for (at, asked) in all.iter().enumerate() {
            assert!(!all[at + 1..].contains(asked), "{asked} once");
        }
    }

    /// The backend of an agent which answers what is asked of the tools as its server answers it.
    #[derive(Debug)]
    struct ServerOfTools;

    impl Backend for ServerOfTools {
        fn ask<'a>(&'a self, api: &'a str, mut args: Vec<Bson>) -> BoxFuture<'a, Called> {
            Box::pin(async move {
                assert_eq!(api, TOOLS_ELSEWHERE);
                let Some(Bson::Document(asked)) = args.pop() else { panic!("an ask") };
                let outcome = tools_for_an_agent(&asked).await.map(Bson::Document).map_err(|why| {
                    vec![Bson::Document(doc! { "code": crate::consts::status::INTERNAL_SERVER_ERROR, "message": why })]
                });
                Called { outcome, logs: Vec::new(), written: None }
            })
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_agent_asks_its_server_for_the_compiler_and_gets_what_the_server_gets() {
        let tools = am_tools_client::Tools::new(
            am_tools_client::Reach::Elsewhere(Arc::new(ToolsOfTheServer(Arc::new(ServerOfTools)))),
            am_tools_client::Options::default(),
        );
        let code = "const x: number = 1;\nexport = x;\n";
        let made = tools.compile(code).await.expect("answered").expect("compiled");
        assert_eq!(made, crate::tools::tools().compile(code).await.expect("answered").expect("compiled"));
        let refused = tools.compile("let a = ;").await.expect("answered").expect_err("no JavaScript");
        assert!(refused.contains("Expression expected"), "{refused}");
        // A body crosses whole (an image) : here an image which is none, refused in the words of the server's program.
        let not_an_image = tools.compress(vec![0, 1, 2, 255], &am_images::Options::default()).await.expect("answered");
        assert_eq!(not_an_image, Err(am_images::Error::Unsupported(am_images::Format::Unknown)));
    }

    #[test]
    fn a_piece_of_code_is_told_with_where_it_runs() {
        let run = CodeToRun {
            code: Code {
                api_category: "INSTANCES".to_owned(),
                code: "module.exports = 1;".into(),
                hash: Some("-7".to_owned()),
                source_map: None,
                kind: Some("pre_hook".to_owned()),
                name: Some("check".to_owned()),
                source_file: None,
                do_not_return_on_output: true,
            },
            native: Bson::Boolean(true),
            language: Some("javascript".to_owned()),
            runtime: None,
            separate: Some(doc! { "groupName": "reports" }),
        };
        assert_eq!(read_code(&written_code(&run)), run);
        // What says nothing of where it runs says nothing.
        let plain = CodeToRun { native: Bson::Undefined, ..CodeToRun::default() };
        let read = read_code(&written_code(&plain));
        assert_eq!((read.language, read.runtime, read.separate), (None, None, None));
    }
}
