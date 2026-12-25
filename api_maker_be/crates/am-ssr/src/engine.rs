//! The engine of a website on one thread : QuickJS, with the runtime (`assets/runtime.js`) and the modules of the
//! website compiled into it once.
//!
//! A render is a call of `__am.render` with the JSON of the request and a function of its own which asks the server
//! (`ctx.db.query(...)` is a call of it) : that function gives a promise, the server answers on its own runtime, and
//! the answer resolves the promise on this thread ([`Engine::render`]). Several renders take turns in one engine :
//! each runs until it waits for the server.
//!
//! What a render may take :
//! - **time** : the code of one render runs `cpu` at most, its waits for the server not counted ; the time is the
//!   clock's until the clock says it is over, then the time the thread ran (a render whose thread waited for a
//!   processor of a busy machine is not stopped for that). In all a render takes `wall` at most.
//! - **memory** : the engine of a website has `memory`. Beyond it QuickJS refuses, the render fails, and the engine
//!   is made anew for the next one.
//! - **calls** : `calls` at most.
//!
//! An engine which was stopped in the middle of its code (time, memory) is not used again : what its modules hold
//! may be half changed ([`Engine::is_broken`]).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rquickjs::context::EvalOptions;
use rquickjs::{Array, Context, Ctx, Function, Object, Persistent, Promise, Runtime, Value};
use tokio::sync::mpsc;

use crate::site::{Failure, Host, Meta, Rendered, Site, Source};

/// The JavaScript of the engine.
static RUNTIME: &str = include_str!("../assets/runtime.js");
/// How deep the code of a page may call : the stack QuickJS takes inside the stack of the thread (8 MiB).
const STACK: usize = 1 << 20;
/// How much more an engine holds before it looks for what holds itself.
const GC_EVERY: usize = 4 << 20;
/// The most random bytes one call of `crypto.getRandomValues` gets (as the web : 65,536).
const MOST_RANDOM: usize = 65_536;

/// When this process started : the deadlines of the engines are microseconds since.
static STARTED: LazyLock<Instant> = LazyLock::new(Instant::now);

fn micros_since_start(at: Instant) -> u64 {
    u64::try_from(at.saturating_duration_since(*STARTED).as_micros()).unwrap_or(u64::MAX).max(1)
}

/// How long the thread has run, in microseconds. `None` where the system does not say.
#[cfg(unix)]
fn thread_ran_micros() -> Option<u64> {
    let ran = rustix::time::clock_gettime(rustix::time::ClockId::ThreadCPUTime);
    let (seconds, nanos) = (u64::try_from(ran.tv_sec).ok()?, u64::try_from(ran.tv_nsec).ok()?);
    Some(seconds.saturating_mul(1_000_000).saturating_add(nanos / 1_000))
}

#[cfg(not(unix))]
fn thread_ran_micros() -> Option<u64> {
    None
}

/// The time of the slice of code which runs now, which the interrupt handler of the engine watches.
#[derive(Debug, Default)]
struct Watch {
    /// When the slice is over by the clock, in microseconds since the start ([`micros_since_start`]) ; 0 for no slice.
    over_at: AtomicU64,
    /// The time the slice may run, in microseconds.
    budget: AtomicU64,
    /// The time the thread had run when the clock said the slice was over (0 until then).
    ran_at_first: AtomicU64,
    /// The slice was stopped.
    stopped: AtomicBool,
}

impl Watch {
    /// Whether the slice is over : by the clock, then by the time the thread ran since the clock said so.
    fn is_over(&self) -> bool {
        let at = self.over_at.load(Ordering::Acquire);
        if at == 0 {
            return false;
        }
        let now = micros_since_start(Instant::now());
        if now <= at {
            return false;
        }
        let budget = self.budget.load(Ordering::Acquire);
        let over = match thread_ran_micros() {
            Some(ran) => {
                let first = self.ran_at_first.load(Ordering::Acquire);
                if first == 0 {
                    // The clock says the time is over : from here on the thread is held to the time it runs.
                    self.ran_at_first.store(ran.max(1), Ordering::Release);
                    self.over_at.store(now.saturating_add(budget), Ordering::Release);
                    false
                } else {
                    let ran_since = ran.saturating_sub(first);
                    if ran_since < budget {
                        self.over_at.store(now.saturating_add(budget - ran_since), Ordering::Release);
                    }
                    ran_since >= budget
                }
            }
            None => true,
        };
        if over {
            self.stopped.store(true, Ordering::Release);
        }
        over
    }

