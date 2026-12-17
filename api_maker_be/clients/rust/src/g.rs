//! `g` in the app : `g.sys` of the code of API Maker (custom APIs, hooks, schedulers), called from the app's own process.
//! The same calls and the same answers as in a custom API, what each call takes a type of Rust.
//!
//! ```ignore
//! use api_maker_client::{G, GOptions, am::GetAll};
//!
//! let g = G::new(GOptions::default());
//! let notes = g.sys.db.get_all_gen(GetAll::new("supabase", "postgres", "public.notes").limit(10))?;
//! ```
//!
//! Each call is made by the engine for the project's account, as its code makes it, so `g` belongs to code which runs on
//! a server. Nothing is reached until the first call, which finds the engine : with a local URL, or none, the engine of
//! `./api_maker` runs inside this process ([`crate::Engine`]) and each call is a call of its library, never HTTP, with no
//! key ; `url` and `key` (or `SUPABASE_URL`, and `SUPABASE_SECRET_KEY` or `SUPABASE_SERVICE_ROLE_KEY`) name an engine of
//! another machine, reached over HTTP (`POST <engine>/am/v1/sys/<call>`, the arguments as a list of JSON :
//! `clients/spec/README.md`). A call blocks its thread until it is answered (in async code : `spawn_blocking`). A call
//! which fails gives [`am::Errors`]. The module [`am`] holds the calls with their types, written from `types.ts`
//! (`clients/g_library.py` checks them).

use std::collections::HashMap;
use std::ffi::c_void;
use std::io::{BufRead, BufReader, Read};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use crate::am::{self, ffi};
use crate::{Engine, EngineOptions, Piece};

/// Where the calls are made, on the engine.
const SYS_PATH: &str = "/am/v1/sys/";
/// How long a call may take : the engine gives code ten minutes.
const PATIENCE: Duration = Duration::from_secs(600);

/// Where `g` finds its engine, when the defaults do not fit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GOptions {
    /// The engine's URL (default `SUPABASE_URL`). A URL of another machine is reached over HTTP ; a local one, or
    /// none, runs the engine of the api_maker folder inside this process (no HTTP, no key).
    pub url: Option<String>,
    /// The project's secret key for an engine reached by its URL, `sb_secret_…` or the service_role key (default
    /// `SUPABASE_SECRET_KEY`, else `SUPABASE_SERVICE_ROLE_KEY`).
    pub key: Option<String>,
    /// `auto` (the default), `local` (always the folder's), `remote` (`url` only) or `off` (no g).
    pub engine: Option<String>,
    /// The api_maker folder (default `./api_maker`, or `API_MAKER_PROJECT`).
    pub project: Option<String>,
    /// The folder `project` is read from (default the current folder).
    pub cwd: Option<PathBuf>,
    /// Headers sent with every call to an engine of another machine (a proxy's own).
    pub headers: Vec<(String, String)>,
    /// The ports of the project open too, when its engine runs in this process (its APIs for browsers, the admin
    /// panel) : one process of a machine may.
    pub listen: bool,
}

/// The engine the calls go to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineInfo {
    /// Its URL : empty for the engine of the folder in this process.
    pub api: String,
    /// It is the engine of the api_maker folder.
    pub attached: bool,
    /// It runs inside this process.
    pub in_process: bool,
}

/// `g` of the app : what the code of API Maker gets, but the request and the answer, which the app has its own of. One
/// for the app : it is `Send` and `Sync`, its calls may be made from any thread.
pub struct G {
    /// The calls of the code of API Maker : `g.sys.db` (the generated APIs too : `get_all_gen`…, and `g.sys.db.full`), `g.sys.system`, `g.sys.cache`.
    pub sys: am::Sys,
    /// Lines on the standard output, under the names of the logger of the code of API Maker.
    pub logger: Logger,
    wire: Arc<Wire>,
    /// What the calls of `sys` hand the host : a reference of `wire`, let go when `g` goes.
    context: *const Wire,
}

// SAFETY: `context` is a reference of `wire`, which is `Send` and `Sync` ; it is read by the functions of the host only.
unsafe impl Send for G {}
// SAFETY: the same.
unsafe impl Sync for G {}

