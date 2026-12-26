//! Everything which runs the code of the accounts for one backend : the runners of this machine, and the
//! sandboxes of the accounts.
//!
//! Code of an account runs in the sandboxes of one of its environments ([`Environment`]) : one environment per
//! family of languages, and one per separate sandbox of a custom API. Each environment of each account has a pool of
//! a few sandboxes at most ([`Account::max`], the sandbox count of the account). A sandbox serves many runs at once,
//! so a second one is started in the background while the first one has work and the account may have more; from
//! then on the runs are spread over what is there. A sandbox nothing used for a while is removed. Each run is given
//! the time of its own code : a runner whose code did not end in time takes no more runs, and is ended once the other
//! runs on it are over, each in its own time ; the other runners of its sandbox go on. A sandbox whose last runner it
//! was takes no more runs, and goes once its runs are over. Nothing else stops code which never ends.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use tokio::sync::Notify;

use crate::environment::Environment;
use crate::host::{Host, Start};
use crate::native::{self, Native};
use crate::resources::{OutOfMemory, Resources};
use crate::runtime::Runtimes;
use crate::sandbox::Sandbox;
use crate::through::ThroughAgent;
use crate::usage::Usage;
use crate::{Calls, Error, Job, Link, Ran, There};

/// Where a piece of code runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// In a runner of this machine (`runOnNativeProcess`).
    Native,
    /// In a sandbox of its account.
    Sandbox,
}

/// How the sandboxes of a backend are made.
#[derive(Debug, Clone)]
pub struct Config {
    /// The runtimes code can run on.
    pub runtimes: Runtimes,
    /// The folder of this machine the files of the runners of this machine are written to.
    pub home: PathBuf,
    /// How the runners of this machine are started.
    pub native: native::Options,
    /// Where the sandboxes run.
    pub host: Arc<dyn Host>,
    /// What the names of the sandboxes of this process start with (`AM____48246____user____`).
    pub container_prefix: String,
    /// Folders of this machine every sandbox sees : `this machine:container`.
    pub binds: Vec<String>,
    /// Folders of this machine of which every account has a part of its own, the folder named by its id : the sandboxes
    /// of an account see that part, in the place of the folder, and nothing of the parts of the others. Written as
    /// [`Config::binds`] are (`/srv/uploads:/opt/am/work/uploads` : the sandboxes of `a1` see `/srv/uploads/a1` there).
    pub own_binds: Vec<String>,
    /// Variables of the environment of every sandbox.
    pub env: Vec<String>,
    /// How long a sandbox may take to start.
    pub start_patience: Duration,
    /// A sandbox nothing used for this long is removed, unless its account says otherwise ([`Sandboxes::sweep_with`]);
    /// so is a runner of this machine of a set of packages. [`Duration::MAX`] : never.
    pub idle: Duration,
    /// The most runners of a runtime a sandbox has, when neither its account nor its limits say another number
    /// ([`Resources::most_runners`]) : the cores of the machine. While all of them are busy, one more starts. At least one.
    pub runners: usize,
    /// Who takes what the code in the sandboxes prints.
    pub output: Option<Arc<dyn Output>>,
}

/// Takes what the code of the accounts prints in their sandboxes (`console.log`).
pub trait Output: Send + Sync + std::fmt::Debug {
    /// Code of this account printed this text.
    fn printed(&self, account: &str, text: &str);
}

/// What the backend is started with, as the agents of its sandboxes read it (JSON). It holds what opens the
/// databases : it is never printed.
#[derive(Clone)]
pub struct Brief(Arc<[u8]>);

impl Brief {
    /// The brief of this JSON.
    #[must_use]
    pub fn new(json: Vec<u8>) -> Self {
        Self(Arc::from(json))
    }

    /// The JSON.
    #[must_use]
    pub fn json(&self) -> &[u8] {
        &self.0
    }
}

impl std::fmt::Debug for Brief {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Brief(…)")
    }
}

/// How the agents of the runners are started : the core of API Maker inside the runners which have it, in the
/// sandboxes and on this machine ([`crate::native`]). An agent reads the databases itself, and answers what the code
/// of a run asks of `g.sys` in the process of its runner : no frame goes to the backend for such a call.
#[derive(Clone)]
pub struct Agents {
    /// What the agents are handed.
    pub brief: Brief,
    /// The build an agent has to be made from : one of another build is not started, its runner works without it.
    /// `None` : any build.
    pub build: Option<String>,
    /// How long an agent may take to start.
    pub patience: Duration,
    /// What answers what an agent asks of the backend : code which does not run in its own runner.
    pub asks: Option<Arc<dyn Calls>>,
}

impl std::fmt::Debug for Agents {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Agents")
            .field("build", &self.build)
            .field("patience", &self.patience)
            .finish_non_exhaustive()
    }
}

impl Agents {
    /// Starts the agent of a runner which just opened, when it has one of the right build : the runner in the
    /// sandbox of `account` for `environment`, which answers on `port`. A runner whose agent does not start works as
    /// a runner without one.
    pub(crate) async fn start(&self, link: &Link, account: &str, environment: &str, runtime: &str, port: u16) {
        match self.started(link, &told(account, environment, runtime, port, false)).await {
            Some(Ok(took)) => {
                tracing::info!(admin = account, environment, port, ?took, "the agent of a runner started");
            }
            Some(Err(said)) => tracing::warn!(
                admin = account,
                environment,
                port,
                said,
                "the agent of a runner did not start : the runner works without it"
            ),
            None => {}
        }
    }

    /// Starts the agent of a runner of this machine which just started ([`crate::native`]), when it has one of the
    /// right build : one agent for the code of every account its runner runs, which is code of `runtime` with these
    /// packages (`packages`, [`crate::native::packages_key`] : empty for none). A runner whose agent does not start
    /// works as a runner without one : the backend answers what its code asks.
    pub(crate) async fn start_native(&self, link: &Link, runtime: &str, packages: &str) {
        match self.started(link, &told("", packages, runtime, 0, true)).await {
            Some(Ok(took)) => tracing::info!(runtime, ?took, "the agent of a runner of this machine started"),
            Some(Err(said)) => tracing::warn!(
                runtime,
                said,
                "the agent of a runner of this machine did not start : the runner works without it"
            ),
            None => {}
        }
    }

    /// Starts the agent of a runner, which is told what it runs in (`told`, JSON) : how long that took, or what the
    /// agent said when it could not start. `None` for a runner without an agent, or with one of another build : it is
    /// not started.
    async fn started(&self, link: &Link, told: &[u8]) -> Option<Result<Duration, String>> {
        let build = link.hello().agent.as_deref()?;
        if self.build.as_deref().is_some_and(|wanted| wanted != build) {
            tracing::debug!(build, wanted = ?self.build, runtime = %link.hello().runtime, "the agent of a runner is of another build : it is not started");
            return None;
        }
        let started = Instant::now();
        let start = link.start_agent(self.brief.json(), told, self.asks.clone(), self.patience).await;
        Some(start.map(|()| started.elapsed()))
    }
}

