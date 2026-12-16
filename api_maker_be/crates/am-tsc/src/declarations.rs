//! The declarations of TypeScript (`.d.ts`) of a piece of code, as the Node.js backend makes them for the editors of
//! the admin panel (`TypescriptUtils.convertTsToTypeDefinitions`) : the in-memory project of ts-morph, which emits
//! the declarations of one file with the compiler of TypeScript it carries (5.3) and its lib files.
//!
//! Declarations need the checker of TypeScript (`add(a: number, b: number) { return a + b }` declares `: number`),
//! so the very compiler runs here, in QuickJS : `assets/typescript.js.br` and `assets/libs.json.br` are the compiler
//! and the lib files `@ts-morph/common` 0.22.0 carries, compressed with Brotli.
//!
//! QuickJS runs on a thread of its own. The compiler is loaded the first time declarations are asked for (about a
//! second), and let go when nothing asked for declarations for a while : it holds some 100 MB. The thread ends with
//! it, what the compiler held is given back to the system ([`crate::memory::give_back`] : the allocator of C keeps
//! it otherwise, for as long as the process runs), and the next declarations start another thread.

use std::io::Read as _;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SendError, Sender, channel};
use std::time::Duration;

use parking_lot::Mutex;
use rquickjs::{Context, Function, Runtime};

/// The compiler of TypeScript ts-morph carries, compressed.
static TYPESCRIPT: &[u8] = include_bytes!("../assets/typescript.js.br");
/// Its lib files (`lib.es2021.full.d.ts`…), as `{ "name": "text" }`, compressed.
static LIBS: &[u8] = include_bytes!("../assets/libs.json.br");
/// What ts-morph does with them for one file : `globalThis.__amDts(code)`.
static DECLARATIONS: &str = include_str!("../assets/declarations.js");
/// The compiler is let go, and its thread ends, when nothing asked for declarations for this long.
#[cfg(not(test))]
const IDLE: Duration = Duration::from_secs(600);
#[cfg(test)]
const IDLE: Duration = Duration::from_millis(500);

/// A piece of code, and where its declarations go.
type Job = (String, Sender<Result<String, String>>);

/// Where the thread QuickJS runs on takes its jobs, while it runs : `None` before the first job, and once the thread
/// ended. The thread ends under this lock, so a job given here is a job the thread takes.
static WORKER: Mutex<Option<Sender<Job>>> = Mutex::new(None);

/// What a caller is told when the thread can not make its declarations.
const STOPPED: &str = "the thread of the declarations of TypeScript stopped";

/// The declarations of a piece of code (`.d.ts`, with the line feed TypeScript ends it with). Blocks while they are
/// made : callers on an async runtime call it on a blocking thread.
///
/// # Errors
///
/// What the compiler threw, or that it could not be loaded.
pub fn to_declarations(code: &str) -> Result<String, String> {
    let (reply, answer) = channel();
    hand_over((code.to_owned(), reply))?;
    answer.recv().map_err(|_| STOPPED.to_owned())?
}

/// Gives a job to the thread, started for it when none runs.
fn hand_over(job: Job) -> Result<(), String> {
    let mut worker = WORKER.lock();
    let job = match worker.as_ref() {
        Some(sender) => match sender.send(job) {
            Ok(()) => return Ok(()),
            // The thread is gone without a word (a panic) : another one takes the job.
            Err(SendError(job)) => job,
        },
        None => job,
    };
    let (sender, receiver) = channel::<Job>();
    let started =
        std::thread::Builder::new().name("am-tsc-declarations".to_owned()).stack_size(64 << 20).spawn(move || {
            work(&receiver);
        });
    if let Err(error) = started {
        tracing::error!(%error, "the thread of the declarations of TypeScript could not start");
        *worker = None;
        return Err(STOPPED.to_owned());
    }
    sender.send(job).map_err(|_| STOPPED.to_owned())?;
    *worker = Some(sender);
    Ok(())
}

