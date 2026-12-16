//! TypeScript to JavaScript, as the Node.js backend does it when code is saved.
//!
//! The Node.js backend compiles the TypeScript of an account (hooks, custom APIs, schemas, utility classes…) with
//! `@swc/core` at the moment it is saved, and keeps the JavaScript and its source map next to the TypeScript. What
//! runs later is that JavaScript, and the lines of an error are found through that source map, so both are made
//! here the way `@swc/core` makes them, byte for byte : this crate calls the crates `@swc/core` is built from, the
//! way its Node.js binding calls them, with the options of `TypescriptUtils.convertTsToJs`. The crates are the
//! newest ones (what `@swc/core` 1.16.13 gives ; the Node.js backend has 1.15.7, which prints the helpers of
//! classes with more brackets).
//!
//! Code which nests deeper than a thread has stack for is compiled on a thread with the stack it needs, and
//! refused beyond what any thread has ([`am_parse::with_room`]) : the compiler walks code a call a level.
//!
//! The compiler is no part of the server : it runs in the program `am_tools` (crate `am-tools`), which the server
//! starts when code is saved. What the server reads of code without compiling it is read with the parser alone
//! (`am-parse`).
//!
//! Compiling is work for the processor : callers on an async runtime use [`tokio::task::spawn_blocking`] or
//! the like.

use std::fmt::{self, Write as _};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Arc;

use swc::config::Options;
use swc::{Compiler, HandlerOpts, try_with_handler};
use swc_common::errors::ColorConfig;
use swc_common::{FileName, GLOBALS, SourceMap};
use swc_ecma_visit::VisitMutWith as _;

mod declarations;
mod marks;
mod memory;
pub mod ssr;
use am_parse::with_room_for;
pub use declarations::to_declarations;
pub use marks::MARK;

/// What `@swc/core` answers for code which is no text : the binding hands `JSON.stringify(code)` to the compiler as
/// an AST, which serde refuses (`invalid type: integer `5`, expected struct Type`). `json` is that JSON.
#[must_use]
pub fn error_of_non_text(json: &str) -> String {
    let value: serde_json::Value = match serde_json::from_str(json) {
        Ok(value) => value,
        Err(error) => return error.to_string(),
    };
    match serde_json::from_value::<swc_ecma_ast::Program>(value) {
        Err(error) => format!("\n\nCaused by:\n    failed to handle: failed to deserialize Program: {error:?}"),
        // An AST of swc itself : this backend takes code as text only.
        Ok(_) => "An AST is no code this backend compiles : send the code as text.".to_owned(),
    }
}

/// The name every piece of code is compiled under : it is the `sources` entry of the source map and the file
/// named by the picture of a syntax error.
pub const FILE_NAME: &str = "main.ts";

/// The options of `TypescriptUtils.convertTsToJs`, as they are handed to `swc.transform`.
const OPTIONS: &str = r#"{
    "filename": "main.ts",
    "sourceMaps": true,
    "isModule": true,
    "module": {
        "type": "commonjs",
        "strict": true,
        "importInterop": "none",
        "ignoreDynamic": true,
        "preserveImportMeta": true
    },
    "swcrc": false,
    "jsc": {
        "parser": { "syntax": "typescript", "jsx": false, "dynamicImport": true },
        "transform": {},
        "target": "es2021"
    }
}"#;

/// What compiling gives : the JavaScript and the source map which leads back to the TypeScript.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compiled {
    /// The JavaScript, a CommonJS module for ES2021.
    pub code: String,
    /// The source map (version 3, as JSON) from `code` to the TypeScript.
    pub map: String,
}

/// Compiles TypeScript to JavaScript.
///
/// # Errors
///
/// The text `@swc/core` rejects with (`error.message` in Node.js) : the picture of every syntax error, then what
/// caused it. The picture is plain text, as it is in a process whose output is no terminal.
pub fn to_javascript(code: &str) -> Result<Compiled, String> {
    compiled(code, false)
}

/// Compiles TypeScript to JavaScript which says where it is : [`to_javascript`], with a call of [`MARK`] (a function
/// which does nothing, given by who runs the code) before every value the code makes and before every statement.
/// The source map leads from each mark to the place of what follows it in the TypeScript.
///
/// QuickJS notes the place of its code only at calls and a few other things : an error it throws itself inside the
/// object settings are made of is said at the last call before it, lines away. With the marks it is said at its
/// line. Marked code is run only to ask where an error is ; what is kept and run is the code of [`to_javascript`].
///
/// # Errors
///
/// As [`to_javascript`].
pub fn to_marked_javascript(code: &str) -> Result<Compiled, String> {
    compiled(code, true)
}

/// [`to_javascript`], with the marks of [`to_marked_javascript`] when `marked` : compiled where the stack has room
/// for the code ([`am_parse::with_room`]).
fn compiled(code: &str, marked: bool) -> Result<Compiled, String> {
    // A mark puts what it marks two levels deeper (`(__amAt(), value)`).
    with_room_for(code, if marked { 3 } else { 1 }, || compiled_here(code, marked))?
}