/// What the agent of a runner is told it runs in (`sandbox` of the frame which starts it, JSON) : the account, the
/// environment and the port of its sandbox, and the runtime of its runner. `native` for a runner of this machine, which
/// runs the code of every account : it has no account and no port of its own, and its environment is the packages it
/// has ([`crate::native::packages_key`], empty for none).
fn told(account: &str, environment: &str, runtime: &str, port: u16, native: bool) -> Vec<u8> {
    let mut told = br#"{"account":"#.to_vec();
    am_value::json::write_string(&mut told, account);
    told.extend_from_slice(br#","environment":"#);
    am_value::json::write_string(&mut told, environment);
    told.extend_from_slice(br#","runtime":"#);
    am_value::json::write_string(&mut told, runtime);
    told.extend_from_slice(format!(r#","port":{port}"#).as_bytes());
    if native {
        told.extend_from_slice(br#","native":true"#);
    }
    told.push(b'}');
    told
}

/// What runs code for a backend which is itself the agent of a sandbox : the core of API Maker inside a runner. Its
/// code runs in that very runner, and it has no sandboxes of its own ([`Sandboxes::inside`]).
pub trait Inside: Send + Sync + std::fmt::Debug {
    /// Runs code of the account the sandbox belongs to, in the runner of this process.
    fn run<'a>(
        &'a self,
        place: Place,
        account: &'a Account,
        job: &'a Job,
        calls: Arc<dyn Calls>,
        patience: Duration,
    ) -> futures_util::future::BoxFuture<'a, Result<(Ran, RanBy), Error>>;

    /// The runner of this process, as the place things are asked of ([`There`]).
    fn reach<'a>(&'a self, account: &'a Account) -> futures_util::future::BoxFuture<'a, Result<Arc<dyn There>, Error>>;

    /// The runner of this process, for what the backend wants done on its own machine.
    fn here<'a>(&'a self, runtime: &'a str) -> futures_util::future::BoxFuture<'a, Result<Arc<dyn There>, Error>>;

    /// The runner did not do in time what it was asked : what it runs may hold it. The backend which started it is told
    /// ([`crate::HELD`]) : it gives the runner no more runs, and ends it once the runs on it are over.
    fn give_up(&self);
}

/// What runs in each runner of a sandbox of an account when the runner started, before it takes runs : the process
/// initializers of the account (`runAllProcessInitializers`). A runner is a process of its own, with a `g.shared` of
/// its own : this runs once in every runner, in the first one of a sandbox when the sandbox started, and in each one a
/// busy sandbox opens later.
pub trait Starting: Send + Sync + std::fmt::Debug {
    /// A runner of a sandbox of this account started : called once for each runner.
    fn started<'a>(&'a self, account: &'a Account, sandbox: &'a Fresh) -> futures_util::future::BoxFuture<'a, ()>;
}

/// A runner which just started in a sandbox, before it takes runs : of the runtime of the environment of the sandbox.
/// Or a runner [`Sandboxes::every_runner`] gave, to run one piece of code in each runner of a sandbox.
pub struct Fresh {
    link: Arc<crate::Link>,
    port: u16,
    runner: usize,
    /// The key of the environment of its sandbox ([`Environment::key`]).
    environment: String,
    /// What its sandbox may take, and its launcher : who says why the runner ended, when it does.
    resources: Resources,
    launcher: ThroughAgent,
    /// The sandbox, and its pool, of a runner which takes runs already : a runner whose code did not end in time is set
    /// aside there ([`Sandboxes::run_in`]). `None` for a runner which just started.
    pool: Option<(String, Arc<Entry>)>,
}

impl Fresh {
    /// The port of this machine the sandbox answers on.
    #[must_use]
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Which runner of its sandbox this is, in the order they were opened : 1 for the one the sandbox started with.
    #[must_use]
    pub fn runner(&self) -> usize {
        self.runner
    }

    /// The runtime of the runner (`node v24.10.0`).
    #[must_use]
    pub fn runtime(&self) -> &str {
        &self.link.hello().runtime
    }

    /// The key of the environment of its sandbox ([`Environment::key`]) : `node`, `group:reports`.
    #[must_use]
    pub fn environment(&self) -> &str {
        &self.environment
    }

    /// Runs code in this runner.
    ///
    /// # Errors
    ///
    /// What [`crate::Link::run`] gives.
    pub async fn run(&self, job: &Job, calls: Arc<dyn Calls>, patience: Duration) -> Result<Ran, Error> {
        match self.link.run(job, calls, Some(patience)).await {
            Err(error) => Err(said_why(error, &self.link, &self.launcher, &self.resources).await),
            ran => ran,
        }
    }
}

/// The error of a run whose runner ended ([`Error::Gone`]) with the reason, when it was memory : the launcher of its sandbox
/// knows it ([`Usage::ended`]). Any other error is what it is.
async fn said_why(error: Error, link: &Link, launcher: &ThroughAgent, resources: &Resources) -> Error {
    let Some(pid) = link.hello().pid.filter(|_| matches!(error, Error::Gone) && !link.is_hung_up()) else {
        return error;
    };
    let Some(usage) = launcher.usage().await else { return error };
    let Some(ended) = usage.ended(pid) else { return error };
    match OutOfMemory::of(&ended.why, &ended.said, resources) {
        Some(why) => Error::OutOfMemory(why),
        None => {
            tracing::warn!(runtime = %link.hello().runtime, how = %ended.how, said = %ended.said, "a runner ended while it ran code");
            error
        }
    }
}

/// How many ports a new sandbox tries, when something takes the free ones before the sandbox does.
const START_ATTEMPTS: usize = 5;

/// What a run needs to know of its account.
#[derive(Debug, Clone, PartialEq)]
pub struct Account {
    /// The id of the account : its sandboxes are its own.
    pub id: String,
    /// The most sandboxes the environment of the account has at a time : its sandbox count.
    pub max: usize,
    /// Where the code runs.
    pub environment: Environment,
    /// The run goes to one of the oldest sandboxes of the environment, this many of them (`x-am-run-in-sandbox`) :
    /// with 1 every run of a request meets the same runner.
    pub among_oldest: Option<usize>,
    /// How long a sandbox of the environment takes runs before a new one takes its place (`autoRestart` of a group of
    /// separate sandboxes, `automaticSandboxRestartInSeconds` of the account) : the new one starts while the old one
    /// still takes runs, then the old one takes no more and goes once its runs are over. No run fails for it. `None` :
    /// a sandbox takes runs for as long as it is there.
    pub restart: Option<Duration>,
}

impl Account {
    /// The pool of the account and its environment : what tells its sandboxes from the others, on every server of an
    /// installation (`<account>|<environment>`).
    #[must_use]
    pub fn pool_key(&self) -> String {
        pool_key(&self.id, &self.environment.key)
    }

    /// The most sandboxes the pool has.
    fn most_sandboxes(&self) -> usize {
        self.max
    }
}

/// The name of the pool of an environment of an account.
fn pool_key(account: &str, environment: &str) -> String {
    format!("{account}|{environment}")
}

/// What ran a piece of code, for the caller who asks (`runBy` of the meta data of an answer).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RanBy {
    /// The port of this machine the sandbox answers on. `None` for a runner of this machine.
    pub port: Option<u16>,
    /// The run asked for one of the oldest sandboxes of its account ([`Account::among_oldest`]) and one was
    /// there : it was handed to that sandbox. `false` for a run which got a sandbox the way every run does.
    pub handed: bool,
    /// How long the run waited for its sandbox : for a free one, for a new one to start, for its runner.
    pub waited: Duration,
}

/// The runner of an environment in a sandbox of an account, reached for what the backend asks of it without code
/// asking ([`Sandboxes::reach`]).
pub struct Reached {
    there: Arc<dyn There>,
    /// The sandbox of the runner, and the runner. None for the runner of this process ([`Sandboxes::inside`]).
    entry: Option<(Arc<Entry>, Arc<crate::Link>)>,
    pool: String,
    /// How long it took to reach the runner : to wait for a sandbox, for a new one to start.
    pub waited: Duration,
}

impl Reached {
    /// The runner, as the place things are asked of.
    #[must_use]
    pub fn there(&self) -> &Arc<dyn There> {
        &self.there
    }

    /// The port of this machine the sandbox answers on.
    #[must_use]
    pub fn port(&self) -> u16 {
        self.entry.as_ref().map_or(0, |(entry, _)| entry.sandbox.port)
    }
}

impl std::fmt::Debug for Reached {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Reached").field("port", &self.port()).field("waited", &self.waited).finish()
    }
}

struct Entry {
    sandbox: Sandbox,
    /// The image the sandbox was started from.
    image: String,
    /// The programs of the backend it houses, when it is a house ([`crate::house`]).
    guests: Option<Arc<crate::house::Guests>>,
    /// The most a house may take of its machine.
    limits: crate::house::Limits,
    /// What a sandbox which runs code may take of its machine : what its environment said when it started.
    resources: Resources,
    /// The time of processors it had used when it was last looked at, and when that was ([`Sandboxes::snapshot`]).
    looked_at: parking_lot::Mutex<Option<(Instant, Duration)>>,
    created: Instant,
    /// When it started, by the clock of this machine : what the servers of an installation compare to find the oldest
    /// sandboxes of an account ([`Sandboxes::taking_runs`]).
    born: std::time::SystemTime,
    used: Arc<parking_lot::Mutex<Instant>>,
    /// The sandbox is not given to new runs any more.
    retired: std::sync::atomic::AtomicBool,
}

impl Entry {
    /// The programs of the backend which run in it.
    fn guests(&self) -> usize {
        self.guests.as_ref().map_or(0, |guests| guests.running())
    }

    /// It takes no more programs of the backend.
    fn is_over(&self) {
        if let Some(guests) = &self.guests {
            guests.over.store(true, Ordering::Release);
        }
    }
}

/// The most the sandboxes of an account may take of their machine : a house has limits of its own, the others the ones of
/// their environment.
fn limits_of(account: &Account) -> crate::house::Limits {
    match &account.environment.house {
        Some(plan) => plan.limits,
        None => account.environment.resources.limits(),
    }
}

/// How long a house which gave its place to another one waits for its last guest, at the most.
const LAST_GUEST: Duration = Duration::from_secs(15 * 60);

/// A sandbox which takes runs, as the servers of an installation tell each other ([`Sandboxes::taking_runs`]) : the
/// runs of `x-am-run-in-sandbox` go to the oldest ones of an account, on whichever server they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Taking {
    /// The port of this machine it answers on.
    pub port: u16,
    /// When it started, by the clock of this machine.
    pub since: std::time::SystemTime,
}

/// What a run does about the sandboxes it found ([`decide`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Use the sandbox at this place of the candidates; with `true`, start one more in the background.
    Use(usize, bool),
    /// Wait : the account has all its sandboxes, and the ones it may use are starting.
    Wait,
    /// Start a sandbox and use it.
    Start,
}

/// What a run does, from the sandboxes of its pool : `ready` are there (the oldest first), `starting` are being
/// started, `max` is the sandbox count of the account, `among_oldest` what the request asks for, `turn` the turn of
/// the run (the runs are spread over the sandboxes round robin).
///
/// - Without a sandbox it may use, a run starts one while the account may have more, else waits for one.
/// - With some, it uses them in turn, and while the account may have more it starts one more in the background,
///   unless the request asks for the oldest ones (its runs meet the same sandbox).
#[must_use]
pub fn decide(ready: usize, starting: usize, max: usize, among_oldest: Option<usize>, turn: usize) -> Decision {
    let max = max.max(1);
    let candidates = match among_oldest {
        Some(count) => count.max(1).min(ready),
        None => ready,
    };
    if candidates == 0 {
        return if ready + starting >= max { Decision::Wait } else { Decision::Start };
    }
    let more = among_oldest.is_none() && ready + starting < max;
    Decision::Use(turn % candidates, more)
}

/// The sandboxes of a pool which take runs, the oldest first.
fn taking(pool: &Pool) -> Vec<Taking> {
    pool.entries
        .lock()
        .iter()
        .filter(|entry| !entry.retired.load(Ordering::Acquire))
        .map(|entry| Taking { port: entry.sandbox.port, since: entry.born })
        .collect()
}

/// Whether a new sandbox takes the place of this one : it took runs for as long as its account says ([`Account::restart`]),
/// or its account gives its sandboxes other resources since it started. (A house follows its limits itself.)
fn is_expired(entry: &Entry, account: &Account) -> bool {
    account.restart.is_some_and(|after| entry.created.elapsed() >= after)
        || (entry.guests.is_none() && entry.resources != account.environment.resources)
}

#[derive(Default)]
struct Pool {
    entries: parking_lot::Mutex<Vec<Arc<Entry>>>,
    starting: AtomicUsize,
    changed: Notify,
    turn: AtomicUsize,
}

/// One sandbox which is being started, counted in its pool for as long as this value lives. However its start ends
/// (it is there, it could not be started, its start panicked, the run which asked for it is not waited for any
/// more), the count goes down and who waits for a sandbox looks again.
///
/// A count which stays up after a start which never ended leaves every run of the account waiting for a sandbox
/// which never comes ([`Decision::Wait`]), until the process starts again.
struct Starts(Arc<Pool>);

impl Starts {
    fn count(pool: &Arc<Pool>) -> Self {
        pool.starting.fetch_add(1, Ordering::AcqRel);
        Self(Arc::clone(pool))
    }
}

impl Drop for Starts {
    fn drop(&mut self) {
        self.0.starting.fetch_sub(1, Ordering::AcqRel);
        self.0.changed.notify_waiters();
    }
}

/// How far two looks at a sandbox are apart for the processors it takes to be the ones it takes now : nearer they say
/// little, and what it took an hour ago is no news.
const LOOKS: std::ops::Range<Duration> = Duration::from_millis(200)..Duration::from_secs(60);
/// How long the second look waits, when there was no first one in that time.
const LOOK_AGAIN: Duration = Duration::from_millis(250);

/// A sandbox as the admin panel shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct SandboxInfo {
    /// The account.
    pub account: String,
    /// The environment of the account (`node`, `bun`, `group:reports`).
    pub environment: String,
    /// The name of the sandbox.
    pub name: String,
    /// The port of this machine it answers on.
    pub port: u16,
    /// The image it was started from.
    pub image: String,
    /// Its runners which are open.
    pub runners: usize,
    /// Its runners which are being opened ([`crate::Sandbox::opening`]).
    pub opening: usize,
    /// The runs which are not over.
    pub running: usize,
    /// How long it is there.
    pub age: Duration,
    /// How long nothing used it.
    pub idle: Duration,
    /// What it may take of its machine since it started.
    pub resources: Resources,
    /// What it takes, as its launcher says it. `None` for one which did not say it in time.
    pub usage: Option<Usage>,
    /// How many processors it takes now : `1.5` is one and a half.
    pub processors: Option<f64>,
}

/// The runners and the sandboxes of a backend.
pub struct Sandboxes {
    config: Config,
    native: Native,
    pools: parking_lot::Mutex<HashMap<String, Arc<Pool>>>,
    /// The images of the environments, by what the environments are made of : an image is made ready by the first
    /// run which needs it, while the runs of the other images go on.
    images: parking_lot::Mutex<HashMap<String, Arc<tokio::sync::OnceCell<String>>>>,
    /// What runs in a sandbox when it started.
    starting: std::sync::OnceLock<Arc<dyn Starting>>,
    /// What runs each runtime, as the last runner of it which started said (`node v22.17.0`).
    reported: parking_lot::Mutex<HashMap<&'static str, String>>,
    /// This value as it is shared ([`Sandboxes::shared`]), for the sandboxes started in the background.
    me: std::sync::Weak<Self>,
    /// Whether this process started a sandbox : what is left of them goes when the process stops.
    pools_started: std::sync::atomic::AtomicBool,
    /// How the agents of the sandboxes are started. Without it no agent is.
    agents: std::sync::OnceLock<Arc<Agents>>,
    /// This process is the agent of a sandbox itself : its code runs in its own runner.
    inside: Option<Arc<dyn Inside>>,
}