impl Drop for G {
    fn drop(&mut self) {
        // SAFETY: made by `Arc::into_raw` in `G::new`, let go once. `sys` can not outlive `g` : a type which has a
        // `Drop` can not be taken apart.
        unsafe { drop(Arc::from_raw(self.context)) };
    }
}

impl G {
    /// `g` for the app : nothing is reached until the first call.
    #[must_use]
    pub fn new(options: GOptions) -> Self {
        let wire = Arc::new(Wire::new(options));
        let context = Arc::into_raw(Arc::clone(&wire));
        // SAFETY: `HOST` is static, and `context` stays valid while `g` (and so `sys`) lives.
        let sys = unsafe { am::sys_of(&raw const HOST, context.cast_mut().cast::<c_void>()) };
        Self { sys, logger: Logger, wire, context }
    }

    /// The engine the calls go to, found at the first call.
    ///
    /// # Errors
    ///
    /// Why no engine is found.
    pub fn engine(&self) -> Result<EngineInfo, am::Errors> {
        let found = self.wire.engine()?;
        Ok(EngineInfo { api: found.api.clone(), attached: found.attached, in_process: found.here.is_some() })
    }
}

/// `g.logger` of the app : a line on the standard output, what the logger of the code of API Maker takes (a text as it
/// is, a value as JSON).
#[derive(Debug, Clone, Copy, Default)]
pub struct Logger;

impl Logger {
    /// Writes a line.
    pub fn log(&self, what: impl am::Loggable) {
        println!("{}", what.line());
    }

    /// Writes a line, as [`Logger::log`].
    pub fn debug(&self, what: impl am::Loggable) {
        self.log(what);
    }

    /// Writes a line, as [`Logger::log`].
    pub fn info(&self, what: impl am::Loggable) {
        self.log(what);
    }

    /// Writes a line, as [`Logger::log`].
    pub fn warn(&self, what: impl am::Loggable) {
        self.log(what);
    }

    /// Writes a line, as [`Logger::log`].
    pub fn error(&self, what: impl am::Loggable) {
        self.log(what);
    }
}

fn errors(code: u16, message: &str) -> am::Errors {
    am::Errors { list: vec![json!({ "code": code, "message": message })] }
}

/// The answer of a call which failed, as a runner is answered.
fn failed(code: u16, message: &str) -> Vec<u8> {
    json!({ "ok": false, "errors": [{ "code": code, "message": message }] }).to_string().into_bytes()
}

/// The engine the calls go to : the one of the folder in this process, or one reached by its URL with the secret key
/// it takes.
#[derive(Debug, Clone)]
struct Found {
    api: String,
    key: String,
    attached: bool,
    here: Option<Arc<Engine>>,
}

/// A stream of the engine of this process : let go when it is dropped before its end.
struct Here {
    engine: Arc<Engine>,
    stream: u64,
}

impl Drop for Here {
    fn drop(&mut self) {
        self.engine.drop_stream(self.stream);
    }
}

/// A stream which is read : the lines of its answer, or how it ended before them.
enum Stream {
    Lines(Box<dyn BufRead + Send>),
    Here(Here),
    Ended(Vec<u8>),
}

/// The calls of one `g` : the engine found at the first call.
struct Wire {
    options: GOptions,
    agent: ureq::Agent,
    found: Mutex<Option<Found>>,
    streams: Mutex<HashMap<u64, Stream>>,
    next_stream: AtomicU64,
}

