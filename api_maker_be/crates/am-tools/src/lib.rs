//! The program `am_tools` : what the server needs only when code is saved or a page of the admin panel asks for it, in
//! a process of its own.
//!
//! - The compiler of TypeScript (`am-tsc`, the crates of swc) : the code of the accounts and the files of their SSR
//!   websites, when they are saved. What the server needs to know of compiled code (whether it is lean) is sealed
//!   into it (`am_code::lean::seal`).
//! - The parser of swc (`am-parse`) : what a pre-hook does (the security report), the code of a schema changed to
//!   follow its table, whether a name is a variable name, whether code compiled before seals were is lean.
//! - The declarations of TypeScript (`.d.ts`, the compiler of TypeScript run by QuickJS) : the editors of the panel.
//! - quicktype-core and postman-code-generators ([`libraries`]).
//! - The encoders of images (`am-images` : MozJPEG, libwebp, PNG).
//!
//! The server starts it the first time it needs one of them (crate `am-tools-client`), talks to it through its input
//! and its output ([`serve`], the frames of `am_tools_client::wire`), and closes its input when nothing was asked
//! for a while : the program ends, and the memory its compilers and libraries took goes back to the system with its
//! process. Nothing of this is linked into the server or into the agents of the sandboxes.
//!
//! Every ask runs on a thread of its own, many at once ; the answers go out as they end. The program never reaches the
//! network.

pub mod libraries;
mod memory;

use std::io::{Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use am_code::lean::Verdict;
use am_tools_client::wire::{self, Answer, Ask, Compiled, FromProgram, Page, ToProgram};
use parking_lot::Mutex;

/// The stack of the thread of an ask. Code which nests deeper is compiled on a thread with the stack it needs
/// (`am_parse::with_room`).
const STACK: usize = 16 << 20;

/// Where the frames go out : one frame at a time, whole.
type Output = Arc<Mutex<Box<dyn Write + Send>>>;

/// Serves a server : says hello, answers every ask of `input` on `output`, and returns once `input` ends.
pub fn serve(mut input: Box<dyn Read + Send>, output: Box<dyn Write + Send>) {
    let output: Output = Arc::new(Mutex::new(output));
    let hello = FromProgram::Hello {
        protocol: wire::PROTOCOL,
        version: env!("CARGO_PKG_VERSION").to_owned(),
        pid: std::process::id(),
    };
    if let Err(error) = wire::write_frame(&mut *output.lock(), &hello, b"") {
        tracing::error!(%error, "the server can not be written to");
        return;
    }
    loop {
        let (head, body) = match wire::read_frame(&mut input) {
            Ok(Some(frame)) => frame,
            Ok(None) => return,
            Err(error) => {
                tracing::error!(%error, "what the server wrote is no frame : the program ends");
                return;
            }
        };
        match serde_json::from_slice::<ToProgram>(&head) {
            Ok(ToProgram::Ask { id, ask }) => {
                let theirs = Arc::clone(&output);
                let what = ask.what();
                let started =
                    std::thread::Builder::new().name(format!("am-tools-{what}")).stack_size(STACK).spawn(move || {
                        let (answer, body) = answered(ask, &body);
                        write(&theirs, &FromProgram::Answer { id, answer }, &body);
                    });
                if let Err(error) = started {
                    tracing::error!(%error, what, "no thread for an ask");
                    let answer = Answer::Refused { why: format!("the program has no thread for it : {error}") };
                    write(&output, &FromProgram::Answer { id, answer }, b"");
                }
            }
            // Without its number, an ask can not be answered : the server sees its program end, and starts another.
            Err(error) => {
                tracing::error!(%error, "what the server wrote is no message of this protocol : the program ends");
                return;
            }
        }
    }
}

/// Writes a frame ; a server which reads no more is gone, and the program ends with its input.
fn write(output: &Output, message: &FromProgram, body: &[u8]) {
    if let Err(error) = wire::write_frame(&mut *output.lock(), message, body) {
        tracing::debug!(%error, "an answer could not be written : the server is gone");
    }
}

/// The answer of an ask, and the body which goes with it. A panic is an answer too : no ask is left without one.
fn answered(ask: Ask, body: &[u8]) -> (Answer, Vec<u8>) {
    let what = ask.what();
    match catch_unwind(AssertUnwindSafe(|| answer_of(ask, body))) {
        Ok(answered) => answered,
        Err(panic) => {
            let said = panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|said| (*said).to_owned()))
                .unwrap_or_else(|| "a panic without a message".to_owned());
            tracing::error!(what, said, "an ask panicked");
            (Answer::Refused { why: format!("{what} panicked : {said}") }, Vec::new())
        }
    }
}

fn answer_of(ask: Ask, body: &[u8]) -> (Answer, Vec<u8>) {
    let compiled = |made: am_tsc::Compiled| Compiled { code: made.code, map: made.map };
    let answer = match ask {
        Ask::Compile { code } => {
            stop_when_told(&code);
            Answer::Compiled { made: am_tsc::to_javascript(&code).map(compiled) }
        }
        Ask::CompileToRun { code } => {
            stop_when_told(&code);
            Answer::Compiled { made: am_tsc::to_javascript(&code).map(|made| sealed(compiled(made))) }
        }
        Ask::CompileMarked { code } => {
            stop_when_told(&code);
            Answer::Compiled { made: am_tsc::to_marked_javascript(&code).map(compiled) }
        }
        Ask::CompilePage { path, code } => Answer::Page {
            made: am_tsc::ssr::compile(&path, &code).map(|made| Page {
                code: made.code,
                map: made.map,
                facts: made.facts,
            }),
        },
        Ask::Declarations { code } => Answer::Text { made: am_tsc::to_declarations(&code) },
        Ask::NonText { json } => Answer::Text { made: Ok(am_tsc::error_of_non_text(&json)) },
        Ask::Library { library, function, arguments } => {
            Answer::Value { made: libraries::call(library, &function, &arguments) }
        }
        Ask::Compress { options } => match am_images::compress(body, &options) {
            Ok(mut made) => {
                let bytes = std::mem::take(&mut made.bytes);
                return (Answer::Compressed { made: Ok(made) }, bytes);
            }
            Err(error) => Answer::Compressed { made: Err(error) },
        },
        Ask::Lean { code } => Answer::Lean { verdict: Verdict::of(am_parse::lean::lean(&code)) },
        Ask::IsVariableName { name } => Answer::Yes { yes: am_parse::is_variable_name(&name) },
        Ask::AnalyzeHook { code } => Answer::Hook { analysis: am_parse::hooks::analyze(&code) },
        Ask::PatchSchema { code, columns, differences, renames } => {
            Answer::Schema { made: am_parse::schema::patched(&code, &columns, &differences, &renames) }
        }
    };
    (answer, Vec::new())
}

/// Compiled code with whether it is lean sealed into it : the server reads it there when a request runs the code,
/// and reads no code itself.
fn sealed(compiled: Compiled) -> Compiled {
    let verdict = Verdict::of(am_parse::lean::lean(&compiled.code));
    Compiled { code: am_code::lean::seal(&compiled.code, &verdict), map: compiled.map }
}

/// The tests of the server make the program stop as a crash would, at code which carries the text
/// `AM_TOOLS_TEST_ABORT` names : what the server does with the asks such a program had. A build which is not for
/// testing (optimised) never reads it.
fn stop_when_told(code: &str) {
    if cfg!(debug_assertions)
        && let Ok(told) = std::env::var("AM_TOOLS_TEST_ABORT")
        && !told.is_empty()
        && code.contains(&told)
    {
        std::process::abort();
    }
}