impl std::fmt::Debug for Sandboxes {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Sandboxes")
            .field("pools", &self.pools.lock().len())
            .field("prefix", &self.config.container_prefix)
            .finish_non_exhaustive()
    }
}

/// Forgets that an image was made ready, unless it is being made ready now : the next one who asks for it looks for it
/// on the machine again.
fn forget_ready(images: &mut HashMap<String, Arc<tokio::sync::OnceCell<String>>>, key: &str) {
    if images.get(key).is_some_and(|cell| cell.initialized()) {
        images.remove(key);
    }
}

/// What tells two environments apart for their images : their runtime, version, packages and Dockerfile.
fn image_key(environment: &Environment) -> String {
    let mut hash = crate::docker::Fnv::default();
    hash.add(environment.runtime.name().as_bytes());
    hash.add(environment.version().as_bytes());
    for package in &environment.packages {
        hash.add(package.name.as_bytes());
        hash.add(package.version.as_bytes());
    }
    hash.add(environment.dockerfile.as_deref().unwrap_or_default().as_bytes());
    hash.add(environment.permissions.key().as_bytes());
    hash.add(&[u8::from(environment.house.is_some())]);
    format!("{:016x}", hash.value())
}

impl Sandboxes {
    /// Nothing is started yet : a runner starts when the first code for it arrives. An environment gets one sandbox
    /// at a time this way; [`Sandboxes::shared`] gives it as many as it may have.
    #[must_use]
    pub fn new(config: Config) -> Self {
        Self::made(config, std::sync::Weak::new(), None)
    }

    /// The sandboxes of a process which is the agent of a sandbox itself : there are none. Its code runs in the
    /// runner of the process ([`Inside`]), and nothing is ever started.
    #[must_use]
    pub fn inside(config: Config, inside: Arc<dyn Inside>) -> Arc<Self> {
        Arc::new_cyclic(|me| Self::made(config, me.clone(), Some(inside)))
    }

    /// Whether this process is the agent of a sandbox itself.
    #[must_use]
    pub fn is_inside(&self) -> bool {
        self.inside.is_some()
    }

    /// The folders of this machine the sandboxes of an account see : the ones of every sandbox, and the parts which are
    /// the account's own ([`Config::own_binds`]). An id which names no folder has no part.
    fn binds_of(&self, account: &str) -> Vec<String> {
        let own = self.config.own_binds.iter().filter_map(|bind| crate::host::own_bind(bind, account));
        self.config.binds.iter().cloned().chain(own).collect()
    }

    /// [`Sandboxes::binds_of`] for a sandbox which starts now : the parts of the account are made where they are not there
    /// (a container can not be started with a folder which is missing, or gets one made by its engine, which is not
    /// ours). A sandbox goes without a part which can not be made.
    async fn made_binds_of(&self, account: &str) -> Vec<String> {
        let mut binds = self.config.binds.clone();
        for bind in self.config.own_binds.iter().filter_map(|bind| crate::host::own_bind(bind, account)) {
            let Some((folder, _)) = crate::host::bound(&bind) else { continue };
            match tokio::fs::create_dir_all(&folder).await {
                Ok(()) => binds.push(bind),
                Err(error) => {
                    tracing::warn!(admin = account, folder = %folder.display(), %error, "a folder of an account can not be made : its sandboxes go without it");
                }
            }
        }
        binds
    }

    /// Where code of `account` which runs at `place` finds the file or the folder `path` of this machine : its place in
    /// the sandbox, for a sandbox which sees only the folders of this machine it is given ([`Config::binds`],
    /// [`Config::own_binds`] : a container), by the first of them `path` is in. The files a form sent to a custom API
    /// are in the folder of the uploads of its account, which a container has at `/opt/am/work/uploads`.
    ///
    /// `None` where the code sees the files of this machine where they are (a runner of this machine, a sandbox of a
    /// host which says so : [`Host::sees_this_machine`], the runner of this process when it is the agent of a
    /// sandbox), and for a path which is in no folder a sandbox of the account is given, or which leads out of one
    /// (`..`).
    #[must_use]
    pub fn seen_at(&self, place: Place, account: &str, path: &std::path::Path) -> Option<String> {
        if !self.sees_through_binds(place) {
            return None;
        }
        self.binds_of(account).iter().filter_map(|bind| crate::host::bound(bind)).find_map(|(outside, inside)| {
            let rest = path.strip_prefix(&outside).ok()?;
            let mut seen = inside;
            for part in rest.components() {
                let std::path::Component::Normal(part) = part else { return None };
                seen.push('/');
                seen.push_str(part.to_str()?);
            }
            Some(seen)
        })
    }

    /// The file or the folder of this machine which code of `account` that ran at `place` names `path` : the way back of
    /// [`Sandboxes::seen_at`], by the first folder a sandbox is given whose place in the sandbox `path` is in.
    ///
    /// `None` where the code sees the files of this machine where they are, and for a path which is in no folder a
    /// sandbox of the account is given, or which leads out of one (`..`) : nothing outside of those folders is ever
    /// named.
    #[must_use]
    pub fn of_this_machine(&self, place: Place, account: &str, path: &str) -> Option<std::path::PathBuf> {
        if !self.sees_through_binds(place) {
            return None;
        }
        self.binds_of(account).iter().filter_map(|bind| crate::host::bound(bind)).find_map(|(outside, inside)| {
            let rest = path.strip_prefix(inside.as_str())?;
            if !(rest.is_empty() || rest.starts_with('/')) {
                return None;
            }
            let mut found = outside;
            for part in rest.split('/') {
                match part {
                    "" | "." => {}
                    ".." => return None,
                    part => found.push(part),
                }
            }
            Some(found)
        })
    }

    /// Whether code which runs at `place` sees the folders of this machine at the places its sandbox is given them
    /// ([`Config::binds`], [`Config::own_binds`]), not where they are.
    fn sees_through_binds(&self, place: Place) -> bool {
        place == Place::Sandbox && self.inside.is_none() && !self.config.host.sees_this_machine()
    }

    /// Says how the agents of the runners are started. Set once : later calls change nothing. The sandboxes and the
    /// runners of this machine which start from then on have agents.
    pub fn with_agents(&self, agents: Agents) {
        let agents = Arc::new(agents);
        if self.agents.set(Arc::clone(&agents)).is_ok() {
            self.native.with_agents(agents);
        }
    }

    /// Whether the sandboxes have agents ([`Sandboxes::with_agents`]).
    #[must_use]
    pub fn has_agents(&self) -> bool {
        self.agents.get().is_some()
    }

    /// The runners of this machine : the code marked to run outside of its sandbox (`runOnNativeProcess`).
    #[must_use]
    pub fn native(&self) -> &Native {
        &self.native
    }

    /// [`Sandboxes::new`], shared : while its sandboxes are in use, an environment gets more of them, up to the most
    /// it may have ([`Account::max`]). A new one starts in the background : no run waits for it.
    #[must_use]
    pub fn shared(config: Config) -> Arc<Self> {
        Arc::new_cyclic(|me| Self::made(config, me.clone(), None))
    }

    fn made(config: Config, me: std::sync::Weak<Self>, inside: Option<Arc<dyn Inside>>) -> Self {
        let native = Native::new(config.runtimes.clone(), config.home.clone(), config.native.clone());
        Self {
            config,
            native,
            pools: parking_lot::Mutex::default(),
            pools_started: std::sync::atomic::AtomicBool::new(false),
            images: parking_lot::Mutex::default(),
            starting: std::sync::OnceLock::new(),
            reported: parking_lot::Mutex::default(),
            me,
            agents: std::sync::OnceLock::new(),
            inside,
        }
    }

    /// What runs a runtime, as the last runner of it which started said (`node v22.17.0`). `None` until a runner of
    /// the runtime started.
    #[must_use]
    pub fn runtime(&self, runtime: &str) -> Option<String> {
        self.reported.lock().get(runtime).cloned()
    }

    /// What runs every runtime a runner of it started for, by runtime (`("node", "node v22.17.0")`), sorted.
    #[must_use]
    pub fn reported(&self) -> Vec<(String, String)> {
        let mut known: Vec<(String, String)> =
            self.reported.lock().iter().map(|(runtime, said)| ((*runtime).to_owned(), said.clone())).collect();
        known.sort_unstable();
        known
    }

    fn note_runtime(&self, runtime: &'static str, said: &str) {
        if !said.is_empty() && self.reported.lock().get(runtime).map(String::as_str) != Some(said) {
            self.reported.lock().insert(runtime, said.to_owned());
        }
    }

    /// Says what runs in a sandbox when it started. Set once : later calls change nothing.
    pub fn when_started(&self, starting: Arc<dyn Starting>) {
        let _ = self.starting.set(starting);
    }

    /// The runtimes code can run on.
    #[must_use]
    pub fn runtimes(&self) -> &Runtimes {
        &self.config.runtimes
    }

    /// Where the sandboxes run.
    #[must_use]
    pub fn host(&self) -> &Arc<dyn Host> {
        &self.config.host
    }

    /// The most runners of a runtime one sandbox opens while all of its runners are busy, when nothing holds the sandbox
    /// ([`Config::runners`]).
    #[must_use]
    pub fn most_runners(&self) -> usize {
        self.config.runners.max(1)
    }

    /// The most runners a sandbox of an environment opens on this machine ([`Resources::most_runners`]).
    #[must_use]
    pub fn most_runners_of(&self, environment: &Environment) -> usize {
        environment.resources.most_runners(environment.runtime.needs(), self.most_runners())
    }

    /// Removes the sandboxes an earlier process of this server left behind (`stopAllContainersOfInitial`).
    pub async fn remove_leftovers(&self) {
        if self.inside.is_some() {
            return;
        }
        for name in self.config.host.names(&self.config.container_prefix).await {
            tracing::info!(container = %name, "removing a sandbox an earlier process left behind");
            self.config.host.remove(&name).await;
        }
    }

    /// Runs code where it belongs, and says what ran it. `patience` is how long the code may take once a runner took
    /// it, whichever runner that is : one of the runners of a sandbox, or the runner of this machine
    /// (`runOnNativeProcess`). The time it waited for a runner, and for a sandbox to start, is not counted. A runner
    /// whose code did not end in time ([`Error::TimedOut`]) is set aside : it takes no more runs, and is ended once
    /// the other runs on it are over, each in its own time. The other runners of its sandbox go on, and the next code
    /// for this machine meets a new runner.
    ///
    /// # Errors
    ///
    /// [`Error::Sandbox`] when the sandbox of the account can not be made ready, and what [`crate::Link::run`]
    /// gives.
    pub async fn run(
        &self,
        place: Place,
        account: &Account,
        job: &Job,
        calls: Arc<dyn Calls>,
        patience: Duration,
    ) -> Result<(Ran, RanBy), Error> {
        self.run_job(place, account, job, None, calls, patience).await
    }