    fn start(&self, budget: Duration) {
        let budget = u64::try_from(budget.as_micros()).unwrap_or(u64::MAX).max(1);
        self.budget.store(budget, Ordering::Release);
        self.ran_at_first.store(0, Ordering::Release);
        self.over_at.store(micros_since_start(Instant::now()).saturating_add(budget), Ordering::Release);
    }

    fn end(&self) {
        self.over_at.store(0, Ordering::Release);
    }
}

/// The engine of a website on one thread.
pub(crate) struct Engine {
    site: Arc<Site>,
    /// `__am.render`.
    render: Persistent<Function<'static>>,
    context: Context,
    runtime: Runtime,
    watch: Arc<Watch>,
    /// The engine was stopped in the middle of its code : it is not used again.
    broken: Cell<bool>,
    /// When a render last used it.
    used: Cell<Instant>,
    /// The renders which run in it now.
    running: Cell<usize>,
}

impl Engine {
    /// The engine of a website : the runtime, then every module of the website, each kept as the function which
    /// makes it (none runs before something requires it).
    pub(crate) fn new(site: Arc<Site>) -> Result<Self, Failure> {
        let failed = |error: rquickjs::Error| Failure::Engine(error.to_string());
        let runtime = Runtime::new().map_err(failed)?;
        runtime.set_memory_limit(site.limits.memory);
        runtime.set_max_stack_size(STACK);
        runtime.set_gc_threshold(GC_EVERY);
        let watch: Arc<Watch> = Arc::default();
        let watched = Arc::clone(&watch);
        runtime.set_interrupt_handler(Some(Box::new(move || watched.is_over())));
        let context = Context::full(&runtime).map_err(failed)?;
        watch.start(site.limits.cpu.saturating_mul(10));
        let made = context.with(|ctx| -> Result<Persistent<Function<'static>>, Failure> {
            give(&ctx, &site).map_err(|error| Failure::Engine(thrown(&ctx, error)))?;
            evaluate(&ctx, RUNTIME, "am-ssr/runtime.js").map_err(Failure::Engine)?;
            let am: Object<'_> = ctx.globals().get("__am").map_err(failed)?;
            let define: Function<'_> = am.get("define").map_err(failed)?;
            for module in &site.modules {
                define_module(&ctx, &define, module).map_err(Failure::Engine)?;
            }
            let render: Function<'_> = am.get("render").map_err(failed)?;
            Ok(Persistent::save(&ctx, render))
        });
        watch.end();
        if watch.stopped.load(Ordering::Acquire) {
            return Err(Failure::Engine("the website takes too long to load".to_owned()));
        }
        let render = made?;
        Ok(Self {
            site,
            render,
            context,
            runtime,
            watch,
            broken: Cell::new(false),
            used: Cell::new(Instant::now()),
            running: Cell::new(0),
        })
    }

    /// The website of the engine.
    pub(crate) fn site(&self) -> &Arc<Site> {
        &self.site
    }

    /// Whether the engine was stopped in the middle of its code, and is not used again.
    pub(crate) fn is_broken(&self) -> bool {
        self.broken.get()
    }

    /// When a render last used it.
    pub(crate) fn used(&self) -> Instant {
        self.used.get()
    }

    /// How many renders run in it now.
    pub(crate) fn running(&self) -> usize {
        self.running.get()
    }

    /// The memory the engine holds.
    pub(crate) fn memory(&self) -> usize {
        usize::try_from(self.runtime.memory_usage().memory_used_size).unwrap_or(0)
    }

    /// Renders a request (the JSON `engine.rs` of the server wrote), asking `host` what the code asks.
    pub(crate) async fn render(
        self: &Rc<Self>,
        request: String,
        host: Arc<dyn Host>,
        main: &tokio::runtime::Handle,
    ) -> Result<Rendered, Failure> {
        let limits = self.site.limits;
        let started = Instant::now();
        let wall = tokio::time::Instant::from_std(started + limits.wall);
        self.used.set(started);
        self.running.set(self.running.get() + 1);
        let _running = Running(Rc::clone(self));
        let (sender, mut answers) = mpsc::unbounded_channel();
        let calls = Rc::new(Calls {
            pending: RefCell::default(),
            next: Cell::new(1),
            made: Cell::new(0),
            most: limits.calls,
            sender,
            host: RefCell::new(Some(host)),
            main: main.clone(),
        });
        let _over = Over(Rc::clone(&calls));
        let mut ran = Duration::ZERO;
        let promise = self.slice(&mut ran, |ctx| {
            let call = asker(&ctx, &calls).map_err(|error| Failure::Crashed(thrown(&ctx, error)))?;
            let render = self.render.clone().restore(&ctx).map_err(|error| Failure::Crashed(error.to_string()))?;
            let promise: Promise<'_> =
                render.call((request, call)).map_err(|error| Failure::Crashed(thrown(&ctx, error)))?;
            Ok(Persistent::save(&ctx, promise))
        })?;
        loop {
            let settled = self.slice(&mut ran, |ctx| {
                while let Err(error) = ctx.drain_jobs() {
                    // A job the engine stopped itself (its time or its memory is over : `slice` says which) leaves its
                    // promise waiting for ever. Any other error is the code's own, of a `queueMicrotask` : the other
                    // jobs run after it.
                    if let Ok(error) = error.into_value(&ctx)
                        && error.as_object().is_some_and(|error| {
                            error.get::<_, String>("name").is_ok_and(|name| name == "InternalError")
                        })
                    {
                        return Err(Failure::Crashed(said(&error)));
                    }
                }
                let promise = promise.clone().restore(&ctx).map_err(|error| Failure::Crashed(error.to_string()))?;
                match promise.state() {
                    rquickjs::promise::PromiseState::Pending => Ok(None),
                    rquickjs::promise::PromiseState::Resolved => {
                        let made: Array<'_> = match promise.result::<Array<'_>>() {
                            Some(Ok(made)) => made,
                            _ => return Err(Failure::Crashed("the runtime gave no answer".to_owned())),
                        };
                        let meta: String = made.get(0).map_err(|error| Failure::Crashed(error.to_string()))?;
                        let body: String = made.get(1).map_err(|error| Failure::Crashed(error.to_string()))?;
                        Ok(Some((meta, body)))
                    }
                    rquickjs::promise::PromiseState::Rejected => {
                        let reason = match promise.result::<Value<'_>>() {
                            Some(Err(rquickjs::Error::Exception)) => said(&ctx.catch()),
                            Some(Ok(value)) => said(&value),
                            Some(Err(error)) => error.to_string(),
                            None => String::new(),
                        };
                        Err(Failure::Crashed(reason))
                    }
                }
            })?;
            if let Some((meta, body)) = settled {
                let meta: Meta = serde_json::from_str(&meta).map_err(|error| Failure::Crashed(error.to_string()))?;
                // Calls the code started and never waited for are answered to nobody.
                self.context.with(|_| calls.pending.borrow_mut().clear());
                return Ok(Rendered { meta, body, ran });
            }
            match tokio::time::timeout_at(wall, answers.recv()).await {
                Ok(Some((id, answer))) => {
                    self.slice(&mut ran, |ctx| {
                        calls.answer(&ctx, id, answer);
                        Ok(())
                    })?;
                }
                // The render holds a sender itself : every call it made is answered.
                Ok(None) => return Err(Failure::Crashed("a call of the server was never answered".to_owned())),
                Err(_) => {
                    self.context.with(|_| calls.pending.borrow_mut().clear());
                    return Err(Failure::TimedOut(limits.wall));
                }
            }
        }
    }

    /// Runs code of a render, held to what is left of the time of its code. An engine stopped in the middle is
    /// broken ; one which ran out of memory too.
    fn slice<T>(&self, ran: &mut Duration, work: impl FnOnce(Ctx<'_>) -> Result<T, Failure>) -> Result<T, Failure> {
        let budget = self.site.limits.cpu.saturating_sub(*ran);
        if budget.is_zero() {
            self.broken.set(true);
            return Err(Failure::TooLong(self.site.limits.cpu));
        }
        self.watch.stopped.store(false, Ordering::Release);
        self.watch.start(budget);
        let started = Instant::now();
        let done = self.context.with(work);
        self.watch.end();
        *ran += started.elapsed();
        if self.watch.stopped.load(Ordering::Acquire) {
            self.broken.set(true);
            return Err(Failure::TooLong(self.site.limits.cpu));
        }
        match done {
            Err(Failure::Crashed(said)) if said.contains("out of memory") => {
                self.broken.set(true);
                Err(Failure::OutOfMemory)
            }
            other => other,
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // What is kept of the context goes before the runtime does.
        self.watch.end();
    }
}

/// Notes that a render ended, however it ended.
struct Running(Rc<Engine>);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.running.set(self.0.running.get().saturating_sub(1));
        self.0.used.set(Instant::now());
    }
}

