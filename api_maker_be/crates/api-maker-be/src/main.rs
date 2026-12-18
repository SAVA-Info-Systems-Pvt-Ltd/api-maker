//! The API Maker backend : the server which answers the APIs.
//!
//! It is the server and nothing else. The containers of the accounts run the launcher `am_agent` (crate `am-agent`)
//! and the agent library of their language : this program is never one of their files, whatever `RUN_MODE` says.

// Apple's linker warned on every link of the dev build : « __eh_frame section too large (max 16MB) to encode dwarf
// unwind offsets in compact unwind table, performance of exception handling might be affected ». Cranelift (profiles
// `dev` and `fast`, Cargo.toml) writes no compact unwind entry : how to unwind each of its functions is DWARF, in
// `__eh_frame`, and an entry of the compact table can point at most 16 MB into that section. This program passed it on
// 2026-12-04 (16.9 MB, 98 % of it from crates built by cranelift). Nothing breaks : the unwinder of macOS then searches
// `__eh_frame` itself, a backtrace is only a little slower. Dependencies built by LLVM would shrink the section, at the
// cost of slower clean builds. The lint carries every warning of the linker : allowed on macOS only, and a link which
// fails still prints its error.
#![cfg_attr(target_os = "macos", allow(linker_messages))]

mod project_command;
mod sources;
mod store_command;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use am_settings::{LoadOptions, RunMode};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::time::ChronoLocal;

// The allocator of the server, unless the build asks for the one of the system (the feature `system-allocator` : a
// build to look at the memory of the process with the tools of the system, which see what malloc gives only).
#[cfg(not(feature = "system-allocator"))]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// What `--help` prints.
const HELP: &str = r"
The server of API Maker.

    api_maker_be [--appRoot=<folder>] [--envPath=<.env file>] [--settingsPath=<file>] [--am.<setting>=<value>]
    api_maker_be --version
    api_maker_be store info|check|compact [--store=<URL>] [--logs] [--json]
    api_maker_be store copy|verify --from=<URL> --to=<URL> [--logs=with|skip|only] [--replace] [--progress=json] [--json]
    api_maker_be store backup --to=<file> [--store=<URL>] [--logs]
    api_maker_be store migrate [--dry-run] [--store=<URL>] [--logs]
    api_maker_be store dump --to=<folder> | restore --from=<folder> [--replace] [--store=<URL>] [--logs]
    api_maker_be store moved --to=<URL> | --clear [--store=<URL>]

The settings are the `am` block : defaults, then a settings file, the settings the root user keeps in the main
database (Settings → Deployment Settings of the admin panel), the .env file, the environment (am__port=38246) and the
command line, each one over the one before. Required : passCommunication, passJWT, passDBEncryptDecrypt,
redisInternal. API Maker's own data is in dataStore (sqlite:data/api_maker.db or mongodb://…), else in the MongoDB of
mongo_db_connection, else in an embedded file (sqlite:data/api_maker.db). `AM_LOG` sets the log filter (info by
default).

The code of the accounts runs in sandboxes started from the launcher am_agent and the agent libraries, which are
found next to this program, or where AM_SANDBOX_AGENT and AM_SANDBOX_CORE say.

`store …` works on the store of API Maker's data (the one of the settings, or `--store`) without starting a server :
its kind and counts, a copy between two stores (MongoDB and an embedded file alike) checked by count and SHA-256,
the online backup and the check of an embedded file, the layout of mongodump. Exit code 0 when done, 1 when two stores
differ or a check finds problems, 2 when the command could not be done.
";

fn main() -> ExitCode {
    // `project …` : the commands of a project folder (`api_maker/`), the Supabase-compatible ones too. Their own help.
    if std::env::args().nth(1).as_deref() == Some("project") {
        return project_command::command(&std::env::args().skip(2).collect::<Vec<_>>());
    }
    // Before the memory of the process grows : what was touched as a huge page already stays one.
    let huge_pages = huge_pages_off();
    // `--version` : what the installer asks a release it downloaded before it runs it, so a program which can not start
    // on the machine (another architecture, an older glibc) is found before the running one is replaced.
    if let Some(asked) =
        std::env::args().skip(1).find(|argument| matches!(argument.as_str(), "--version" | "-V" | "--help" | "-h"))
    {
        let said = if asked == "--version" || asked == "-V" {
            format!("api_maker_be {}\n", env!("CARGO_PKG_VERSION"))
        } else {
            format!("{}\n", HELP.trim_start())
        };
        // What the person asked for goes to the standard output, not to the log.
        let _ = std::io::Write::write_all(&mut std::io::stdout(), said.as_bytes());
        return ExitCode::SUCCESS;
    }
    // `store …` : the store of API Maker's data, without starting a server.
    if std::env::args().nth(1).as_deref() == Some("store") {
        return store_command::command(&std::env::args().skip(2).collect::<Vec<_>>());
    }
    if let Err(error) = huge_pages {
        init_logging();
        tracing::warn!(%error, "transparent huge pages could not be turned off : the process may hold more memory");
        return serve_program(std::env::args().skip(1).collect(), Vec::new(), false);
    }
    serve_program(std::env::args().skip(1).collect(), Vec::new(), true)
}