    /// [`Sandboxes::run`] of a job which names the state of the utility classes of the account
    /// ([`Job::classes_version`]) without holding them : a runner which has other ones runs nothing and says so
    /// ([`Ran::missing_classes`]), and the job goes again to that very runner with the classes `classes` gives. Sent
    /// to whichever runner comes next instead, it would meet one which has them while this one never got them : in a
    /// pool of several sandboxes (or of several runners) only the oldest one would ever answer.
    ///
    /// # Errors
    ///
    /// See [`Sandboxes::run`].
    pub async fn run_with_classes(
        &self,
        place: Place,
        account: &Account,
        job: &Job,
        classes: &(dyn Fn() -> Vec<bson::Document> + Send + Sync),
        calls: Arc<dyn Calls>,
        patience: Duration,
    ) -> Result<(Ran, RanBy), Error> {
        self.run_job(place, account, job, Some(classes), calls, patience).await
    }

    async fn run_job(
        &self,
        place: Place,
        account: &Account,
        job: &Job,
        classes: Option<&(dyn Fn() -> Vec<bson::Document> + Send + Sync)>,
        calls: Arc<dyn Calls>,
        patience: Duration,
    ) -> Result<(Ran, RanBy), Error> {
        // The job again, with the classes, for the runner which said it has other ones.
        let with_classes =
            |classes: &(dyn Fn() -> Vec<bson::Document> + Send + Sync)| Job { classes: Some(classes()), ..job.clone() };
        if let Some(inside) = &self.inside {
            let ran = inside.run(place, account, job, Arc::clone(&calls), patience).await?;
            return match classes {
                Some(classes) if ran.0.missing_classes => {
                    inside.run(place, account, &with_classes(classes), calls, patience).await
                }
                _ => Ok(ran),
            };
        }
        let runtime = account.environment.runtime.name();
        if place == Place::Native {
            // On this machine with the packages of its environment : the ones of the settings of its account, and the
            // version of its runtime its admin chose for the native code (the program of the PATH of the backend when
            // none). Its runtime, its packages and its toolchain have one runner : the job goes to it again.
            let packages = &account.environment.packages;
            let asked = Instant::now();
            let toolchain = self.native.toolchain_of(&account.id, runtime, patience).await?;
            // The time it waited for its toolchain (a version being installed) is counted : the code may take what is
            // left, at least a second, never more than its own time.
            let patience = patience.saturating_sub(asked.elapsed()).max(Duration::from_secs(1)).min(patience);
            let kit = native::Kit {
                packages,
                toolchain: toolchain.as_ref(),
                permissions: Some(&account.environment.permissions),
            };
            let mut ran = self.native.run_with(runtime, kit, job, Arc::clone(&calls), Some(patience)).await?;
            if let Some(classes) = classes.filter(|_| ran.missing_classes) {
                ran = self.native.run_with(runtime, kit, &with_classes(classes), calls, Some(patience)).await?;
            }
            return Ok((ran, RanBy { port: None, handed: false, waited: Duration::ZERO }));
        }
        let asked = Instant::now();
        let key = account.pool_key();
        // A runner which was set aside after it was handed this run sends it back unsent ([`Error::Aside`]) : another
        // runner takes it, once.
        for attempt in 1..=2 {
            let (entry, handed, link) = self.in_use(account).await?;
            let waited = asked.elapsed();
            let mut ran = link.run(job, Arc::clone(&calls), Some(patience)).await;
            if let (Ok(done), Some(classes)) = (&ran, classes)
                && done.missing_classes
            {
                ran = link.run(&with_classes(classes), Arc::clone(&calls), Some(patience)).await;
            }
            *entry.used.lock() = Instant::now();
            match ran {
                Ok(ran) => {
                    // The agent of the runner said meanwhile that the runner holds code which did not end in time.
                    if link.is_held() {
                        self.held(&key, &entry, &link).await;
                    }
                    return Ok((ran, RanBy { port: Some(entry.sandbox.port), handed, waited }));
                }
                Err(Error::Aside) if attempt == 1 => {}
                Err(Error::Aside) => return Err(Error::Gone),
                Err(error) => {
                    let error = said_why(error, &link, &entry.sandbox.through_agent(), &entry.resources).await;
                    match &error {
                        // Code which did not end holds its runner : the runner takes no more runs, and ends once the
                        // other runs on it are over. Its sandbox does, when it was the last runner of the sandbox.
                        Error::TimedOut(_) => self.held(&key, &entry, &link).await,
                        // The runner was let go : its sandbox goes on.
                        Error::Gone if link.is_hung_up() => {}
                        // The runner ended, with the runs on it : the other runners of its sandbox go on with theirs.
                        Error::Gone | Error::OutOfMemory(_) if entry.sandbox.has_another(&link).await => {
                            tracing::warn!(admin = %account.id, port = entry.sandbox.port, %error, "a runner of a sandbox ended : the others go on");
                        }
                        _ => {
                            tracing::warn!(admin = %account.id, port = entry.sandbox.port, %error, "a sandbox is removed");
                            self.retire(&key, &entry).await;
                        }
                    }
                    return Err(error);
                }
            }
        }
        Err(Error::Gone)
    }

    /// The sandboxes of every pool.
    fn entries(&self) -> Vec<Arc<Entry>> {
        let pools: Vec<Arc<Pool>> = self.pools.lock().values().cloned().collect();
        pools.iter().flat_map(|pool| pool.entries.lock().clone()).collect()
    }

    /// API Maker's own data changed (one collection, or all of it) : every agent is told, in the sandboxes and in the
    /// runners of this machine, in the line of what it is sent, so the next run it is sent meets what is there now.
    pub fn changed(&self, collection: Option<&str>) {
        if self.agents.get().is_none() {
            return;
        }
        for entry in self.entries() {
            entry.sandbox.changed(collection);
        }
        self.native.changed(collection);
    }

    /// Waits until the agents finished what the calls they answered left behind, each at most `patience` : the ones of
    /// the sandboxes and the ones of the runners of this machine.
    pub async fn settle(&self, patience: Duration) {
        if self.agents.get().is_none() {
            return;
        }
        let links: Vec<Arc<Link>> = self.entries().iter().flat_map(|entry| entry.sandbox.natives()).collect();
        let in_sandboxes = futures_util::future::join_all(links.iter().map(|link| link.settle(patience)));
        futures_util::future::join(in_sandboxes, self.native.settle(patience)).await;
    }

    /// Who takes what the code of the account prints : its console.
    fn printed_of(&self, account: &Account) -> Option<crate::link::Printed> {
        self.config.output.as_ref().map(|output| {
            let (output, of_account) = (Arc::clone(output), account.id.clone());
            Arc::new(move |text: &str| output.printed(&of_account, text)) as crate::link::Printed
        })
    }

    /// A sandbox of the account and its runner which takes the run, with whether the run asked for one of the oldest
    /// sandboxes and found one at once. A sandbox whose every runner ended goes, and another one is looked for, once.
    async fn in_use(&self, account: &Account) -> Result<(Arc<Entry>, bool, Arc<crate::Link>), Error> {
        for attempt in 1..=2 {
            let (entry, handed) = self.sandbox_of(account).await?;
            if let Some(link) = self.link_of(account, &entry).await? {
                return Ok((entry, handed, link));
            }
            tracing::warn!(admin = %account.id, port = entry.sandbox.port, attempt, "no runner of a sandbox takes runs any more : it goes once its runs are over");
            self.retire_when_idle(&account.pool_key(), &entry).await;
        }
        Err(Error::Gone)
    }

    /// The pipe to the runner of the environment in a sandbox, which is in use from now on. A sandbox whose runner
    /// can not be reached goes. `None` when every runner of the sandbox ended, in sandboxes whose runners run what
    /// runs in a runner when it started ([`Starting`]) : one opened here would take runs without it, so the sandbox is
    /// not used any more.
    async fn link_of(&self, account: &Account, entry: &Arc<Entry>) -> Result<Option<Arc<crate::Link>>, Error> {
        let runtime = &account.environment.runtime;
        *entry.used.lock() = Instant::now();
        // A runner which is free takes the run. While none is, one more starts in the background, up to the most
        // a sandbox has : the run goes to the runner with the fewest runs meanwhile. A run which asked for one of
        // the oldest sandboxes meets the oldest runner, as every run of its request does.
        let most = if account.among_oldest.is_some() { 1 } else { self.most_runners_of(&account.environment) };
        let (picked, grow) = entry.sandbox.pick(runtime.name(), most).await;
        if let Some(link) = picked {
            if grow {
                match self.me.upgrade() {
                    Some(me) => {
                        let (entry, account) = (Arc::clone(entry), account.clone());
                        tokio::spawn(async move { me.one_more_runner(&entry, &account).await });
                    }
                    None => entry.sandbox.not_opening(),
                }
            }
            return Ok(Some(link));
        }
        // The first runner of a sandbox ran what runs in a runner when it started, when the sandbox started.
        if self.starting.get().is_some() {
            return Ok(None);
        }
        match entry.sandbox.link(runtime.as_ref(), self.config.start_patience, self.printed_of(account)).await {
            Ok(link) => {
                self.note_runtime(runtime.name(), &link.hello().runtime);
                Ok(Some(link))
            }
            Err(error) => {
                self.retire(&account.pool_key(), entry).await;
                Err(error)
            }
        }
    }

    /// Opens one more runner in a sandbox, which was counted as opening : what runs in a runner when it started
    /// ([`Starting`]) runs in it before it takes runs, as it ran in the first runner of the sandbox.
    async fn one_more_runner(&self, entry: &Arc<Entry>, account: &Account) {
        // Counted as opening until it is there or is not, however that ends.
        let _opening = crate::sandbox::Opening::of(&entry.sandbox);
        let runtime = account.environment.runtime.name();
        match entry.sandbox.connect(runtime, self.config.start_patience, self.printed_of(account)).await {
            Ok(link) => {
                let link = Arc::new(link);
                if let Some(starting) = self.starting.get() {
                    let fresh = Fresh {
                        link: Arc::clone(&link),
                        port: entry.sandbox.port,
                        runner: entry.sandbox.number_runner(),
                        environment: account.environment.key.clone(),
                        resources: entry.resources,
                        launcher: entry.sandbox.through_agent(),
                        pool: None,
                    };
                    starting.started(account, &fresh).await;
                }
                entry.sandbox.add(runtime, link).await;
                tracing::debug!(admin = %account.id, port = entry.sandbox.port, runtime, "one more runner in a sandbox");
            }
            Err(error) => {
                tracing::warn!(admin = %account.id, port = entry.sandbox.port, %error, "one more runner could not be opened");
            }
        }
    }