/// The loop of the thread : the compiler is loaded for its first job, and the thread ends after a while without one,
/// the compiler with it.
fn work(jobs: &Receiver<Job>) {
    let mut loaded: Option<(Runtime, Context)> = None;
    loop {
        let job = match jobs.recv_timeout(IDLE) {
            Ok(job) => job,
            Err(RecvTimeoutError::Timeout) => {
                // Under the lock jobs are given under : a job given before is taken, one given after starts another
                // thread.
                let mut worker = WORKER.lock();
                match jobs.try_recv() {
                    Ok(job) => job,
                    Err(_) => {
                        *worker = None;
                        break;
                    }
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        };
        let (code, reply) = job;
        if loaded.is_none() {
            match load() {
                Ok(compiler) => loaded = Some(compiler),
                Err(error) => {
                    let _ = reply.send(Err(error));
                    continue;
                }
            }
        }
        let Some((_, context)) = &loaded else { continue };
        let made = context.with(|context| {
            let emit: Function<'_> = context.globals().get("__amDts").map_err(|error| error.to_string())?;
            emit.call::<_, String>((code,)).map_err(|error| match error {
                rquickjs::Error::Exception => {
                    let thrown = context.catch();
                    thrown
                        .as_exception()
                        .and_then(rquickjs::Exception::message)
                        .unwrap_or_else(|| format!("{thrown:?}"))
                }
                other => other.to_string(),
            })
        });
        let _ = reply.send(made);
    }
    // What the compiler held is free : the allocator of C gives it back to the system, which it does not by itself.
    drop(loaded);
    crate::memory::give_back();
}

/// QuickJS with the compiler of TypeScript, its lib files, and the emitting of declarations.
fn load() -> Result<(Runtime, Context), String> {
    let runtime = Runtime::new().map_err(|error| error.to_string())?;
    runtime.set_memory_limit(1 << 30);
    runtime.set_max_stack_size(48 << 20);
    let context = Context::full(&runtime).map_err(|error| error.to_string())?;
    let typescript = unpacked(TYPESCRIPT)?;
    let libs = unpacked(LIBS)?;
    context.with(|context| {
        context
            .eval::<(), _>(typescript)
            .map_err(|error| format!("the compiler of TypeScript could not be loaded : {error}"))?;
        context.eval::<(), _>(format!("globalThis.__amLibs = {libs};")).map_err(|error| error.to_string())?;
        context.eval::<(), _>(DECLARATIONS).map_err(|error| error.to_string())
    })?;
    Ok((runtime, context))
}

fn unpacked(packed: &[u8]) -> Result<String, String> {
    let mut text = String::new();
    brotli::Decompressor::new(packed, 64 * 1024).read_to_string(&mut text).map_err(|error| error.to_string())?;
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declarations_are_the_ones_of_typescript() {
        let code = "import * as T from 'types';\nimport * as Users2 from 'cloud/db/Users2';\n\nclass Users {\n    find(g: T.IAMGlobal) {\n        return Users2.find(g);\n    }\n    add(x: number, y: number) { return x + y; }\n    async later() { return 'a'; }\n}\n\nlet temp = new Users();\nexport = temp;\n";
        let made = to_declarations(code).expect("declarations");
        assert_eq!(
            made,
            "import * as T from 'types';\ndeclare class Users {\n    find(g: T.IAMGlobal): any;\n    add(x: number, y: number): number;\n    later(): Promise<string>;\n}\ndeclare let temp: Users;\nexport = temp;\n"
        );
        // Code which is no TypeScript still declares what it can, as the compiler does.
        assert!(to_declarations("let a = ;").is_ok());
    }

    /// The thread of the compiler ends once nothing asked for declarations for a while ([`IDLE`]), the compiler with
    /// it, and the next declarations start another one : the same declarations.
    #[test]
    fn the_thread_of_the_compiler_ends_when_idle_and_starts_again_when_asked() {
        let code = "export function twice(x: number) { return x * 2; }\n";
        let first = to_declarations(code).expect("declarations");
        assert_eq!(first, "export declare function twice(x: number): number;\n");
        // No thread is left to give jobs to (the other test of this module may keep one a while longer).
        let until = std::time::Instant::now() + Duration::from_secs(120);
        while WORKER.lock().is_some() {
            assert!(std::time::Instant::now() < until, "the thread of the compiler did not end");
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(to_declarations(code).expect("declarations from another thread"), first);
    }
}