/// Runs the server : with the arguments of the program, and settings given as defaults of its environment (what a
/// project folder says : `project dev`). `log` : the log is not set up yet.
pub(crate) fn serve_program(args: Vec<String>, defaults: Vec<(String, String)>, log: bool) -> ExitCode {
    if log {
        init_logging();
    }
    log_panics();
    // A version a deployment just put in place watches its own start (`am_core::self_update`) : when its switch did
    // not end, or it started too often without serving, the version which ran before takes the place of this process.
    if let Some(program) = am_core::self_update::at_start() {
        become_program(&program);
        return ExitCode::FAILURE;
    }
    // A panic of the start is told by the hook of `log_panics`, and is a start which failed.
    let failed = match std::panic::catch_unwind(move || start(args, defaults)) {
        Ok(Ok(())) => return ExitCode::SUCCESS,
        Ok(Err(error)) => {
            tracing::error!("{error}");
            error.to_string()
        }
        Err(panic) => format!("it panicked : {}", said_by(panic.as_ref())),
    };
    // A version a deployment just put in place which can not start gives its place back.
    if let Some(program) = am_core::self_update::start_failed(&failed) {
        become_program(&program);
    }
    ExitCode::FAILURE
}

/// This process becomes `program`, with its arguments and its environment : it returns when it could not.
fn become_program(program: &std::path::Path) {
    let error = am_core::self_update::become_program(program);
    tracing::error!(%error, program = %program.display(), "the program could not be started");
}

/// Turns transparent huge pages off for this process and every process it starts (`PR_SET_THP_DISABLE` : the flag is
/// inherited, across `exec` too) : `am_tools`, the runners of the code marked `runOnNativeProcess`. With them, each
/// piece of memory the allocator touches is held as a page of 2 MB : a fresh server held 52 to 66 MB for 14 MB of
/// heap (Ubuntu, THP `madvise`), whatever the allocator gave back. Off, a request takes some 3 % more processor time
/// (measured 2026-10-22), for a fraction of the memory. Only Linux has them.
#[cfg(target_os = "linux")]
fn huge_pages_off() -> std::io::Result<()> {
    rustix::thread::disable_transparent_huge_pages(true).map_err(std::io::Error::from)
}

#[cfg(not(target_os = "linux"))]
fn huge_pages_off() -> std::io::Result<()> {
    Ok(())
}

fn init_logging() {
    // The compiler of TypeScript (swc) tells what it does at `info` : that is no news of the server.
    let filter = EnvFilter::try_from_env("AM_LOG").unwrap_or_else(|_| EnvFilter::new("info,swc=warn"));
    // Colours only for a terminal : a service writes its log into a file (systemd `StandardOutput=append:`).
    let ansi = std::io::IsTerminal::is_terminal(&std::io::stdout());
    // A line which can not be written is lost, and the server goes on : its output is a pipe of who started it (the
    // terminal of Launchpad, a supervisor), which can go away while the server runs. Told of it, the log wrote the error
    // with `eprintln!`, which panics when the error output is gone too : any task which logged ended there, and the log
    // of a panic, which panicked again, ended the process.
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(ansi)
        .with_timer(ChronoLocal::new("%d-%m-%Y %H:%M:%S".to_owned()))
        .with_target(false)
        .log_internal_errors(false)
        .init();
}

/// Says every panic in the log, with the thread it happened on, its place in the code and its backtrace.
///
/// A panic ends neither the process nor more than it happened in : a request which panics is answered (500), work of
/// the process which panics starts again. But what a panic says goes to the standard error unless it is told, in
/// another form than the log and without its time, and is lost where a service keeps the two apart. The backtrace is
/// always taken : nothing has to be set for it (`RUST_BACKTRACE` is not read), and panics are rare enough for its cost.
fn log_panics() {
    std::panic::set_hook(Box::new(move |panic| {
        let said = said_by(panic.payload());
        let thread = std::thread::current();
        let place = panic.location().map_or_else(|| "a place nobody noted".to_owned(), ToString::to_string);
        let backtrace = std::backtrace::Backtrace::force_capture();
        tracing::error!(thread = thread.name().unwrap_or("a thread without a name"), at = %place, "panic : {said}\n{backtrace}");
    }));
}