fn variable(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// Where the calls go : the decisions of [`crate::local_folder`], and `API_MAKER=off`, which has no g.
fn find(options: &GOptions) -> Result<Found, am::Errors> {
    let mode = options.engine.as_deref().unwrap_or("auto");
    if !matches!(mode, "auto" | "local" | "remote" | "off") {
        return Err(errors(500, &format!("engine is \"auto\", \"local\", \"remote\" or \"off\" : not {mode:?}")));
    }
    if variable("API_MAKER").as_deref() == Some("off") || mode == "off" {
        return Err(errors(
            503,
            "API_MAKER=off : the app runs on Supabase, which has no g. g calls the API Maker engine.",
        ));
    }
    let url = options.url.clone().or_else(|| variable("SUPABASE_URL"));
    let key = options
        .key
        .clone()
        .or_else(|| variable("SUPABASE_SECRET_KEY"))
        .or_else(|| variable("SUPABASE_SERVICE_ROLE_KEY"));
    if mode == "local" || (mode == "auto" && url.as_deref().is_none_or(crate::is_local)) {
        let cwd = match &options.cwd {
            Some(cwd) => cwd.clone(),
            None => std::env::current_dir().map_err(|error| errors(500, &error.to_string()))?,
        };
        if let Some(folder) = crate::project_folder(options.project.as_deref(), &cwd) {
            let engine = Engine::open(&folder, EngineOptions { listen: options.listen, log: None })
                .map_err(|error| errors(503, &error.to_string()))?;
            return Ok(Found { api: String::new(), key: String::new(), attached: true, here: Some(engine) });
        }
        if mode == "local" {
            return Err(errors(
                500,
                &format!(
                    "No api_maker folder with a config.toml in {} : `npx api-maker init` makes one.",
                    cwd.display()
                ),
            ));
        }
    }
    let Some(url) = url else {
        return Err(errors(
            500,
            "No engine for g : run it next to an api_maker folder, or give url and key (or SUPABASE_URL and SUPABASE_SECRET_KEY).",
        ));
    };
    let Some(key) = key else {
        return Err(errors(
            401,
            "No secret key for g : give key (or SUPABASE_SECRET_KEY, SUPABASE_SERVICE_ROLE_KEY). g makes the calls of the project's code, the secret key opens them.",
        ));
    };
    Ok(Found { api: url.trim_end_matches('/').to_owned(), key, attached: false, here: None })
}

/// Whether a call hands its rows over as they arrive.
fn streams(api: &str) -> bool {
    api.ends_with("ByStream") || api.ends_with("ByStreamGen")
}

impl Wire {
    fn new(options: GOptions) -> Self {
        let config = ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(PATIENCE)).build();
        Self {
            options,
            agent: config.into(),
            found: Mutex::new(None),
            streams: Mutex::new(HashMap::new()),
            next_stream: AtomicU64::new(1),
        }
    }

    fn engine(&self) -> Result<Found, am::Errors> {
        let mut found = self.found.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(found) = found.as_ref() {
            return Ok(found.clone());
        }
        let made = find(&self.options)?;
        *found = Some(made.clone());
        Ok(made)
    }

    /// Posts a call to an engine of another machine.
    fn send(&self, found: &Found, api: &str, body: &[u8]) -> Result<ureq::http::Response<ureq::Body>, am::Errors> {
        let mut request = self.agent.post(format!("{}{SYS_PATH}{api}", found.api));
        for (name, value) in &self.options.headers {
            request = request.header(name, value);
        }
        let request = request.header("apikey", &found.key).header("content-type", "application/json");
        request
            .send(body)
            .map_err(|error| errors(503, &format!("The engine at {} did not answer : {error}", found.api)))
    }

    /// What a whole answer says : `{"ok": …}` as the engine wrote it, or an answer which says why it is none.
    fn whole(answer: ureq::http::Response<ureq::Body>, found: &Found) -> Vec<u8> {
        let status = answer.status().as_u16();
        let mut body = answer.into_body();
        let text = match body.with_config().limit(u64::MAX).read_to_vec() {
            Ok(text) => text,
            Err(error) => return failed(503, &format!("The engine at {} broke off its answer : {error}", found.api)),
        };
        if serde_json::from_slice::<Value>(&text).is_ok_and(|said| said.get("ok").is_some_and(Value::is_boolean)) {
            return text;
        }
        if status == 404 {
            return failed(
                404,
                &format!(
                    "The engine at {} does not answer the calls of g (HTTP 404) : it needs API Maker 4.7 or newer, in project mode.",
                    found.api
                ),
            );
        }
        let shown: String = String::from_utf8_lossy(&text).chars().take(200).collect();
        failed(
            if status >= 400 { status } else { 502 },
            &format!("The engine at {} answered HTTP {status} : {shown}", found.api),
        )
    }

    /// A call of the host : the answer a runner is given.
    fn call(&self, api: &str, args: &[u8]) -> Vec<u8> {
        let refused = |refused: am::Errors| json!({ "ok": false, "errors": refused.list }).to_string().into_bytes();
        let found = match self.engine() {
            Ok(found) => found,
            Err(why) => return refused(why),
        };
        if let Some(engine) = &found.here {
            return Self::said_here(&engine.sys(api, args, false));
        }
        match self.send(&found, api, args) {
            Ok(answer) => Self::whole(answer, &found),
            Err(why) => refused(why),
        }
    }

    /// What the engine of this process answered a call : `{"ok": …}` as it wrote it, or an answer which says why it
    /// is none.
    fn said_here(answer: &crate::Answer) -> Vec<u8> {
        if serde_json::from_slice::<Value>(&answer.body).is_ok_and(|said| said.get("ok").is_some_and(Value::is_boolean))
        {
            return answer.body.clone();
        }
        let shown: String = String::from_utf8_lossy(&answer.body).chars().take(200).collect();
        failed(
            if answer.status >= 400 { answer.status } else { 502 },
            &format!("The engine answered {} : {shown}", answer.status),
        )
    }

    /// Opens a call which hands its rows over as they arrive : the stream its lines are read from.
    fn open(&self, api: &str, args: &[u8]) -> u64 {
        let id = self.next_stream.fetch_add(1, Ordering::Relaxed);
        let found = self.engine();
        let stream = match found.as_ref().map(|found| (found.here.clone(), found)) {
            Err(why) => Stream::Ended(json!({ "ok": false, "errors": why.list }).to_string().into_bytes()),
            Ok((Some(engine), _)) => {
                let answer = engine.sys(api, args, false);
                match answer.stream {
                    Some(stream) => Stream::Here(Here { engine, stream }),
                    None => Stream::Ended(Self::said_here(&answer)),
                }
            }
            Ok((None, found)) => match self.send(found, api, args) {
                Ok(answer) => {
                    let ndjson = answer
                        .headers()
                        .get("content-type")
                        .and_then(|kind| kind.to_str().ok())
                        .is_some_and(|kind| kind.contains("ndjson"));
                    if ndjson {
                        let reader: Box<dyn Read + Send> = Box::new(answer.into_body().into_reader());
                        Stream::Lines(Box::new(BufReader::new(reader)))
                    } else {
                        Stream::Ended(Self::whole(answer, found))
                    }
                }
                Err(refused) => Stream::Ended(json!({ "ok": false, "errors": refused.list }).to_string().into_bytes()),
            },
        };
        self.streams.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(id, stream);
        id
    }

    /// The next line of a stream : `{"rows":[…]}`, or `{"done":…}` with how it ended.
    fn next(&self, id: u64) -> Vec<u8> {
        let taken = self.streams.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&id);
        let done = |outcome: &[u8]| {
            let mut line = br#"{"done":"#.to_vec();
            line.extend_from_slice(outcome);
            line.push(b'}');
            line
        };
        let mut lines = match taken {
            Some(Stream::Lines(lines)) => lines,
            Some(Stream::Here(here)) => {
                return match here.engine.next(here.stream) {
                    Piece::Data(line) => {
                        let is_done =
                            serde_json::from_slice::<Value>(&line).is_ok_and(|said| said.get("done").is_some());
                        if !is_done {
                            self.streams
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner)
                                .insert(id, Stream::Here(here));
                        }
                        line
                    }
                    Piece::Failed(why) => done(&failed(502, &format!("The engine broke off the rows : {why}"))),
                    Piece::End | Piece::Binary(_) => {
                        done(&failed(502, "The engine stopped before the end of the rows."))
                    }
                };
            }
            Some(Stream::Ended(outcome)) => return done(&outcome),
            None => return done(&failed(500, "No such stream.")),
        };
        let mut line = Vec::new();
        loop {
            line.clear();
            match lines.read_until(b'\n', &mut line) {
                Ok(0) => return done(&failed(502, "The engine stopped before the end of the rows.")),
                Ok(_) if line.iter().all(u8::is_ascii_whitespace) => {}
                Ok(_) => break,
                Err(error) => return done(&failed(502, &format!("The engine broke off the rows : {error}"))),
            }
        }
        let is_done = serde_json::from_slice::<Value>(&line).is_ok_and(|said| said.get("done").is_some());
        if !is_done {
            self.streams.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(id, Stream::Lines(lines));
        }
        line
    }
}