    /// The runners of a sandbox of an account on this machine, each to be given one run : what runs in every runner (a
    /// scheduler which runs in each runner of every server). The oldest sandbox of the environment of the account, started
    /// when there is none, with its runners opened up to the most it has ([`Sandboxes::most_runners_of`]) : what runs in a
    /// runner when it started runs in each new one first ([`Starting`]). A runner which could not be opened is left out.
    /// The runners are numbered from 1, the oldest first. Runs go to them with [`Sandboxes::run_in`].
    ///
    /// # Errors
    ///
    /// [`Error::Sandbox`] when the sandbox of the account can not be made ready, and inside an agent : an agent runs
    /// nothing in every runner.
    pub async fn every_runner(&self, account: &Account) -> Result<Vec<Fresh>, Error> {
        if self.inside.is_some() {
            return Err(Error::Sandbox("an agent of a sandbox runs nothing in every runner".to_owned()));
        }
        // The oldest sandbox : the runs of every moment meet the same runners, which keep what they made ready.
        let oldest = Account { among_oldest: Some(1), ..account.clone() };
        let (entry, _, _) = self.in_use(&oldest).await?;
        let runtime = account.environment.runtime.name();
        let most = self.most_runners_of(&account.environment);
        let missing = entry.sandbox.reserve_runners(runtime, most).await;
        futures_util::future::join_all((0..missing).map(|_| self.one_more_runner(&entry, &oldest))).await;
        let pool = oldest.pool_key();
        let runners = entry.sandbox.runners_of(runtime).await;
        Ok(runners
            .into_iter()
            .take(most)
            .enumerate()
            .map(|(at, link)| Fresh {
                link,
                port: entry.sandbox.port,
                runner: at + 1,
                environment: account.environment.key.clone(),
                resources: entry.resources,
                launcher: entry.sandbox.through_agent(),
                pool: Some((pool.clone(), Arc::clone(&entry))),
            })
            .collect())
    }

    /// Runs a job in one runner : one [`Sandboxes::every_runner`] gave, or one which just started ([`Starting`]). A
    /// runner which takes runs already and whose code did not end in time is set aside, as for every run
    /// ([`Sandboxes::run`]) : it takes no more runs, and is ended once the other runs on it are over.
    ///
    /// # Errors
    ///
    /// What [`crate::Link::run`] gives.
    pub async fn run_in(
        &self,
        runner: &Fresh,
        job: &Job,
        calls: Arc<dyn Calls>,
        patience: Duration,
    ) -> Result<(Ran, RanBy), Error> {
        let ran = runner.run(job, calls, patience).await;
        if let Some((pool, entry)) = &runner.pool {
            *entry.used.lock() = Instant::now();
            let held = match &ran {
                Ok(_) => runner.link.is_held(),
                Err(error) => matches!(error, Error::TimedOut(_)),
            };
            if held {
                self.held(pool, entry, &runner.link).await;
            }
        }
        ran.map(|ran| (ran, RanBy { port: Some(runner.port), handed: false, waited: Duration::ZERO }))
    }

    /// The runner of the environment in a sandbox of the account, for what the backend asks of it itself ([`There`]) :
    /// a function a schema has for a column is code of the account, and runs where its code runs.
    ///
    /// # Errors
    ///
    /// [`Error::Sandbox`] when the sandbox of the account can not be made ready.
    pub async fn reach(&self, account: &Account) -> Result<Reached, Error> {
        let asked = Instant::now();
        if let Some(inside) = &self.inside {
            let there = inside.reach(account).await?;
            return Ok(Reached { there, entry: None, pool: account.pool_key(), waited: asked.elapsed() });
        }
        let (entry, _, link) = self.in_use(account).await?;
        let there = link.there();
        Ok(Reached { there, entry: Some((entry, link)), pool: account.pool_key(), waited: asked.elapsed() })
    }

    /// A runner did not do in time what it was asked : what it runs may hold it, and every run on it. The runner takes
    /// no more runs, and is ended once the runs on it are over, each in its own time ; the other runners of its sandbox
    /// go on. When it was the last runner of its sandbox, the sandbox takes no more runs and goes once its runs are
    /// over : the next run gets a new one.
    pub async fn give_up(&self, reached: &Reached) {
        match (&reached.entry, &self.inside) {
            (Some((entry, link)), _) => self.held(&reached.pool, entry, link).await,
            (None, Some(inside)) => inside.give_up(),
            (None, None) => {}
        }
    }

    /// A runner of a sandbox of a pool holds code which did not end in time (what it was asked did not come back, or
    /// its agent said so) : every run on it may wait behind that code. The runner takes no more runs, and is ended once
    /// the runs on it are over, each in its own time ; the other runners of the sandbox go on. When it was the last
    /// runner of the sandbox, the sandbox takes no more runs and goes once its runs are over : the next run gets a new
    /// one.
    async fn held(&self, pool: &str, entry: &Arc<Entry>, link: &Arc<crate::Link>) {
        if entry.sandbox.set_aside(link).await {
            tracing::warn!(
                pool,
                port = entry.sandbox.port,
                "a runner holds code which did not end in time : it takes no more runs, and ends once the runs on it are over"
            );
            return;
        }
        tracing::warn!(
            pool,
            port = entry.sandbox.port,
            "the last runner of a sandbox holds code which did not end in time : the sandbox takes no more runs, and goes once its runs are over"
        );
        link.hold();
        // The runner is let go once its runs are over, as a runner which is set aside is : what the calls of those runs
        // still ask of it does not hold it, and its sandbox, for ever ([`crate::Link::hang_up_when_idle`]).
        let draining = Arc::clone(link);
        tokio::spawn(async move { draining.hang_up_when_idle().await });
        self.retire_when_idle(pool, entry).await;
    }

    /// This machine as a place things are done in ([`There`]) : the runner of a runtime which runs here does what is
    /// asked. A request of HTTP the backend makes for a caller leaves from here that way, through the same client the
    /// code of the accounts sends its requests with.
    ///
    /// # Errors
    ///
    /// When the runner can not be started.
    pub async fn here(&self, runtime: &str) -> Result<Arc<dyn crate::There>, Error> {
        if let Some(inside) = &self.inside {
            return inside.here(runtime).await;
        }
        Ok(self.native.runner(runtime, &[]).await?.link().there())
    }

    /// The sandbox of an environment which houses programs of the backend ([`crate::Environment::house`]), started when
    /// there is none, and anew when its image or its limits changed : programs which run in the one before stay there until
    /// they end.
    ///
    /// # Errors
    ///
    /// [`Error::Sandbox`] when it can not be made ready.
    pub async fn house(&self, account: &Account) -> Result<crate::house::House, Error> {
        if self.inside.is_some() {
            return Err(Error::Sandbox("an agent of a sandbox houses no programs".to_owned()));
        }
        let (entry, _) = self.sandbox_of(account).await?;
        let Some(guests) = &entry.guests else {
            return Err(Error::Sandbox("this sandbox houses no programs".to_owned()));
        };
        *entry.used.lock() = Instant::now();
        Ok(crate::house::House {
            name: entry.sandbox.name.clone(),
            image: entry.image.clone(),
            limits: entry.limits,
            through: entry.sandbox.through_agent(),
            guests: Arc::clone(guests),
            used: Arc::clone(&entry.used),
            is_here: self.config.host.sees_this_machine(),
        })
    }

    /// The sandbox of a house, when it is still one of its account.
    fn entry_of(&self, key: &str, house: &crate::house::House) -> Option<Arc<Entry>> {
        self.pool_of(key).entries.lock().iter().find(|entry| entry.sandbox.name == house.name).cloned()
    }

    /// Nobody asks for a house any more : it takes no more programs, and goes with its last guest.
    pub async fn close(&self, account: &Account, house: &crate::house::House) {
        let key = account.pool_key();
        if let Some(entry) = self.entry_of(&key, house) {
            self.retire(&key, &entry).await;
        }
    }

    /// The sandbox of a house does not answer any more : it is removed, and the next one who asks for a house of the
    /// account gets a new one.
    pub async fn leave(&self, account: &Account, house: &crate::house::House) {
        let key = account.pool_key();
        if let Some(entry) = self.entry_of(&key, house) {
            tracing::warn!(admin = %account.id, container = %house.name, "a sandbox does not answer any more : it is removed");
            if self.take_out(&key, &entry) {
                entry.sandbox.remove().await;
            }
        }
    }

    fn pool_of(&self, key: &str) -> Arc<Pool> {
        Arc::clone(self.pools.lock().entry(key.to_owned()).or_default())
    }

    /// Makes the image of the environment of an account ready, without starting a sandbox : the backend asks for it
    /// when the settings of an account changed, so that its next run does not wait for a build. Gives the name of
    /// the image.
    ///
    /// # Errors
    ///
    /// When the image can not be built : with what the build said.
    pub async fn prepare(&self, account: &Account) -> Result<String, Error> {
        if self.inside.is_some() {
            return Err(Error::Sandbox("an agent of a sandbox makes no images".to_owned()));
        }
        // Looked for on the machine again : it may have gone since this process made it ready (removed by hand, a
        // prune of the engine), and the next runs would start sandboxes of an image which is no more.
        forget_ready(&mut self.images.lock(), &image_key(&account.environment));
        self.image_of(account).await
    }

