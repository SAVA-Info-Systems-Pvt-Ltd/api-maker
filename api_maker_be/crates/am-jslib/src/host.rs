//! What code of an account finds when QuickJS runs it in this process (`assets/host.js`), and what this process gives
//! it for that ([`Host`]).
//!
//! The settings of the accounts run such code, in the server ([`crate::settings`]). They find JavaScript itself,
//! `require('types')`, `console`, the timers, `Buffer`, `process.env` and `crypto` (random values, UUIDs, the usual
//! hashes). The packages of npm, the other modules of Node.js, files and the network are not here.

use std::sync::Arc;

use rquickjs::{Ctx, Function, Value};

/// What the code finds (see the file).
static HOST: &str = include_str!("../assets/host.js");
/// The most random bytes one call of the code gets.
const MOST_RANDOM: usize = 1 << 20;

/// What the code gets from the process it runs in.
pub struct Host {
    /// The module `types` (the declarations of API Maker compiled, its enums), as CommonJS.
    pub types: &'static str,
    /// `process.env`.
    pub env: Vec<(String, String)>,
    /// What the code prints.
    pub print: Arc<dyn Fn(&str) + Send + Sync>,
}

/// Runs the jobs of the promises of a context, until none waits or one failed : who runs jobs asks again while some
/// wait. What the engine stopped a job with, when it did.
///
/// A job fails when what it runs is stopped because its time is over (jobs which make jobs for ever are stopped the
/// same way : the engine asks whether the time is over inside each of them). So who runs jobs looks at that itself
/// each time this comes back. What a failed job threw is taken off the context, where the next reader would have met
/// it. `Some` : the engine stopped the job itself ([`of_the_engine`]), and what the job ran for never settles.
pub(crate) fn stopped_job<'js>(context: &Ctx<'js>) -> Option<Value<'js>> {
    context.drain_jobs().err()?.into_value(context).ok().filter(of_the_engine)
}

/// Whether an error is one of the engine itself (`InternalError` : its memory is used up, it was told to stop), which no
/// code catches since QuickJS of 2026-11 : neither a `catch`, nor the promise the code ran for. (Any other error a job
/// fails with is the code's own, of a `queueMicrotask` : nothing waits for it.)
pub(crate) fn of_the_engine(error: &Value<'_>) -> bool {
    error.as_object().is_some_and(|error| error.get::<_, String>("name").is_ok_and(|name| name == "InternalError"))
}

/// The message of what JavaScript threw.
pub(crate) fn thrown(context: &Ctx<'_>, error: rquickjs::Error) -> String {
    match error {
        rquickjs::Error::Exception => message_of(&context.catch()),
        other => other.to_string(),
    }
}

/// What an error of JavaScript says.
fn message_of(error: &Value<'_>) -> String {
    error.as_exception().and_then(rquickjs::Exception::message).unwrap_or_else(|| format!("{error:?}"))
}

/// Random bytes as hexadecimal digits. None when the system gives none.
fn random(count: f64) -> String {
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a count of bytes, not negative")]
    let count = if count.is_finite() && count > 0.0 { (count as usize).min(MOST_RANDOM) } else { 0 };
    let mut bytes = vec![0_u8; count];
    if getrandom::fill(&mut bytes).is_err() {
        return String::new();
    }
    hex::encode(bytes)
}

/// The digest of bytes (as hexadecimal digits) by a hash, keyed when `keyed`. Empty for a hash which is none here.
fn hash(algorithm: &str, data: &str, key: &str, keyed: bool) -> String {
    let (Ok(data), Ok(key)) = (hex::decode(data), hex::decode(key)) else { return String::new() };
    am_crypto::hash::digest(algorithm, keyed.then_some(key.as_slice()), &data).map(hex::encode).unwrap_or_default()
}

/// Gives a new context what the code finds : what `host` gives (how it prints, its variables, the module `types`),
/// random bytes and hashes, and `assets/host.js` over them. Who runs code there sets what it is told with before
/// (`__amDone`, and `__amModule` for who gives modules of its own), and runs its own file after.
pub(crate) fn give(context: &Ctx<'_>, host: &Host) -> Result<(), String> {
    let said = |error: rquickjs::Error| error.to_string();
    let globals = context.globals();
    let print = Arc::clone(&host.print);
    globals
        .set("__amPrint", Function::new(context.clone(), move |text: String| print(&text)).map_err(said)?)
        .map_err(said)?;
    globals.set("__amRandom", Function::new(context.clone(), random).map_err(said)?).map_err(said)?;
    let hashed = |algorithm: String, data: String, key: String, keyed: bool| hash(&algorithm, &data, &key, keyed);
    globals.set("__amHash", Function::new(context.clone(), hashed).map_err(said)?).map_err(said)?;
    globals.set("__amTypes", host.types).map_err(said)?;
    let env: serde_json::Map<String, serde_json::Value> =
        host.env.iter().map(|(name, value)| (name.clone(), serde_json::Value::String(value.clone()))).collect();
    globals.set("__amEnv", serde_json::Value::Object(env).to_string()).map_err(said)?;
    context.eval::<(), _>(HOST).map_err(|error| thrown(context, error))
}
