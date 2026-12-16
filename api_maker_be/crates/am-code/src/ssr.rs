//! What the server knows of the files of the SSR websites without compiling them : which files are code, what a
//! compiled file says of itself, and the rules of HTML the compiled pages and the server share ([`html`]).
//!
//! The files are compiled when they are saved, by the program `am_tools` (`am_tsc::ssr::compile`) : TypeScript and
//! TSX to JavaScript, its JSX to string templates which call the runtime [`RUNTIME`].

pub mod html;

use serde_json::Value;

/// The object of the runtime the compiled JSX calls : a parameter of the function every module is wrapped in
/// (`am-ssr`, `runtime.js`).
pub const RUNTIME: &str = "__amj";

/// Whether a file of a website is code the engine runs : TypeScript, TSX, JavaScript.
#[must_use]
pub fn is_code(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    [".ts", ".tsx", ".js", ".jsx", ".mjs"].iter().any(|extension| name.ends_with(extension)) && !name.ends_with(".d.ts")
}

/// What a file of a website says of itself, read from its code without running it when it is compiled : what it
/// exports, the modules it imports, and its settings (`export const config = { ... }`).
///
/// The server decides with these before any code of the page runs : which methods an endpoint answers, whether a
/// page takes a form, who may open it, how long it is kept. The settings are the parts of the object which are
/// written as values (texts, numbers, flags, lists and objects of those) : a part which is code (`access: (ctx) =>
/// ...`) is named in [`Facts::dynamic`], and decided by the runtime when the page renders.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Facts {
    /// The names it exports : `default`, `config`, `loader`, `GET`...
    pub exports: Vec<String>,
    /// The modules it imports, as they are written (`./Card`, `am-ssr`).
    pub imports: Vec<String>,
    /// Its settings : what `export const config` holds as values. `None` when it has none.
    pub config: Option<Value>,
    /// The parts of its settings which are code, by their path (`access`, `cache.maxAge`).
    pub dynamic: Vec<String>,
    /// What its default export is, when it is an object of values : `export default { ... }`, or such an object
    /// handed to a function (`export default defineSite({ ... })`). The settings of a website.
    pub default: Option<Value>,
    /// The parts of the default export which are code.
    pub default_dynamic: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_is_typescript_tsx_and_javascript_but_declarations() {
        for path in ["pages/index.tsx", "lib/a.ts", "x.js", "y.jsx", "z.mjs", "site.config.ts"] {
            assert!(is_code(path), "{path}");
        }
        for path in ["types.d.ts", "public/app.css", "README.md", "data.json", "pages/a.tsx/"] {
            assert!(!is_code(path), "{path}");
        }
    }

    #[test]
    fn facts_cross_as_json_and_come_back_the_same() {
        let facts = Facts {
            exports: vec!["default".to_owned(), "config".to_owned()],
            imports: vec!["./Card".to_owned()],
            config: Some(serde_json::json!({ "methods": ["GET"], "cache": { "maxAge": 60 } })),
            dynamic: vec!["access".to_owned()],
            default: None,
            default_dynamic: Vec::new(),
        };
        let json = serde_json::to_string(&facts).expect("written");
        assert_eq!(serde_json::from_str::<Facts>(&json).expect("read"), facts);
    }
}