/// [`compiled`], on the stack of the thread which calls it.
fn compiled_here(code: &str, marked: bool) -> Result<Compiled, String> {
    let mut options: Options = serde_json::from_str(OPTIONS).map_err(|error| error.to_string())?;
    // The Node.js binding lets the name of the file decide between TypeScript and TSX.
    options.config.adjust(Path::new(&options.filename));
    let skip_filename = !options.config.error.filename.into_bool();

    let source_map = Arc::new(SourceMap::default());
    let compiler = Compiler::new(Arc::clone(&source_map));
    let handler_options = HandlerOpts { color: ColorConfig::Never, skip_filename };
    GLOBALS
        .set(&swc_common::Globals::default(), || {
            try_with_handler(Arc::clone(&source_map), handler_options, |handler| {
                // A panic inside the compiler is an error of this one piece of code, never of the process.
                let made = catch_unwind(AssertUnwindSafe(|| {
                    compiler.run(|| {
                        let file =
                            source_map.new_source_file(Arc::new(FileName::Real(FILE_NAME.into())), code.to_owned());
                        if !marked {
                            return compiler.process_js_file(file, handler, &options);
                        }
                        // The marks are put last, into the code as it will be printed.
                        let marks = |_: &swc_ecma_ast::Program| {
                            swc_ecma_ast::fn_pass(|program| program.visit_mut_with(&mut marks::Marks))
                        };
                        let nothing = |_: &swc_ecma_ast::Program| swc_ecma_ast::noop_pass();
                        compiler.process_js_with_custom_pass(
                            file,
                            None,
                            handler,
                            &options,
                            swc_common::comments::SingleThreadedComments::default(),
                            nothing,
                            marks,
                        )
                    })
                }));
                let panic = match made {
                    Ok(made) => return made,
                    Err(panic) => panic,
                };
                if let Some(said) = panic.downcast_ref::<String>() {
                    Err(anyhow::anyhow!("failed to handle: {said}"))
                } else if let Some(said) = panic.downcast_ref::<&str>() {
                    Err(anyhow::anyhow!("failed to handle: {said}"))
                } else {
                    Err(anyhow::anyhow!("failed to handle with unknown panic message"))
                }
            })
        })
        .map(|made| Compiled { code: made.code, map: made.map.unwrap_or_default() })
        // The binding hands Node.js the debug print of the error : its message and what caused it.
        .map_err(|error| debug_print(&error.to_pretty_error()))
}

/// What `{:?}` prints for an `anyhow::Error` (`anyhow/src/fmt.rs`) : the message, then `Caused by:` and every cause
/// under it. Without the backtrace that print ends with when `RUST_BACKTRACE` or `RUST_LIB_BACKTRACE` asks for one
/// (as an IDE running the tests does) : the text goes to the person who saved the code, whatever the environment of
/// this process is.
pub(crate) fn debug_print(error: &anyhow::Error) -> String {
    let mut chain = error.chain();
    let mut print = chain.next().map(ToString::to_string).unwrap_or_default();
    let causes: Vec<_> = chain.collect();
    if !causes.is_empty() {
        print.push_str("\n\nCaused by:");
        let numbered = causes.len() > 1;
        for (number, cause) in causes.into_iter().enumerate() {
            print.push('\n');
            let mut indented = Indented { print: &mut print, number: numbered.then_some(number), started: false };
            // Writing into a String never fails.
            let _ = write!(indented, "{cause}");
        }
    }
    print
}

/// How anyhow writes a cause : its first line after four spaces, or after its number in five columns and `: ` when
/// there are several causes, and its next lines under the first one.
struct Indented<'a> {
    print: &'a mut String,
    number: Option<usize>,
    started: bool,
}

impl fmt::Write for Indented<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for (index, line) in text.split('\n').enumerate() {
            if !self.started {
                self.started = true;
                match self.number {
                    Some(number) => write!(self.print, "{number: >5}: ")?,
                    None => self.print.push_str("    "),
                }
            } else if index > 0 {
                self.print.push('\n');
                self.print.push_str(if self.number.is_some() { "       " } else { "    " });
            }
            self.print.push_str(line);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_which_is_no_text_is_refused_as_swc_refuses_it() {
        let caused = |what: &str| {
            format!(
                "\n\nCaused by:\n    failed to handle: failed to deserialize Program: Error(\"{what}\", line: 0, column: 0)"
            )
        };
        assert_eq!(error_of_non_text("5"), caused("invalid type: integer `5`, expected struct Type"));
        assert_eq!(error_of_non_text("1.5"), caused("invalid type: floating point `1.5`, expected struct Type"));
        assert_eq!(error_of_non_text("true"), caused("invalid type: boolean `true`, expected struct Type"));
        assert_eq!(error_of_non_text("null"), caused("invalid type: null, expected struct Type"));
        assert_eq!(error_of_non_text("{}"), caused("missing field `type`"));
        assert_eq!(error_of_non_text("{\"a\":1}"), caused("missing field `type`"));
        assert_eq!(error_of_non_text("[]"), caused("invalid length 0, expected struct Type with 1 element"));
    }