/// What a panic said : the words it was raised with, or that it said none.
fn said_by(panic: &(dyn std::any::Any + Send)) -> &str {
    if let Some(words) = panic.downcast_ref::<&'static str>() {
        words
    } else if let Some(words) = panic.downcast_ref::<String>() {
        words
    } else {
        "nothing which can be read"
    }
}

fn start(args: Vec<String>, defaults: Vec<(String, String)>) -> Result<(), Box<dyn std::error::Error>> {
    let mut process_env = std::env::vars().collect::<am_settings::EnvMap>();
    // What the environment sets itself wins over the defaults given.
    for (name, value) in defaults {
        process_env.entry(name).or_insert(value);
    }
    let app_root = app_root(&args)?;

    // The settings of its files and its environment, with the settings the root user keeps in the main database. This
    // program is the server whatever its environment holds : `RUN_MODE=SANDBOX`, which made it the program of a
    // container once, is read by nothing any more (the containers run `am_agent`).
    let run_mode = RunMode::ApiMaker;
    let settings = Arc::new(am_server::boot::load_settings(LoadOptions { app_root, args, process_env, run_mode })?);
    match &settings.env_path {
        Some(path) => tracing::info!("🔑 ENV Path : {}", path.display()),
        None => tracing::info!("🔑 No .env file : settings come from the environment and the arguments"),
    }
    // A server run from its sources (an editor, `cargo run`) has am_tools and the core of its sandboxes built first.
    sources::build_the_tools(&settings);
    sources::build_the_sandbox_core(&settings);

    // One process serves the server on every core of the machine.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(am_settings::machine_cores())
        .thread_stack_size(am_server::WORKER_STACK)
        .thread_name("am-worker")
        // A thread with nothing to do lets go of the engines of lean code nothing used for a while.
        .on_thread_park(am_core::thread_parked)
        .enable_all()
        .build()?;
    let stopped = runtime.block_on(am_server::boot::serve(settings, shutdown_signal()))?;
    if stopped.restart {
        // Nothing of this process works any more while its files are switched and it becomes the program again.
        runtime.shutdown_timeout(std::time::Duration::from_secs(5));
        start_again(&stopped.listeners);
    }
    Ok(())
}

/// The folder the backend runs in : `--appRoot=<folder>`, else the current one.
fn app_root(args: &[String]) -> std::io::Result<PathBuf> {
    let named = am_settings::Args::parse(args).get_string("appRoot").filter(|path| !path.is_empty());
    match named {
        Some(path) => Ok(PathBuf::from(path)),
        None => std::env::current_dir(),
    }
}

/// Starts the program again in the place of this process, with its arguments : what a restart asked from the admin
/// panel does, and what puts a version a deployment staged in its place (its files switched first). Where that can
/// not be done the process ends with a failure, for its service manager to start it.
///
/// The listening sockets go to the program it becomes (`AM_LISTEN_FDS`, [`am_edge::handoff`]) : the clients which come
/// while it starts wait in the queue of the kernel, none is refused.
fn start_again(listeners: &[(u16, std::net::TcpListener)]) {
    #[cfg(unix)]
    if let Some(program) = am_core::self_update::program_to_start() {
        let kept = listeners.iter().map(|(port, listener)| (*port, listener)).collect::<Vec<_>>();
        let named = am_edge::handoff::hand_over(&kept);
        let error = am_core::self_update::become_program_with(&program, &[(am_edge::handoff::ENV, named.as_str())]);
        tracing::error!(%error, program = %program.display(), "the program could not be started again");
        // The switch to a new version goes back : the version which ran starts again.
        if let Some(previous) = am_core::self_update::exec_failed(&error.to_string()) {
            become_program(&previous);
        }
    }
    // Elsewhere the service manager starts the program again : the sockets close with this process.
    #[cfg(not(unix))]
    let _ = listeners;
    std::process::exit(1);
}

