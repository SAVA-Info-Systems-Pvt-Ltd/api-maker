//! The SSR websites of the accounts (`notes/ssr.md`).
//!
//! A website is files : pages in TSX (`pages/`), components and code of its own, the files it sends as they are
//! (`public/`), its settings (`site.config.ts`). The server keeps them, compiles each when it is saved
//! (`am_tsc::ssr`) and hands this crate what it renders with :
//!
//! - [`routes`] : which file answers a path.
//! - [`Pool`] : the threads which render, each with an engine (QuickJS) per website it renders ([`engine`]).
//!   What a page asks of the server is a [`Host`] call.
//! - [`html`] : what the server writes into a page as it leaves (the markers, the head).
//! - [`libraries`] : the UI libraries a website loads in its pages.
//! - [`templates`] : the websites a new website starts from.
//! - [`TYPES`] : the declarations of the module `am-ssr` and of JSX, for the editors and the repository.

mod engine;
pub mod html;
pub mod libraries;
pub mod mime;
mod pool;
pub mod routes;
mod site;
pub mod sourcemap;
pub mod templates;

pub use pool::{Pool, Settings, Stats};
pub use site::{Console, Failed, Failure, Host, Limits, Meta, Module, NoConsole, Rendered, Site, Source};

/// The parameter compiled JSX finds the functions of its templates in (`am_tsc::ssr::RUNTIME`).
pub const RUNTIME_PARAMETER: &str = "__amj";

/// The declarations of the module `am-ssr` and of JSX : what the code editors and the repository of an account know
/// of a page.
pub static TYPES: &str = include_str!("../assets/am-ssr.d.ts");

/// The name of the file of [`TYPES`] next to a website (in the repository of its account).
pub const TYPES_FILE: &str = "am-ssr.d.ts";

/// The settings of TypeScript of a website for the editors (`tsconfig.json`) : its files are checked as the server
/// compiles them, JSX kept, `@/` the root of the website, with [`TYPES`] next to them. TypeScript 5 and later.
#[must_use]
pub fn ts_config() -> String {
    let config = serde_json::json!({
        "compilerOptions": {
            "target": "ES2022",
            "module": "ESNext",
            "moduleResolution": "Bundler",
            "jsx": "preserve",
            "strict": true,
            "noEmit": true,
            "skipLibCheck": true,
            "resolveJsonModule": true,
            "esModuleInterop": true,
            "allowSyntheticDefaultImports": true,
            "allowJs": true,
            "isolatedModules": true,
            "paths": { "@/*": ["./*"] },
            "types": [],
        },
        "include": ["**/*.ts", "**/*.tsx", "**/*.json", TYPES_FILE],
        "exclude": ["public"],
    });
    serde_json::to_string_pretty(&config).unwrap_or_default() + "\n"
}