// ───────────────────────────────────────── the host of the calls ─────────────────────────────────────────

/// The functions the calls of `g.sys` go through, as a runner gives them : to the engine of this process, or over HTTP
/// to an engine of another machine.
static HOST: ffi::Host = ffi::Host {
    call: host_call,
    stream_open: host_stream_open,
    stream_next: host_stream_next,
    shared: host_shared,
    free: host_free,
};

/// # Safety
///
/// `ctx` is a `*const Wire` of a live `G`, and both texts are valid for their lengths.
unsafe fn wire_of<'a>(ctx: *mut c_void) -> &'a Wire {
    // SAFETY: as the caller says.
    unsafe { &*ctx.cast_const().cast::<Wire>() }
}

/// # Safety
///
/// `text` holds `len` bytes.
unsafe fn bytes_of<'a>(text: *const u8, len: usize) -> &'a [u8] {
    if text.is_null() || len == 0 {
        return &[];
    }
    // SAFETY: as the caller says.
    unsafe { std::slice::from_raw_parts(text, len) }
}

unsafe extern "C" fn host_call(
    ctx: *mut c_void,
    api: *const u8,
    api_len: usize,
    args: *const u8,
    args_len: usize,
) -> ffi::Buffer {
    // SAFETY: the crate `am` calls the host with the context `G::new` gave it, and texts which live during the call.
    let (wire, api, args) = unsafe { (wire_of(ctx), bytes_of(api, api_len), bytes_of(args, args_len)) };
    let api = String::from_utf8_lossy(api);
    let answer = catch_unwind(AssertUnwindSafe(|| wire.call(&api, args)))
        .unwrap_or_else(|_| failed(500, "The call panicked in the client."));
    ffi::Buffer::from_vec(answer)
}

