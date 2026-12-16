//! The files of the SSR websites of the accounts, compiled when they are saved : TypeScript and TSX to JavaScript
//! which the engine of the websites runs (`am-ssr`), with its source map, and what each file says of itself.
//!
//! - The JavaScript is a CommonJS module for ES2022, as the code of the accounts is ([`crate::to_javascript`]), with
//!   its JSX compiled to string templates ([`jsx`]).
//! - The engine wraps every module in a function of its own, which hands it [`am_code::ssr::RUNTIME`] : what the
//!   templates call.
//! - What a file says of itself ([`Facts`]) is read from its code after its types are gone, before it is compiled.
//!
//! The server knows which files are code ([`am_code::ssr::is_code`]) and the rules of HTML the templates follow
//! ([`am_code::ssr::html`]) without this crate : it compiles nothing itself, the program `am_tools` does.
//!
//! A `.tsx` file is TSX ; a `.ts` file TypeScript, which has no JSX and reads `<T>value` as a cast.

mod facts;
mod jsx;

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use swc::config::Options;
use swc::{Compiler, HandlerOpts, try_with_handler};
use swc_common::errors::ColorConfig;
use swc_common::{FileName, GLOBALS, SourceMap};

pub use am_code::ssr::{Facts, RUNTIME, html, is_code};

/// The options a file of a website is compiled with : those of the code of the accounts, for ES2022, with TSX
/// for a `.tsx` file (the name of the file decides).
const OPTIONS: &str = r#"{
    "sourceMaps": true,
    "isModule": true,
    "module": {
        "type": "commonjs",
        "strict": true,
        "importInterop": "none",
        "ignoreDynamic": true
    },
    "swcrc": false,
    "jsc": {
        "parser": { "syntax": "typescript", "tsx": false, "dynamicImport": true },
        "transform": {},
        "target": "es2022"
    }
}"#;

/// A compiled file of a website.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compiled {
    /// The JavaScript : a CommonJS module, its JSX compiled to templates.
    pub code: String,
    /// The source map (version 3, as JSON) from `code` to the file, named by its path.
    pub map: String,
    /// What the file says of itself.
    pub facts: Facts,
}

/// Compiles a file of a website, `path` being its place in the website (`pages/index.tsx`) : the name its source
/// map gives it and its errors say.
///
/// # Errors
///
/// The text `@swc/core` writes of what it refuses (the picture of every error, with its place), and the mistakes
/// of the JSX which no HTML can be made of (`<br>` with children, a `javascript:` address).
pub fn compile(path: &str, code: &str) -> Result<Compiled, String> {
    // The templates take a level of the walk for each level of JSX : twice the room.
    crate::with_room_for(code, 2, || compiled_here(path, code))?
}

fn compiled_here(path: &str, code: &str) -> Result<Compiled, String> {
    let tsx = path.ends_with(".tsx") || path.ends_with(".jsx");
    let options = if tsx { OPTIONS.replace(r#""tsx": false"#, r#""tsx": true"#) } else { OPTIONS.to_owned() };
    let mut options: Options = serde_json::from_str(&options).map_err(|error| error.to_string())?;
    options.filename = path.to_owned();
    options.config.adjust(Path::new(&options.filename));
    let skip_filename = !options.config.error.filename.into_bool();

    let facts = Rc::new(RefCell::new(Facts::default()));
    let source_map = Arc::new(SourceMap::default());
    let compiler = Compiler::new(Arc::clone(&source_map));
    let handler_options = HandlerOpts { color: ColorConfig::Never, skip_filename };
    GLOBALS
        .set(&swc_common::Globals::default(), || {
            try_with_handler(Arc::clone(&source_map), handler_options, |handler| {
                // A panic inside the compiler is an error of this one file, never of the process.
                let made = catch_unwind(AssertUnwindSafe(|| {
                    compiler.run(|| {
                        let file = source_map.new_source_file(Arc::new(FileName::Real(path.into())), code.to_owned());
                        let read = Rc::clone(&facts);
                        // Before the passes of swc, after the types are gone : the facts, then the templates.
                        let templates = move |_: &swc_ecma_ast::Program| {
                            swc_ecma_ast::fn_pass(move |program| {
                                *read.borrow_mut() = facts::of(program);
                                jsx::Templates::run(program);
                            })
                        };
                        let nothing = |_: &swc_ecma_ast::Program| swc_ecma_ast::noop_pass();
                        compiler.process_js_with_custom_pass(
                            file,
                            None,
                            handler,
                            &options,
                            swc_common::comments::SingleThreadedComments::default(),
                            templates,
                            nothing,
                        )
                    })
                }));
                match made {
                    Ok(made) => made,
                    Err(panic) => {
                        let said = panic
                            .downcast_ref::<String>()
                            .cloned()
                            .or_else(|| panic.downcast_ref::<&str>().map(|said| (*said).to_owned()))
                            .unwrap_or_else(|| "unknown panic message".to_owned());
                        Err(anyhow::anyhow!("failed to handle: {said}"))
                    }
                }
            })
        })
        .map(|made| Compiled { code: made.code, map: made.map.unwrap_or_default(), facts: facts.take() })
        .map_err(|error| crate::debug_print(&error.to_pretty_error()))
}

#[cfg(test)]
mod tests;