/// Completes when the process is asked to stop : Ctrl+C, or `SIGTERM` from a service manager or container runtime.
async fn shutdown_signal() {
    let interrupt = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!(%error, "the interrupt signal can not be watched");
            std::future::pending::<()>().await;
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => {
                tracing::error!(%error, "the terminate signal can not be watched");
                std::future::pending::<()>().await;
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = interrupt => tracing::info!("interrupt received, stopping"),
        () = terminate => tracing::info!("terminate received, stopping"),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::sync::Arc;

    use parking_lot::Mutex;

    use super::*;

    /// What a log writes, kept.
    #[derive(Clone, Default)]
    struct Kept(Arc<Mutex<Vec<u8>>>);

    impl Write for Kept {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    // One test, not two : what is told of a panic is told by the process (its hook) to the log of the thread which
    // panicked. Panics of a second test, on a thread of its own without a log, would be told through the same hook at
    // the same time, and the log of this one then misses its line now and then.
    #[test]
    fn a_panic_is_said_in_the_log_with_its_thread_and_its_place() {
        let kept = Kept::default();
        let writer = kept.clone();
        let log = tracing_subscriber::fmt().with_ansi(false).with_writer(move || writer.clone()).finish();
        log_panics();
        // The log of this test is the one of its thread : the panic is raised, and caught, on it.
        tracing::subscriber::with_default(log, || {
            let caught = std::panic::catch_unwind(|| panic!("a value nobody expected : {}", 7));
            assert!(caught.is_err());
        });
        let _ = std::panic::take_hook();
        let said = String::from_utf8_lossy(&kept.0.lock()).into_owned();
        assert!(said.contains("ERROR"), "{said}");
        assert!(said.contains("panic : a value nobody expected : 7"), "{said}");
        assert!(said.contains("at=crates/api-maker-be/src/main.rs:"), "{said}");
        assert!(said.contains("thread="), "{said}");

        // What a panic said is its words, plain or made, and nothing for what is no text.
        let caught = |work: fn()| std::panic::catch_unwind(work).expect_err("a panic");
        assert_eq!(said_by(caught(|| panic!("plain words")).as_ref()), "plain words");
        assert_eq!(said_by(caught(|| panic!("{} words", "made")).as_ref()), "made words");
        assert_eq!(said_by(caught(|| std::panic::panic_any(7_u8)).as_ref()), "nothing which can be read");
    }

    /// Transparent huge pages are off for the process and for what it starts (`THP_enabled` of a child, which Linux
    /// says from 5.0 on).
    #[cfg(target_os = "linux")]
    #[test]
    fn transparent_huge_pages_are_off_for_the_process_and_what_it_starts() {
        huge_pages_off().expect("turned off");
        assert!(rustix::thread::transparent_huge_pages_are_disabled().expect("asked"));
        let status = std::process::Command::new("cat").arg("/proc/self/status").output().expect("a child ran");
        let status = String::from_utf8_lossy(&status.stdout);
        let Some(line) = status.lines().find(|line| line.starts_with("THP_enabled:")) else { return };
        assert_eq!(line.split_whitespace().nth(1), Some("0"), "{line}");
    }

    /// The files of the sources of every crate of the workspace below `folder`, but their tests.
    fn sources_below(folder: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(folder) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if !matches!(name.as_str(), "tests" | "target" | "assets" | "vendor") {
                    sources_below(&path, found);
                }
            } else if name.ends_with(".rs") && name != "tests.rs" && !name.ends_with("_tests.rs") {
                found.push(path);
            }
        }
    }

    /// Every log a process of API Maker sets up (this server, its program of tools, the agent of a runner) loses a line it
    /// can not write, and says nothing of it. Told, `tracing_subscriber` says it with `eprintln!`, which panics when the
    /// error output is gone too : the output of a process is a pipe of who started it, which can go away while it runs.
    /// The task which logged ended there, the read of the agent of a runner of this machine with it (the runner lived on
    /// after its server, for days), and the log of a panic, which panicked again, ended the process.
    #[test]
    fn every_log_of_a_process_loses_what_it_can_not_write_without_a_word() {
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut files = Vec::new();
        sources_below(&crates, &mut files);
        let mut logs = 0;
        for file in &files {
            let text = std::fs::read_to_string(file).unwrap_or_default();
            // What the tests of a file set up is theirs.
            let text = text.split("#[cfg(test)]").next().unwrap_or_default();
            for (at, _) in text.match_indices("tracing_subscriber::fmt()") {
                let chain = &text[at..];
                let end = ["init()", "try_init()", "finish()"]
                    .iter()
                    .filter_map(|end| chain.find(end).map(|found| found + end.len()))
                    .min()
                    .unwrap_or(chain.len());
                let chain = &chain[..end];
                assert!(chain.contains(".log_internal_errors(false)"), "{} : {chain}", file.display());
                logs += 1;
            }
        }
        // The server, its program of tools, the agent of the runners.
        assert!(logs >= 3, "{logs} logs found below {}", crates.display());
    }
}
