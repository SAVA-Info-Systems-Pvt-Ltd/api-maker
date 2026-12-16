//! `am_tools` : the compilers and the libraries of API Maker the server starts when it needs them (see the crate).
//!
//! It is started by the server, never by hand : its input and its output are the frames of `am_tools_client::wire`,
//! and it ends when its input ends. What it logs goes to its error output, a line each (`LEVEL target: message`), which
//! the server writes into its own log ; `AM_LOG` sets what is logged, as for the server (warnings and errors by
//! default). `am_tools --version` says its version.

// The allocator of the server : the compiler of swc makes and frees many small things.
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() {
    if std::env::args().nth(1).is_some_and(|argument| argument == "--version") {
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout(), "am_tools {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let filter = tracing_subscriber::EnvFilter::try_from_env("AM_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn"));
    // A line which can not be written is lost : the error output of the program is a pipe of its server, which can be
    // gone. Told of it, the log wrote the error with `eprintln!` to that same output, which panics.
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .without_time()
        .with_env_filter(filter)
        .log_internal_errors(false)
        .init();
    am_tools::serve(Box::new(std::io::stdin()), Box::new(std::io::stdout()));
    // What still runs (a library which loads) has nobody to answer : the program ends without waiting for it.
    std::process::exit(0);
}