unsafe extern "C" fn host_stream_open(
    ctx: *mut c_void,
    api: *const u8,
    api_len: usize,
    args: *const u8,
    args_len: usize,
) -> u64 {
    // SAFETY: as for a call.
    let (wire, api, args) = unsafe { (wire_of(ctx), bytes_of(api, api_len), bytes_of(args, args_len)) };
    let api = String::from_utf8_lossy(api);
    catch_unwind(AssertUnwindSafe(|| if streams(&api) { wire.open(&api, args) } else { 0 })).unwrap_or(0)
}

unsafe extern "C" fn host_stream_next(ctx: *mut c_void, stream: u64) -> ffi::Buffer {
    // SAFETY: as for a call.
    let wire = unsafe { wire_of(ctx) };
    let line = catch_unwind(AssertUnwindSafe(|| wire.next(stream))).unwrap_or_else(|_| {
        br#"{"done":{"ok":false,"errors":[{"code":500,"message":"The stream panicked in the client."}]}}"#.to_vec()
    });
    ffi::Buffer::from_vec(line)
}

/// `g.shared` is the runner's : the app has no such thing, nothing is found there.
unsafe extern "C" fn host_shared(
    _ctx: *mut c_void,
    _op: u32,
    _key: *const u8,
    _key_len: usize,
    _value: *const u8,
    _value_len: usize,
) -> ffi::Buffer {
    ffi::Buffer::from_vec(br#"{"found":false}"#.to_vec())
}

unsafe extern "C" fn host_free(buffer: ffi::Buffer) {
    // SAFETY: every buffer the host gives is made by `Buffer::from_vec`, and comes back here once.
    drop(unsafe { buffer.into_vec() });
}