    /// A sandbox of the account : one which is there, or a new one while the account may have more. With it,
    /// whether the run asked for one of the oldest sandboxes and found one at once.
    async fn sandbox_of(&self, account: &Account) -> Result<(Arc<Entry>, bool), Error> {
        let key = account.pool_key();
        let pool = self.pool_of(&key);
        // The image the account asks for now : its environment may have changed since its sandboxes started.
        let image = self.image_of(account).await?;
        let mut waited = false;
        loop {
            // Asked for before the sandboxes are looked at : what changes meanwhile is not missed.
            let waiting = pool.changed.notified();
            tokio::pin!(waiting);
            waiting.as_mut().enable();
            // A sandbox of another image is not used any more : it goes once its runs are over. Nor is a house which may take
            // more, or less, of the machine than the account says now : it goes with its last guest.
            let outdated: Vec<Arc<Entry>> = {
                let entries = pool.entries.lock();
                let is_house = account.environment.house.is_some();
                let is_other = |entry: &Entry| entry.image != image || (is_house && entry.limits != limits_of(account));
                let old = |entry: &&Arc<Entry>| is_other(entry) && !entry.retired.load(Ordering::Acquire);
                entries.iter().filter(old).cloned().collect()
            };
            for entry in outdated {
                let why = if entry.image == image { "with other limits" } else { "of an older image" };
                tracing::info!(admin = %account.id, port = entry.sandbox.port, "a sandbox {why} is removed");
                self.retire(&key, &entry).await;
            }
            // A sandbox which took runs for as long as the account says, or which may take more or less of its machine
            // than the account says now, gives its place to a new one, without a run
            // failing for it : while every sandbox there is that old, one new one starts in the background and the old
            // ones still take the runs ; once a new one is there, the old ones take no more and go when their runs are
            // over.
            let (expired, fresh) = {
                let entries = pool.entries.lock();
                let live: Vec<&Arc<Entry>> =
                    entries.iter().filter(|entry| !entry.retired.load(Ordering::Acquire)).collect();
                let expired: Vec<Arc<Entry>> =
                    live.iter().filter(|entry| is_expired(entry, account)).map(|entry| Arc::clone(entry)).collect();
                let fresh = live.len() - expired.len();
                (expired, fresh)
            };
            if !expired.is_empty() {
                let me = self.me.upgrade();
                if fresh > 0 || me.is_none() {
                    for entry in expired {
                        tracing::info!(admin = %account.id, port = entry.sandbox.port, "a sandbox gives its place to a new one : it goes once its runs are over");
                        self.retire_when_idle(&key, &entry).await;
                    }
                    continue;
                }
                if pool.starting.load(Ordering::Acquire) == 0
                    && let Some(me) = me
                {
                    let counted = Starts::count(&pool);
                    let (account, image) = (account.clone(), image.clone());
                    tokio::spawn(async move {
                        if let Err(error) = me.started_into(counted, &account, &image).await {
                            tracing::warn!(admin = %account.id, %error, "the sandbox which takes the place of an old one could not be started : the old one takes the runs");
                        }
                    });
                }
            }
            // The account may have fewer sandboxes than are there (its sandbox count went down : its settings are
            // read at every run, the sandboxes stay when only that changed) : the newest ones beyond the count take no
            // more runs, and go once their runs are over. The oldest stay, which the runs of `x-am-run-in-sandbox` meet.
            let beyond: Vec<Arc<Entry>> = {
                let entries = pool.entries.lock();
                let live = entries.iter().filter(|entry| !entry.retired.load(Ordering::Acquire));
                live.skip(account.most_sandboxes().max(1)).cloned().collect()
            };
            for entry in beyond {
                tracing::info!(admin = %account.id, port = entry.sandbox.port, most = account.most_sandboxes(), "a sandbox beyond the sandbox count of its account goes once its runs are over");
                self.retire_when_idle(&key, &entry).await;
            }
            let counted = {
                let entries = pool.entries.lock();
                // The oldest ones first : a run which asks for one of them finds the same ones every time.
                let ready: Vec<&Arc<Entry>> =
                    entries.iter().filter(|entry| !entry.retired.load(Ordering::Acquire)).collect();
                let starting = pool.starting.load(Ordering::Acquire);
                let turn = pool.turn.fetch_add(1, Ordering::Relaxed);
                match decide(ready.len(), starting, account.most_sandboxes(), account.among_oldest, turn) {
                    Decision::Start => Some(Starts::count(&pool)),
                    Decision::Use(at, more) => {
                        // One more sandbox in the background : the next runs share the work with it once it is there.
                        if more && let Some(me) = self.me.upgrade() {
                            let counted = Starts::count(&pool);
                            let (account, image) = (account.clone(), image.clone());
                            tokio::spawn(async move {
                                if let Err(error) = me.started_into(counted, &account, &image).await {
                                    tracing::warn!(admin = %account.id, %error, "one more sandbox could not be started");
                                }
                            });
                        }
                        let Some(entry) = ready.get(at) else { continue };
                        return Ok((Arc::clone(entry), account.among_oldest.is_some() && !waited));
                    }
                    Decision::Wait => None,
                }
            };
            let Some(counted) = counted else {
                // Another run is starting one : it is shared once it is there.
                waited = true;
                waiting.await;
                continue;
            };
            return self.started_into(counted, account, &image).await.map(|entry| (entry, false));
        }
    }

    /// Starts a sandbox of the account, which was counted as starting in its pool ([`Starts`]), and adds it to the
    /// pool once what runs in a sandbox when it started ran.
    async fn started_into(&self, counted: Starts, account: &Account, image: &str) -> Result<Arc<Entry>, Error> {
        let pool = Arc::clone(&counted.0);
        let mut started = self.start(account, image).await;
        // This process made the image ready once and does not look at the machine again : when a sandbox does not
        // start, the image is looked for (built again when it is gone), and the start tried once more.
        if let Err(error) = &started {
            tracing::warn!(admin = %account.id, %image, %error, "a sandbox did not start : its image is looked for again");
            forget_ready(&mut self.images.lock(), &image_key(&account.environment));
            if let Ok(again) = self.image_of(account).await {
                started = self.start(account, &again).await;
            }
        }
        // What runs in a sandbox when it started runs before the sandbox takes runs. (No runner starts in a house.)
        let is_house = account.environment.house.is_some();
        if let (Ok((sandbox, _)), Some(starting)) = (&started, self.starting.get().filter(|_| !is_house)) {
            let runtime = &account.environment.runtime;
            match sandbox.link(runtime.as_ref(), self.config.start_patience, self.printed_of(account)).await {
                Ok(link) => {
                    self.note_runtime(runtime.name(), &link.hello().runtime);
                    let fresh = Fresh {
                        link,
                        port: sandbox.port,
                        runner: sandbox.number_runner(),
                        environment: account.environment.key.clone(),
                        resources: account.environment.resources,
                        launcher: sandbox.through_agent(),
                        pool: None,
                    };
                    starting.started(account, &fresh).await;
                }
                Err(error) => {
                    tracing::warn!(admin = %account.id, %error, "a new sandbox can not be reached : it is removed");
                    if let Ok((sandbox, _)) = &started {
                        sandbox.remove().await;
                    }
                    started = Err(error);
                }
            }
        }
        let entry = started.map(|(sandbox, image)| {
            let now = Instant::now();
            Arc::new(Entry {
                sandbox,
                image,
                guests: is_house.then(Arc::default),
                limits: limits_of(account),
                resources: account.environment.resources,
                looked_at: parking_lot::Mutex::default(),
                created: now,
                born: std::time::SystemTime::now(),
                used: Arc::new(parking_lot::Mutex::new(now)),
                retired: std::sync::atomic::AtomicBool::new(false),
            })
        });
        if let Ok(entry) = &entry {
            let mut entries = pool.entries.lock();
            entries.push(Arc::clone(entry));
            entries.sort_by_key(|entry| entry.created);
        }
        // The sandbox is in its pool, or there is none : it starts no more, and who waited looks again.
        drop(counted);
        entry
    }

    /// Starts a sandbox for the account from its image. Gives the sandbox and the image it was started from.
    async fn start(&self, account: &Account, image: &str) -> Result<(Sandbox, String), Error> {
        self.pools_started.store(true, Ordering::Release);
        let mut image = image.to_owned();
        let mut built_again = false;
        let mut attempts = 0;
        let (sandbox, start) = loop {
            // The name says which port the sandbox answers on (`AM____<server>____user____<port>____<account>`).
            let port = crate::docker::free_port().map_err(|error| Error::Sandbox(format!("no free port : {error}")))?;
            // The runners are told what they may take. (The programs of a house are told by who starts them.)
            let env = match &account.environment.house {
                Some(_) => self.config.env.clone(),
                None => account.environment.resources.told(account.environment.runtime.as_ref(), &self.config.env),
            };
            // A house has what its programs keep, and nothing of this machine.
            let binds = match &account.environment.house {
                Some(plan) => {
                    let volume = plan.volume.iter().filter(|_| !self.config.host.sees_this_machine());
                    volume.map(|(volume, inside)| format!("{volume}:{inside}")).collect()
                }
                None => self.made_binds_of(&account.id).await,
            };
            let start = Start {
                name: format!("{}{port}____{}", self.config.container_prefix, account.id),
                image: image.clone(),
                binds,
                env,
                port: Some(port),
                patience: self.config.start_patience,
                token: uuid::Uuid::new_v4().simple().to_string(),
                limits: limits_of(account),
            };
            attempts += 1;
            match Sandbox::start(&self.config.host, &start).await {
                Ok(sandbox) => match self.agents.get() {
                    Some(agents) => {
                        break (sandbox.with_agents(Arc::clone(agents), &account.id, &account.environment.key), start);
                    }
                    None => break (sandbox, start),
                },
                // Something took the port since it was found free : another one.
                Err(Error::PortTaken(port)) if attempts < START_ATTEMPTS => {
                    tracing::debug!(port, "the port of a new sandbox was taken meanwhile : another one is tried");
                }
                // The image was removed since it was built (a cleanup of the machine) : it is built again, once.
                Err(Error::NoImage(gone)) if !built_again => {
                    tracing::warn!(image = %gone, "the image of the sandboxes is gone : it is built again");
                    self.images.lock().remove(&image_key(&account.environment));
                    image = self.image_of(account).await?;
                    built_again = true;
                }
                Err(error) => return Err(error),
            }
        };
        tracing::info!(admin = %account.id, environment = %account.environment.key, port = sandbox.port, container = %sandbox.name, "a sandbox started");
        Ok((sandbox, start.image))
    }

    /// The image of the environment of an account, built when it is not on the machine. An image is made ready
    /// once, by the first run which needs it : the others wait for it, and the runs of other images are not held up.
    async fn image_of(&self, account: &Account) -> Result<String, Error> {
        let environment = &account.environment;
        let key = image_key(environment);
        let cell = Arc::clone(self.images.lock().entry(key).or_default());
        let image = cell.get_or_try_init(|| self.config.host.image(environment, &account.id)).await?;
        Ok(image.clone())
    }

    /// Removes the images of the sandboxes which are not in `kept` (the images of the environments of every
    /// account, worked out by the backend), as far as no sandbox uses them. Gives the ones removed.
    pub async fn keep_images(&self, kept: &[String]) -> Vec<String> {
        let mut kept: std::collections::HashSet<String> = kept.iter().cloned().collect();
        // What sandboxes of this process run from stays.
        let pools: Vec<Arc<Pool>> = self.pools.lock().values().cloned().collect();
        for pool in pools {
            kept.extend(pool.entries.lock().iter().map(|entry| entry.image.clone()));
        }
        // The images this process made ready which go are forgotten : the next run which needs one builds it again.
        // One which is being made ready stays.
        self.images.lock().retain(|_, image| image.get().is_none_or(|image| kept.contains(image)));
        let mut kept: Vec<String> = kept.into_iter().collect();
        kept.sort_unstable();
        self.config.host.keep_images(&kept).await
    }

    /// Takes a sandbox out of use, and removes it at once : what still runs in it ends ([`Error::Gone`]). A house is
    /// removed once its last guest ended.
    async fn retire(&self, key: &str, entry: &Arc<Entry>) {
        if self.take_out(key, entry) {
            Self::removed_after_its_guests(entry).await;
        }
    }