/// A render which is over holds nothing of the server any more, however it ended. The engine keeps the function its code asked
/// with until it looks for what nothing uses, which can be long after.
struct Over(Rc<Calls>);

impl Drop for Over {
    fn drop(&mut self) {
        self.0.host.borrow_mut().take();
    }
}

/// The functions which resolve and reject the promise of a call.
type Settles = (Persistent<Function<'static>>, Persistent<Function<'static>>);

/// The calls of the server one render made, and what answers them.
struct Calls {
    /// The promises of the calls which wait for their answers.
    pending: RefCell<HashMap<u32, Settles>>,
    next: Cell<u32>,
    made: Cell<u32>,
    most: u32,
    /// Where the answers come back to the render.
    sender: mpsc::UnboundedSender<(u32, Result<String, String>)>,
    /// `None` once the render is over ([`Over`]). A call which still runs has it for itself.
    host: RefCell<Option<Arc<dyn Host>>>,
    /// The runtime the server answers on.
    main: tokio::runtime::Handle,
}

impl Calls {
    /// Hands a call to the server : the promise the code waits on.
    fn ask<'js>(&self, ctx: &Ctx<'js>, operation: String, args: String) -> rquickjs::Result<Promise<'js>> {
        let (promise, resolve, reject) = ctx.promise()?;
        let Some(host) = self.host.borrow().clone() else {
            reject.call::<_, ()>((refusal(503, "The page is made already."),))?;
            return Ok(promise);
        };
        let made = self.made.get() + 1;
        self.made.set(made);
        if made > self.most {
            let refused = refusal(429, &format!("A page makes {} calls of the server at most.", self.most));
            reject.call::<_, ()>((refused,))?;
            return Ok(promise);
        }
        let id = self.next.get();
        self.next.set(id.wrapping_add(1));
        self.pending.borrow_mut().insert(id, (Persistent::save(ctx, resolve), Persistent::save(ctx, reject)));
        let sender = self.sender.clone();
        self.main.spawn(async move {
            let answer = host.call(operation, args).await;
            // A render which is over takes nothing any more.
            let _ = sender.send((id, answer));
        });
        Ok(promise)
    }

    /// Resolves the promise of a call with its answer, or rejects it with the error of the server.
    fn answer(&self, ctx: &Ctx<'_>, id: u32, answer: Result<String, String>) {
        let Some((resolve, reject)) = self.pending.borrow_mut().remove(&id) else { return };
        let settled = match answer {
            Ok(json) => resolve.restore(ctx).and_then(|resolve| resolve.call::<_, ()>((json,))),
            Err(json) => reject.restore(ctx).and_then(|reject| reject.call::<_, ()>((json,))),
        };
        if let Err(error) = settled {
            tracing::debug!(error = %thrown(ctx, error), "the answer of a call of a page could not be handed over");
        }
    }
}