    #[test]
    fn types_are_taken_away() {
        let made = to_javascript("const x: number = 1;").expect("compiles");
        assert_eq!(made.code, "\"use strict\";\nconst x = 1;\n");
        assert_eq!(
            made.map,
            r#"{"version":3,"sources":["main.ts"],"sourcesContent":["const x: number = 1;"],"names":["x"],"mappings":";AAAA,MAAMA,IAAY"}"#
        );
    }

    #[test]
    fn helpers_are_written_into_the_file() {
        let made = to_javascript("export class A { b = 1; }").expect("compiles");
        assert!(made.code.contains("function _define_property(obj, key, value)"), "{}", made.code);
        assert!(!made.code.contains("@swc/helpers"), "{}", made.code);
    }

    #[test]
    fn a_syntax_error_is_told_as_node_tells_it() {
        let error = to_javascript("let a = ;").expect_err("no JavaScript");
        assert!(error.starts_with("  x Expression expected\n"), "{error}");
        assert!(error.contains(",-[main.ts:1:1]"), "{error}");
        assert!(error.ends_with("\n\n\nCaused by:\n    Syntax Error"), "{error}");
        assert!(!error.contains('\u{1b}'), "no colors : {error}");
    }

    #[test]
    fn errors_are_printed_as_anyhow_prints_them_without_a_backtrace() {
        let alone = anyhow::anyhow!("one\ntwo");
        assert_eq!(debug_print(&alone), "one\ntwo");
        let caused = anyhow::anyhow!("Syntax Error").context("  x Expression expected\n   `----\n");
        assert_eq!(debug_print(&caused), "  x Expression expected\n   `----\n\n\nCaused by:\n    Syntax Error");
        let causes = anyhow::anyhow!("first\nsecond line").context("middle").context("top");
        assert_eq!(debug_print(&causes), "top\n\nCaused by:\n    0: middle\n    1: first\n       second line");
        for error in [&alone, &caused, &causes] {
            // The same text as anyhow's own print, up to the backtrace it adds when the environment asks for one.
            let print = format!("{error:?}");
            let mut wanted = print.as_str();
            if error.backtrace().status() == std::backtrace::BacktraceStatus::Captured {
                wanted = print.split("\n\nStack backtrace:\n").next().unwrap_or_default();
            }
            assert_eq!(debug_print(error), wanted);
        }
    }

    #[test]
    fn marked_code_calls_the_mark_before_every_value_and_statement() {
        let code = "import * as T from 'types';\nlet schema: any = {\n    name: T.EType.string,\n    kind: 'plain',\n    check: (value: string) => value.trim(),\n    list: [T.EType.number, 5],\n};\nfunction made(count: number) {\n    return count ? schema : undefined;\n}\nmodule.exports = { schema, made: made(1) };\n";
        let plain = to_javascript(code).expect("compiles");
        let marked = to_marked_javascript(code).expect("compiles");
        assert!(!plain.code.contains(MARK), "{}", plain.code);
        // A value which can throw when it is made has its mark ; a text, a number and a function have none.
        assert!(marked.code.contains("name: (__amAt(), _types.EType.string)"), "{}", marked.code);
        assert!(marked.code.contains("kind: 'plain'"), "{}", marked.code);
        assert!(marked.code.contains("check: (value)=>(__amAt(), value.trim())"), "{}", marked.code);
        assert!(marked.code.contains("(__amAt(), _types.EType.number),"), "{}", marked.code);
        // `{ schema }` is `{ schema: schema }`, and every statement has a mark before it, after the directive.
        assert!(marked.code.contains("schema: (__amAt(), schema)"), "{}", marked.code);
        assert!(marked.code.starts_with("\"use strict\";\n"), "{}", marked.code);
        assert!(
            marked
                .code
                .contains("    __amAt();\n    return (__amAt(), count ? (__amAt(), schema) : (__amAt(), undefined));"),
            "{}",
            marked.code
        );
        // The map of the marked code leads back to the same TypeScript.
        assert!(marked.map.contains("\"sourcesContent\":[\"import * as T from 'types';"), "{}", marked.map);
        assert_ne!(marked.map, plain.map);
        // What does not compile says so the same way.
        assert_eq!(to_marked_javascript("let a = ;").err(), to_javascript("let a = ;").err());
    }

    #[test]
    fn nothing_compiles_to_the_module_header() {
        let made = to_javascript("").expect("compiles");
        assert_eq!(made.code, "\"use strict\";\n");
        assert_eq!(made.map, r#"{"version":3,"sources":[],"names":[],"mappings":""}"#);
    }
}