    /// Removes a sandbox : at once, or in the background once the programs of the backend which run in it ended.
    async fn removed_after_its_guests(entry: &Arc<Entry>) {
        if entry.guests() == 0 {
            entry.sandbox.remove().await;
            return;
        }
        let entry = Arc::clone(entry);
        tokio::spawn(async move {
            let until = Instant::now() + LAST_GUEST;
            while entry.guests() > 0 && Instant::now() < until {
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            entry.sandbox.remove().await;
        });
    }

    /// Retires a sandbox whose runs may go on : it takes no more runs from now on, and is removed once the runs in it
    /// are over, each in its own time. At once when none is.
    async fn retire_when_idle(&self, key: &str, entry: &Arc<Entry>) {
        if !self.take_out(key, entry) {
            return;
        }
        if entry.guests.is_some() {
            Self::removed_after_its_guests(entry).await;
            return;
        }
        if entry.sandbox.is_idle().await {
            entry.sandbox.remove().await;
            return;
        }
        let entry = Arc::clone(entry);
        tokio::spawn(async move {
            entry.sandbox.until_idle().await;
            entry.sandbox.remove().await;
        });
    }

    /// Takes a sandbox out of its pool : it is not given to runs any more, and who waited for a sandbox looks again.
    /// `false` when it was taken out already.
    fn take_out(&self, key: &str, entry: &Arc<Entry>) -> bool {
        if entry.retired.swap(true, Ordering::AcqRel) {
            return false;
        }
        entry.is_over();
        let pool = self.pool_of(key);
        pool.entries.lock().retain(|kept| !Arc::ptr_eq(kept, entry));
        pool.changed.notify_waiters();
        true
    }

    /// The utility classes of an account changed : every runner which may have them forgets them. A runner which is
    /// not there has nothing to forget : none is started for this.
    pub async fn evict(&self, admin: &str) {
        if self.inside.is_some() {
            return;
        }
        self.native.evict(admin).await;
        for pool in self.pools_of(admin) {
            let entries: Vec<Arc<Entry>> = pool.entries.lock().clone();
            for entry in entries {
                entry.sandbox.evict(admin).await;
            }
        }
    }

    /// The pools of the environments of an account.
    fn pools_of(&self, admin: &str) -> Vec<Arc<Pool>> {
        let prefix = format!("{admin}|");
        self.pools.lock().iter().filter(|(key, _)| key.starts_with(&prefix)).map(|(_, pool)| Arc::clone(pool)).collect()
    }

    /// Removes the sandboxes of every environment of an account : what they are made of changed (its environments,
    /// its process initializers).
    pub async fn remove_account(&self, admin: &str) {
        let prefix = format!("{admin}|");
        let removed: Vec<Arc<Pool>> = {
            let mut pools = self.pools.lock();
            let keys: Vec<String> = pools.keys().filter(|key| key.starts_with(&prefix)).cloned().collect();
            keys.into_iter().filter_map(|key| pools.remove(&key)).collect()
        };
        for pool in removed {
            let entries: Vec<Arc<Entry>> = std::mem::take(&mut *pool.entries.lock());
            pool.changed.notify_waiters();
            for entry in entries {
                entry.retired.store(true, Ordering::Release);
                entry.is_over();
                Self::removed_after_its_guests(&entry).await;
            }
        }
    }

    /// The accounts which have sandboxes here, each once, sorted.
    #[must_use]
    pub fn accounts(&self) -> Vec<String> {
        let mut accounts: Vec<String> = self
            .pools
            .lock()
            .keys()
            .map(|key| key.split_once('|').map_or(key.as_str(), |(account, _)| account).to_owned())
            .collect();
        accounts.sort_unstable();
        accounts.dedup();
        accounts
    }

    /// Removes the sandboxes nothing used for a while (`removeSandboxInactiveSinceMinutes`), and the ones whose
    /// pipes are gone ; ends the runners of this machine nothing ran on for as long. Called every minute.
    pub async fn sweep(&self) {
        self.sweep_with(&HashMap::new()).await;
    }

    /// [`Sandboxes::sweep`], with how long the sandboxes of some accounts may stay unused (`idle`, by account : the
    /// Sandbox settings of each) : the sandboxes of the other accounts after [`Config::idle`]. [`Duration::MAX`] :
    /// never, only a sandbox whose pipes are gone goes.
    pub async fn sweep_with(&self, idle: &HashMap<String, Duration>) {
        self.native.sweep(self.config.idle);
        let pools: Vec<(String, Arc<Pool>)> =
            self.pools.lock().iter().map(|(key, pool)| (key.clone(), Arc::clone(pool))).collect();
        for (key, pool) in pools {
            let account = key.split_once('|').map_or(key.as_str(), |(account, _)| account);
            let kept_for = idle.get(account).copied().unwrap_or(self.config.idle);
            let entries: Vec<Arc<Entry>> = pool.entries.lock().clone();
            for entry in entries {
                let unused = entry.used.lock().elapsed() >= kept_for
                    && entry.guests() == 0
                    && entry.sandbox.running().await == 0;
                if !unused && !entry.sandbox.is_broken().await {
                    continue;
                }
                tracing::info!(pool = %key, port = entry.sandbox.port, "a sandbox nothing used was removed");
                self.retire(&key, &entry).await;
            }
        }
    }

    /// Removes every sandbox : the backend stops.
    pub async fn shutdown(&self) {
        let pools: Vec<Arc<Pool>> = self.pools.lock().drain().map(|(_, pool)| pool).collect();
        let mut removed = false;
        for pool in pools {
            let entries: Vec<Arc<Entry>> = std::mem::take(&mut *pool.entries.lock());
            for entry in entries {
                entry.sandbox.remove().await;
                removed = true;
            }
        }
        // A sandbox which was still starting is in no pool yet : it goes by the name of the sandboxes of this
        // process. Only when this process started sandboxes : the host is not asked otherwise.
        if removed || self.pools_started.load(Ordering::Acquire) {
            self.remove_leftovers().await;
        }
    }

    /// The ports of the sandboxes of an environment of an account, the oldest first.
    #[must_use]
    pub fn ports_of(&self, admin: &str, environment: &str) -> Vec<u16> {
        self.pool_of(&pool_key(admin, environment)).entries.lock().iter().map(|entry| entry.sandbox.port).collect()
    }

    /// The sandboxes which take runs, by the key of their pool ([`Account::pool_key`]), the oldest first in each : what
    /// this server tells the others of an installation. A pool without one is left out.
    #[must_use]
    pub fn taking_runs(&self) -> Vec<(String, Vec<Taking>)> {
        let pools: Vec<(String, Arc<Pool>)> =
            self.pools.lock().iter().map(|(key, pool)| (key.clone(), Arc::clone(pool))).collect();
        pools.into_iter().map(|(key, pool)| (key, taking(&pool))).filter(|(_, taking)| !taking.is_empty()).collect()
    }

    /// The sandboxes of the pool of an account which take runs, the oldest first ([`Sandboxes::taking_runs`]).
    #[must_use]
    pub fn taking_runs_of(&self, account: &Account) -> Vec<Taking> {
        let pool = self.pools.lock().get(&account.pool_key()).cloned();
        pool.map(|pool| taking(&pool)).unwrap_or_default()
    }

    /// What each of these sandboxes takes, and the processors it takes now : what it used since it was last looked at. One
    /// nobody looked at lately is looked at twice.
    async fn taken(entries: &[Arc<Entry>]) -> Vec<(Option<Usage>, Option<f64>)> {
        let look = async || {
            futures_util::future::join_all(entries.iter().map(|entry| async move {
                let usage = entry.sandbox.usage().await;
                let used = usage.as_ref().and_then(|usage| usage.processors);
                let before = match used {
                    Some(used) => entry.looked_at.lock().replace((Instant::now(), used)),
                    None => None,
                };
                let taken = before.zip(used).and_then(|((when, before), used)| {
                    let apart = when.elapsed();
                    LOOKS.contains(&apart).then(|| used.saturating_sub(before).as_secs_f64() / apart.as_secs_f64())
                });
                (usage, taken)
            }))
            .await
        };
        let first = look().await;
        if first.iter().all(|(usage, taken)| usage.is_none() || taken.is_some()) {
            return first;
        }
        tokio::time::sleep(LOOK_AGAIN).await;
        let second = look().await;
        first.into_iter().zip(second).map(|(first, second)| if first.1.is_some() { first } else { second }).collect()
    }

    /// The sandboxes of an account (of every account without one), as the admin panel shows them.
    pub async fn snapshot(&self, admin: Option<&str>) -> Vec<SandboxInfo> {
        let pools: Vec<(String, Arc<Pool>)> =
            self.pools.lock().iter().map(|(key, pool)| (key.clone(), Arc::clone(pool))).collect();
        let (mut names, mut entries) = (Vec::new(), Vec::new());
        for (key, pool) in &pools {
            let (account, environment) = key.split_once('|').unwrap_or((key.as_str(), ""));
            if admin.is_some_and(|admin| admin != account) {
                continue;
            }
            for entry in pool.entries.lock().iter() {
                names.push((account, environment));
                entries.push(Arc::clone(entry));
            }
        }
        // (All of them at once : a sandbox which is slow to answer holds up no other one.)
        let taken = Self::taken(&entries).await;
        let mut found = Vec::with_capacity(entries.len());
        for (((account, environment), entry), (usage, processors)) in names.into_iter().zip(entries).zip(taken) {
            found.push(SandboxInfo {
                account: account.to_owned(),
                environment: environment.to_owned(),
                name: entry.sandbox.name.clone(),
                port: entry.sandbox.port,
                image: entry.image.clone(),
                // (Each program of the backend a house has is a process of its own, as a runner is.)
                runners: entry.sandbox.runners().await + entry.guests(),
                opening: entry.sandbox.opening(),
                running: entry.sandbox.running().await,
                age: entry.created.elapsed(),
                idle: entry.used.lock().elapsed(),
                resources: entry.resources,
                usage,
                processors,
            });
        }
        found.sort_by(|left, right| {
            (&left.account, &left.environment, left.port).cmp(&(&right.account, &right.environment, right.port))
        });
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pool_is_named_by_its_account_and_its_environment() {
        let runtime = crate::runtime::Runtimes::built_in().get("node").cloned().expect("node");
        let account = Account {
            id: "acc".to_owned(),
            max: 4,
            environment: Environment::plain(runtime),
            among_oldest: None,
            restart: None,
        };
        assert_eq!((account.pool_key(), account.most_sandboxes()), ("acc|node".to_owned(), 4));
    }

    #[test]
    fn an_image_made_ready_is_forgotten_but_not_one_being_made_ready() {
        let mut images: HashMap<String, Arc<tokio::sync::OnceCell<String>>> = HashMap::new();
        images
            .insert("ready".to_owned(), Arc::new(tokio::sync::OnceCell::new_with(Some("am/sandbox-rs:1".to_owned()))));
        images.insert("building".to_owned(), Arc::new(tokio::sync::OnceCell::new()));
        forget_ready(&mut images, "ready");
        forget_ready(&mut images, "building");
        forget_ready(&mut images, "none");
        // The next run looks for the image again ; the runs waiting for the one being built still share its build
        assert!(!images.contains_key("ready"));
        assert!(images.contains_key("building"));
    }

    #[tokio::test]
    async fn a_start_which_never_ends_is_counted_no_longer() {
        let pool = Arc::new(Pool::default());
        let starting = |pool: &Arc<Pool>| pool.starting.load(Ordering::Acquire);
        // A start which ends : counted while it goes on.
        let counted = Starts::count(&pool);
        assert_eq!(starting(&pool), 1);
        assert_eq!(decide(0, starting(&pool), 1, None, 0), Decision::Wait);
        drop(counted);
        assert_eq!(starting(&pool), 0);

        // A start which panics, and one whose run is given up while it waits : who waits for the sandbox is woken, and
        // finds that none is starting any more. A count which stayed up would keep it waiting for ever.
        for gives_up in [false, true] {
            let waiting = pool.changed.notified();
            tokio::pin!(waiting);
            waiting.as_mut().enable();
            let counted = Starts::count(&pool);
            let start = tokio::spawn(async move {
                let _counted = counted;
                if gives_up {
                    std::future::pending::<()>().await;
                }
                panic!("on purpose");
            });
            if gives_up {
                tokio::task::yield_now().await;
                assert_eq!(starting(&pool), 1);
                start.abort();
            }
            assert!(start.await.is_err());
            tokio::time::timeout(Duration::from_secs(5), waiting).await.expect("who waits is woken");
            assert_eq!(starting(&pool), 0, "gives up : {gives_up}");
            assert_eq!(decide(0, starting(&pool), 1, None, 0), Decision::Start);
        }
    }

    #[test]
    fn a_run_starts_a_sandbox_while_its_account_may_have_more_and_else_waits() {
        // Nothing there : start one, up to the sandbox count; then wait for the ones starting.
        assert_eq!(decide(0, 0, 2, None, 0), Decision::Start);
        assert_eq!(decide(0, 1, 2, None, 0), Decision::Start);
        assert_eq!(decide(0, 2, 2, None, 0), Decision::Wait);
        assert_eq!(decide(0, 1, 1, None, 0), Decision::Wait);
        // A count of 0 is one sandbox.
        assert_eq!(decide(0, 0, 0, None, 0), Decision::Start);
        assert_eq!(decide(0, 1, 0, None, 0), Decision::Wait);
    }

    #[test]
    fn runs_are_spread_over_the_sandboxes_and_one_more_starts_while_the_account_may_have_it() {
        // One there, two allowed : use it, and start the second one in the background.
        assert_eq!(decide(1, 0, 2, None, 0), Decision::Use(0, true));
        // The second one is starting : use the first, start nothing more.
        assert_eq!(decide(1, 1, 2, None, 7), Decision::Use(0, false));
        // Both there : round robin, nothing more.
        assert_eq!(decide(2, 0, 2, None, 0), Decision::Use(0, false));
        assert_eq!(decide(2, 0, 2, None, 1), Decision::Use(1, false));
        assert_eq!(decide(2, 0, 2, None, 2), Decision::Use(0, false));
        // The count went down : what is there is used, never more started.
        assert_eq!(decide(3, 0, 1, None, 4), Decision::Use(1, false));
        // Five allowed, three there.
        assert_eq!(decide(3, 0, 5, None, 5), Decision::Use(2, true));
    }

    #[test]
    fn a_request_which_asks_for_the_oldest_sandboxes_meets_the_same_ones_and_starts_nothing_more() {
        assert_eq!(decide(3, 0, 5, Some(1), 0), Decision::Use(0, false));
        assert_eq!(decide(3, 0, 5, Some(1), 9), Decision::Use(0, false));
        assert_eq!(decide(3, 0, 5, Some(2), 9), Decision::Use(1, false));
        // More asked for than there are : the ones there.
        assert_eq!(decide(2, 0, 5, Some(4), 5), Decision::Use(1, false));
        // None there yet : one is started, as for every run.
        assert_eq!(decide(0, 0, 5, Some(1), 0), Decision::Start);
        assert_eq!(decide(0, 1, 1, Some(1), 0), Decision::Wait);
    }

    #[test]
    fn the_agent_of_a_runner_is_told_what_it_runs_in() {
        let read = |told: Vec<u8>| -> serde_json::Value { serde_json::from_slice(&told).expect("JSON") };
        // The runner of a sandbox : its account, its environment, its port. Its agent runs the code of that account.
        assert_eq!(
            read(told("608ea15e890e0c4d20101a4d", "group:\"reports\"", "bun", 4321, false)),
            serde_json::json!({ "account": "608ea15e890e0c4d20101a4d", "environment": "group:\"reports\"", "runtime": "bun", "port": 4321 })
        );
        // A runner of this machine runs the code of every account : no account, no port, and it says so. Its
        // environment is the packages it has, none for the runner of the accounts which name none.
        assert_eq!(
            read(told("", "", "node", 0, true)),
            serde_json::json!({ "account": "", "environment": "", "runtime": "node", "port": 0, "native": true })
        );
        assert_eq!(
            read(told("", "0123456789abcdef", "bun", 0, true)),
            serde_json::json!({ "account": "", "environment": "0123456789abcdef", "runtime": "bun", "port": 0, "native": true })
        );
    }

    #[test]
    fn the_image_of_an_environment_is_known_by_what_it_is_made_of() {
        let node: Arc<dyn crate::Runtime> = Arc::new(crate::javascript::Node);
        let plain = Environment::plain(Arc::clone(&node));
        let mut other_key = plain.clone();
        other_key.key = "group:a".to_owned();
        assert_eq!(image_key(&plain), image_key(&other_key));
        let mut versioned = plain.clone();
        versioned.version = "22".to_owned();
        assert_ne!(image_key(&plain), image_key(&versioned));
        // The default version, named or not, is the same image.
        let mut named_default = plain.clone();
        named_default.version = crate::Runtime::default_version(&crate::javascript::Node).to_owned();
        assert_eq!(image_key(&plain), image_key(&named_default));
        assert_eq!(pool_key("a", "node"), "a|node");
    }

    /// The sandboxes of a host, which give every sandbox the folder of the uploads as a server gives it.
    fn given_uploads(host: Arc<dyn Host>) -> Config {
        Config {
            runtimes: Runtimes::of([]),
            home: std::env::temp_dir().join("am-sandbox-seen-at"),
            native: native::Options::default(),
            host,
            container_prefix: "AM____test____".to_owned(),
            binds: vec!["/srv/other:/opt/am/other:ro".to_owned()],
            own_binds: vec![
                "/srv/api maker/uploads:/opt/am/work/uploads".to_owned(),
                "/srv/api maker/uploads:/usr/src/app/uploads".to_owned(),
            ],
            env: Vec::new(),
            start_patience: Duration::from_secs(1),
            idle: Duration::MAX,
            runners: 1,
            output: None,
        }
    }

    /// A runner of this process which is never asked anything.
    #[derive(Debug)]
    struct NoRunner;

    impl Inside for NoRunner {
        fn run<'a>(
            &'a self,
            _place: Place,
            _account: &'a Account,
            _job: &'a Job,
            _calls: Arc<dyn Calls>,
            _patience: Duration,
        ) -> futures_util::future::BoxFuture<'a, Result<(Ran, RanBy), Error>> {
            Box::pin(async { Err(Error::Gone) })
        }

        fn reach<'a>(
            &'a self,
            _account: &'a Account,
        ) -> futures_util::future::BoxFuture<'a, Result<Arc<dyn There>, Error>> {
            Box::pin(async { Err(Error::Gone) })
        }

        fn here<'a>(&'a self, _runtime: &'a str) -> futures_util::future::BoxFuture<'a, Result<Arc<dyn There>, Error>> {
            Box::pin(async { Err(Error::Gone) })
        }

        fn give_up(&self) {}
    }

    #[test]
    fn a_container_sees_a_file_of_this_machine_where_it_is_bound() {
        let containers = Sandboxes::shared(given_uploads(Arc::new(crate::host::Nowhere)));
        let seen = |path: &str| containers.seen_at(Place::Sandbox, "a1", std::path::Path::new(path));
        // The file a form sent, its folder, and a folder below it : at the first place the folder is bound.
        let file = "/srv/api maker/uploads/a1/0123456789abcdef0123456789abcdef";
        assert_eq!(seen(file).as_deref(), Some("/opt/am/work/uploads/0123456789abcdef0123456789abcdef"));
        assert_eq!(seen("/srv/api maker/uploads/a1").as_deref(), Some("/opt/am/work/uploads"));
        assert_eq!(
            seen("/srv/api maker/uploads/a1/reports/a b.pdf").as_deref(),
            Some("/opt/am/work/uploads/reports/a b.pdf")
        );
        assert_eq!(seen("/srv/other/x").as_deref(), Some("/opt/am/other/x"));
        // What is in no folder a sandbox is given, or leads out of one, is seen nowhere : the folder of another account
        // and what is beside the folders of the accounts are such places.
        for nowhere in [
            "/srv/api maker/uploads",
            "/srv/api maker/uploads/0123456789abcdef0123456789abcdef",
            "/srv/api maker/uploads/b2/a",
            "/srv/api maker/uploads/a1/../b2/a",
            "/srv/api maker/uploads/a11/a",
            "/srv/api maker/uploadsX/a",
            "/srv/api maker",
            "/etc/passwd",
            "uploads/a1/a",
            "",
        ] {
            assert_eq!(seen(nowhere), None, "{nowhere}");
        }

        // The way back : where the code names a file of the folder, at either place the folder is bound.
        let back = |path: &str| containers.of_this_machine(Place::Sandbox, "a1", path);
        let here = |path: &str| Some(PathBuf::from(path));
        assert_eq!(back("/opt/am/work/uploads/0123456789abcdef0123456789abcdef"), here(file));
        assert_eq!(back("/opt/am/work/uploads"), here("/srv/api maker/uploads/a1"));
        assert_eq!(back("/opt/am/work/uploads/reports/./a.pdf"), here("/srv/api maker/uploads/a1/reports/a.pdf"));
        assert_eq!(back("/usr/src/app/uploads/a.txt"), here("/srv/api maker/uploads/a1/a.txt"));
        for nowhere in [
            "/opt/am/work/uploads/../b2/a",
            "/opt/am/work/uploads/../../../etc/passwd",
            "/opt/am/work/uploads/reports/../../x",
            "/opt/am/work/uploadsX/a",
            "/opt/am/work/a.txt",
            "/srv/api maker/uploads/a1/a",
            "uploads/a",
        ] {
            assert_eq!(back(nowhere), None, "{nowhere}");
        }
        // A round trip is the file it started from.
        let seen_file = seen(file).expect("seen");
        assert_eq!(back(&seen_file), here(file));

        // Code on this machine sees the files where they are : nothing moves.
        assert_eq!(containers.seen_at(Place::Native, "a1", std::path::Path::new(file)), None);
        assert_eq!(containers.of_this_machine(Place::Native, "a1", "/opt/am/work/uploads/a"), None);
    }

    #[test]
    fn an_account_has_a_part_of_its_own_and_an_id_which_names_no_folder_has_none() {
        let containers = Sandboxes::shared(given_uploads(Arc::new(crate::host::Nowhere)));
        assert_eq!(
            containers.binds_of("a1"),
            [
                "/srv/other:/opt/am/other:ro",
                "/srv/api maker/uploads/a1:/opt/am/work/uploads",
                "/srv/api maker/uploads/a1:/usr/src/app/uploads",
            ]
        );
        for nobody in ["", ".", "..", "../b2", "a1/..", "a1:/etc", "a1\\..", "a 1", "ä1"] {
            assert_eq!(containers.binds_of(nobody), ["/srv/other:/opt/am/other:ro"], "{nobody:?}");
        }
    }

    #[test]
    fn a_sandbox_which_sees_this_machine_finds_a_file_where_it_is() {
        // The sandboxes of a host of this machine : their runners are processes of it.
        let root = std::env::temp_dir().join(format!("am-sandbox-seen-local-{}", std::process::id()));
        let local = crate::host::LocalHost::new(Runtimes::of([]), root.clone()).expect("a host");
        let sandboxes = Sandboxes::shared(given_uploads(Arc::new(local)));
        let file = std::path::Path::new("/srv/api maker/uploads/a1/a");
        assert_eq!(sandboxes.seen_at(Place::Sandbox, "a1", file), None);
        assert_eq!(sandboxes.of_this_machine(Place::Sandbox, "a1", "/opt/am/work/uploads/a"), None);
        let _ = std::fs::remove_dir_all(root);
        // The agent of a sandbox runs code in its own runner : it sees what its sandbox sees, as it is.
        let inside = Sandboxes::inside(given_uploads(Arc::new(crate::host::Nowhere)), Arc::new(NoRunner));
        assert_eq!(inside.seen_at(Place::Sandbox, "a1", file), None);
        assert_eq!(inside.of_this_machine(Place::Sandbox, "a1", "/opt/am/work/uploads/a"), None);
    }
}