/// The function a render asks the server with.
fn asker<'js>(ctx: &Ctx<'js>, calls: &Rc<Calls>) -> rquickjs::Result<Function<'js>> {
    let calls = Rc::clone(calls);
    Function::new(ctx.clone(), move |ctx: Ctx<'js>, operation: String, args: String| calls.ask(&ctx, operation, args))
}

/// The JSON of an error of the server, as the runtime reads it.
fn refusal(status: u16, message: &str) -> String {
    serde_json::json!({ "status": status, "message": message }).to_string()
}

/// What the runtime finds when it starts : the functions of the server and what the website is.
fn give(ctx: &Ctx<'_>, site: &Arc<Site>) -> rquickjs::Result<()> {
    let host = Object::new(ctx.clone())?;
    host.set("escape", Function::new(ctx.clone(), |text: String| crate::html::escape(&text))?)?;
    let console = Arc::clone(&site.console);
    host.set("log", Function::new(ctx.clone(), move |level: String, text: String| console.log(&level, &text))?)?;
    host.set("uuid", Function::new(ctx.clone(), uuid)?)?;
    host.set("random", Function::new(ctx.clone(), random)?)?;
    let mapped = Arc::clone(site);
    host.set(
        "mapStack",
        Function::new(ctx.clone(), move |stack: String| {
            crate::sourcemap::map_stack(&stack, |path| mapped.map_of(path), WRAPPED_LINES)
        })?,
    )?;
    ctx.globals().set("__amHost", host)?;
    ctx.globals().set("__amBoot", site.boot.clone())?;
    Ok(())
}

