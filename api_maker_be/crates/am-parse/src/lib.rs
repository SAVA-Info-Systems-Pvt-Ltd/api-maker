//! JavaScript and TypeScript read with the parser of swc, in the program `am_tools` : the server reads no code.
//!
//! The code of an account is compiled when it is saved (crate `am-tsc`), and what the server needs to know of code is
//! read here, by the program, when the code is saved or a page of the admin panel asks for it. What is found crosses
//! to the server as the data of `am-code` :
//!
//! - [`lean`] : whether compiled code needs nothing but what it is handed, and runs in the server itself. It is sealed
//!   into the JavaScript a save compiles (`am_code::lean::seal`).
//! - [`hooks`] : what a pre-hook written in TypeScript does with the request (the security report).
//! - [`schema`] : the code of a schema changed to follow its table (the page of a table).
//! - [`with_room`] : code which nests deeper than a thread has stack for is read on a thread which has it, or refused.
//! - [`is_variable_name`] : whether a name is one JavaScript takes for a variable (a save of a utility class).

pub mod hooks;
pub mod lean;
mod room;
pub mod schema;

use swc_common::sync::Lrc;
use swc_common::{FileName, GLOBALS, SourceMap};

pub use room::{MOST_BRACKETS, MOST_STACK, Nesting, levels, nesting, with_room, with_room_for};

/// Whether a name is one JavaScript takes for a parameter and a variable (`SGeneralUtils.isValidJavascriptVariableName` :
/// `new Function(name, 'var ' + name)` does not throw, in sloppy mode), and has none of `;{ }=` nor white space around
/// it.
#[must_use]
pub fn is_variable_name(name: &str) -> bool {
    use swc_ecma_ast::EsVersion;
    use swc_ecma_parser::{EsSyntax, Syntax, parse_file_as_script};
    if name.trim() != name || name.contains([';', '{', ' ', '}', '=']) {
        return false;
    }
    // What `new Function` compiles : `(function anonymous(<name>\n) {\nvar <name>\n})`.
    let source = format!("(function anonymous({name}\n) {{\nvar {name}\n}})");
    // A name which nests (`[[[[…`, a pattern) is read where there is room for it ; one no stack has room for is none.
    let read = || {
        GLOBALS.set(&swc_common::Globals::default(), || {
            let source_map = SourceMap::default();
            let file = source_map.new_source_file(Lrc::new(FileName::Anon), source.clone());
            let mut errors = Vec::new();
            let parsed =
                parse_file_as_script(&file, Syntax::Es(EsSyntax::default()), EsVersion::latest(), None, &mut errors);
            parsed.is_ok() && errors.is_empty()
        })
    };
    with_room(&source, read).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variable_names_are_the_ones_javascript_takes() {
        for name in ["Users", "_a", "$b", "a1", "let", "yield", "await", "eval", "a,b", "ÿ"] {
            assert!(is_variable_name(name), "{name}");
        }
        for name in ["", " a", "a b", "1a", "class", "if", "a-b", "[a]", "a;", "a=1", "{a}", "a.b", "new"] {
            assert!(!is_variable_name(name), "{name}");
        }
    }
}