/// The lines a module is moved down by when it is wrapped ([`define_module`]).
const WRAPPED_LINES: u32 = 1;

/// Keeps a module in the runtime : the function which makes it, under its path.
fn define_module<'js>(ctx: &Ctx<'js>, define: &Function<'js>, module: &crate::site::Module) -> Result<(), String> {
    let source = match &module.source {
        Source::Code(code) => {
            format!("(function (exports, require, module, {}) {{\n{code}\n}})", crate::RUNTIME_PARAMETER)
        }
        Source::Json(json) => {
            // A file of JSON is read by JSON : what is no JSON never runs as code.
            serde_json::from_str::<serde_json::Value>(json)
                .map_err(|error| format!("{} is no JSON : {error}", module.path))?;
            let text = serde_json::to_string(json).map_err(|error| error.to_string())?;
            // `import data from './x.json'` reads `default`, `import { plans } from './x.json'` its keys.
            format!(
                "(function (exports, require, module) {{\nconst value = JSON.parse({text});\nconst made = value !== null && typeof value === 'object' && !Array.isArray(value) ? Object.assign({{}}, value) : {{}};\nObject.defineProperty(made, 'default', {{ value }});\nObject.defineProperty(made, '__esModule', {{ value: true }});\nmodule.exports = made;\n}})"
            )
        }
    };
    let mut options = EvalOptions::default();
    options.filename = Some(module.path.clone());
    let factory: Function<'js> =
        ctx.eval_with_options(source, options).map_err(|error| format!("{} : {}", module.path, thrown(ctx, error)))?;
    define.call::<_, ()>((module.path.as_str(), factory)).map_err(|error| thrown(ctx, error))
}

/// Runs a script of the engine itself.
fn evaluate(ctx: &Ctx<'_>, source: &str, name: &str) -> Result<(), String> {
    let mut options = EvalOptions::default();
    options.filename = Some(name.to_owned());
    ctx.eval_with_options::<(), _>(source, options).map_err(|error| thrown(ctx, error))
}

/// What an error of QuickJS says : the message and the stack of what was thrown.
pub(crate) fn thrown(ctx: &Ctx<'_>, error: rquickjs::Error) -> String {
    match error {
        rquickjs::Error::Exception => said(&ctx.catch()),
        other => other.to_string(),
    }
}

/// What a thrown value says : the message and the stack of an error, else the value as a text.
fn said(value: &Value<'_>) -> String {
    if let Some(exception) = value.as_exception() {
        let message = exception.message().unwrap_or_default();
        return match exception.stack() {
            Some(stack) if !stack.is_empty() => format!("{message}\n{stack}"),
            _ => message,
        };
    }
    value.as_string().and_then(|text| text.to_string().ok()).unwrap_or_else(|| format!("{value:?}"))
}

/// A random version 4 UUID.
fn uuid() -> String {
    let mut bytes = [0_u8; 16];
    if getrandom::fill(&mut bytes).is_err() {
        return String::new();
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..])
}

/// Random bytes, as many as asked (65,536 at most).
fn random(count: f64) -> Vec<u8> {
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a count of bytes, not negative")]
    let count = if count.is_finite() && count > 0.0 { (count as usize).min(MOST_RANDOM) } else { 0 };
    let mut bytes = vec![0_u8; count];
    if getrandom::fill(&mut bytes).is_err() {
        bytes.clear();
    }
    bytes
}
