//! What a server needs besides its code, built into the program : a server installed from a release has nothing
//! else.
//!
//! - the local client (`local-client/local-client.ts` of this repository, bundled with what it imports) and its
//!   sample config, which the repository of every account and API Maker Launchpad get;
//! - the declarations of API Maker for git (`assets/standalone/am-types/types.ts`), written to `am-types/` of the
//!   repository. The runner of JavaScript has the same file compiled (`types.js` of `am-sandbox`) : what
//!   `require('types')` gives code at run time;
//! - the guide of the repository for AI agents (`AGENTS.md`, [`crate::git::agents_md`]);
//! - the declarations of Node.js (`@types/node`) every code editor of TypeScript gets;
//! - the page of the process at `/`;
//! - the users a new installation starts with, the root user and the first administrator (`importDefaultUsers` names
//!   a file with other ones).
//!
//! The folder the server runs in wins where it has a file of its own (`src/tools/local-client.ts`,
//! `src/public/index.hbs`, `node_modules/@types/node`). The declarations of API Maker are the exception : they are
//! the ones of this program, whatever the folder holds. `tools/js/bundle_local_client.sh` writes the bundle of the
//! local client again, `tools/js/compile_types.sh` the declarations of API Maker compiled for the runner,
//! `tools/js/copy_editor_types.sh` the ones of Node.js.

use std::sync::Arc;

use am_packed::{Packed, packed};
use bson::{Bson, Document};

/// `localClient.js` : the local client, bundled.
pub static LOCAL_CLIENT_JS: Packed = packed!("assets/standalone/localClient.js");

/// `local-client-sample.config.js`
pub static LOCAL_CLIENT_SAMPLE_CONFIG: &str = include_str!("../assets/standalone/local-client-sample.config.js");

/// `am-types/types.ts` : the declarations of API Maker, the module `types` of the code of an account.
pub static TYPES_TS: Packed = packed!("assets/standalone/am-types/types.ts");

/// What an AI agent working in the repository of an account needs to know of API Maker : the text of the block of
/// API Maker in `AGENTS.md` ([`crate::git::agents_md`]). It goes with the version of the server.
pub static AGENTS_MD: &str = include_str!("../assets/standalone/AGENTS.md");

/// The users a new installation starts with when the settings name no file of them (`importDefaultUsers`) : the root
/// user (`root@root.com`) and the first administrator (`admin@admin.com`), whose passwords the installer prints.
pub static DEFAULT_USERS: &str = include_str!("../assets/standalone/default-users.json");

/// The page of the process (Handlebars), for a server whose folder has no `src/public/index.hbs`.
pub static PROCESS_PAGE: &str = include_str!("../assets/standalone/process-page.hbs");

/// The declarations of `@types/node` as the code editors are given them (`file:///node_modules/@types/node/…` → the
/// text of the file), as JSON compressed with Brotli.
static EDITOR_TYPES: &[u8] = include_bytes!("../assets/standalone/editor-types.json.br");

/// [`EDITOR_TYPES`], read : 2.6 MB of declarations, kept while the code editors ask for them ([`crate::kept`]).
static EDITOR_TYPES_READ: crate::kept::Kept<Document> = crate::kept::Kept::new(|| read_editor_types(EDITOR_TYPES));

/// The declarations of the packages every code editor of TypeScript gets, for a server whose folder has no
/// packages : the ones of Node.js.
#[must_use]
pub fn editor_types() -> Arc<Document> {
    EDITOR_TYPES_READ.value()
}

fn read_editor_types(compressed: &[u8]) -> Document {
    if compressed.is_empty() {
        return Document::new();
    }
    let mut json = Vec::new();
    if brotli::BrotliDecompress(&mut std::io::Cursor::new(compressed), &mut json).is_err() {
        return Document::new();
    }
    match am_value::json::parse(&String::from_utf8_lossy(&json)) {
        Ok(Bson::Document(read)) => read,
        _ => Document::new(),
    }
}

/// The local client which works with this server, bundled : the one of the folder the server runs in
/// (`src/tools/local-client.ts` or `.js`, bundled now) when it has one, else the copy built into the program.
///
/// # Errors
///
/// What bundling the local client of the folder throws.
pub async fn local_client(app_root: &std::path::Path) -> Result<String, crate::error::Thrown> {
    let tools = app_root.join("src").join("tools");
    let script = match [tools.join("local-client.ts"), tools.join("local-client.js")]
        .into_iter()
        .find(|candidate| candidate.exists())
    {
        Some(entry) => crate::git::common::bundled(&entry).await?,
        None => LOCAL_CLIENT_JS.text().into_owned(),
    };
    Ok(for_this_server(&script))
}

/// Where the source of the local client keeps the version of the server which writes it (`node localClient.js --version`).
const PLACE_OF_THE_VERSION: &str = "__AM_VERSION__";

/// The local client as this server writes it into a repository : its folders of today, and its version.
#[must_use]
pub fn for_this_server(script: &str) -> String {
    with_folders_of_today(script).replace(PLACE_OF_THE_VERSION, am_version::version())
}

/// The local client with the folders of today.
///
/// The source of the local client names the parts of an account by the folders they had in the repositories
/// written before (`src/Custom APIs`), which are the values of its `EGitSyncType`. Here the folders are named as the
/// tools of every language take them (`src/custom_apis`, [`crate::git::kinds::SyncType::folder`]) : each value of
/// that enum, and the few places which name a folder themselves, are written as the folder of today. What the local
/// client sends as the category of a change is such a value too : the server reads it as a folder
/// ([`crate::git::kinds::SyncType::of_folder`]).
#[must_use]
pub fn with_folders_of_today(script: &str) -> String {
    use crate::git::kinds::SyncType;
    let mut out = script.to_owned();
    for kind in SyncType::ALL.into_iter().filter(|kind| kind.folder() != kind.name()) {
        let (key, before, today) = (kind.key(), kind.name(), kind.folder());
        out = out.replace(
            &format!("EGitSyncType[\"{key}\"] = \"{before}\";"),
            &format!("EGitSyncType[\"{key}\"] = \"{today}\";"),
        );
    }
    // The folder of the user is asked about by its name.
    let user = SyncType::AdminUser;
    out = out.replace(&format!("\"{}\"", user.name()), &format!("\"{}\"", user.folder()));
    out.replace(
        &format!("\"src/{}\"", SyncType::TestCases.name()),
        &format!("\"src/{}\"", SyncType::TestCases.folder()),
    )
}

/// `local-client-sample.config.js` of the folder the server runs in, else the copy built into the program.
pub async fn local_client_sample(app_root: &std::path::Path) -> String {
    file_or(&app_root.join("src").join("tools").join("local-client-sample.config.js"), LOCAL_CLIENT_SAMPLE_CONFIG).await
}

/// The file of the folder the server runs in when it is there, else the copy built into the program.
pub async fn file_or(path: &std::path::Path, built_in: &'static str) -> String {
    match tokio::fs::read(path).await {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(_) => built_in.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_copy_is_there_and_whole() {
        assert!(LOCAL_CLIENT_JS.text().contains("__lcRequire"), "the local client is bundled");
        assert!(LOCAL_CLIENT_JS.text().contains("module.exports = __lcRequire(0);"));
        assert!(LOCAL_CLIENT_SAMPLE_CONFIG.contains("module.exports"));
        assert!(TYPES_TS.text().contains("export enum"), "the declarations of API Maker");
        assert!(AGENTS_MD.starts_with("# Guide for AI agents"), "the guide for AI agents");
        assert!(PROCESS_PAGE.contains("All systems running"), "the page of the process");
        let Ok(Bson::Array(users)) = am_value::json::parse(DEFAULT_USERS) else {
            panic!("the default users are a list")
        };
        let kinds: Vec<&str> = users.iter().filter_map(|user| user.as_document()?.get_str("userType").ok()).collect();
        assert_eq!(kinds, ["ROOT", "ADMIN"]);
        let types = editor_types();
        assert!(
            types.contains_key("file:///node_modules/@types/node/package.json"),
            "{:?}",
            types.keys().take(3).collect::<Vec<_>>()
        );
        assert!(types.contains_key("file:///node_modules/@types/node/index.d.ts"));
        assert!(types.keys().all(|path| path.starts_with("file:///node_modules/@types/node/")));
        assert!(types.len() > 50, "every file of the declarations : {}", types.len());
    }

    #[test]
    fn the_local_client_knows_the_parts_by_their_folders_of_today() {
        use crate::git::kinds::SyncType;
        let script = with_folders_of_today(&LOCAL_CLIENT_JS.text());
        let value = |kind: SyncType, folder: &str| format!("EGitSyncType[\"{}\"] = \"{folder}\";", kind.key());
        let mut known = Vec::new();
        for kind in SyncType::ALL {
            if !LOCAL_CLIENT_JS.text().contains(&value(kind, kind.name())) {
                continue;
            }
            known.push(kind);
            assert_eq!(script.matches(&value(kind, kind.folder())).count(), 1, "{}", kind.key());
            if kind.folder() != kind.name() {
                assert!(!script.contains(&value(kind, kind.name())), "{}", kind.key());
            }
        }
        // Every part the local client sends changes of.
        for kind in [
            SyncType::AdminUser,
            SyncType::CustomApis,
            SyncType::UtilityClasses,
            SyncType::Schedulers,
            SyncType::Events,
            SyncType::EventsWs,
            SyncType::TestCases,
            SyncType::Schemas,
            SyncType::Instances,
        ] {
            assert!(
                known.contains(&kind),
                "the local client does not know {} any more : see `with_folders_of_today`",
                kind.key()
            );
        }
        assert!(known.len() >= 24, "{} parts", known.len());
        // The folder of the user is asked about by its name : the value of the enum, and three questions.
        assert_eq!(
            LOCAL_CLIENT_JS.text().matches("\"Admin user\"").count(),
            4,
            "the local client changed : see `with_folders_of_today`"
        );
        assert_eq!(script.matches("\"admin_user\"").count(), 4);
        assert!(!script.contains("\"Admin user\""));
        assert!(script.contains("or in \"src/test_cases\" of this folder"));
        // Names only : the script is as long as it was, and written again it stays what it is.
        assert_eq!(script.lines().count(), LOCAL_CLIENT_JS.text().lines().count());
        assert_eq!(with_folders_of_today(&script), script);
    }

    #[tokio::test]
    async fn a_server_uses_its_copies_unless_its_folder_has_files_of_its_own() {
        let root = tempfile::tempdir().expect("a folder");
        let written = local_client(root.path()).await.expect("the local client");
        assert_eq!(written, for_this_server(&LOCAL_CLIENT_JS.text()));
        // "node localClient.js --version" says the version of the server which wrote it.
        assert_eq!(LOCAL_CLIENT_JS.text().matches(PLACE_OF_THE_VERSION).count(), 1);
        assert!(!written.contains(PLACE_OF_THE_VERSION) && written.contains(&format!("'{}'", am_version::version())));
        assert_eq!(local_client_sample(root.path()).await, LOCAL_CLIENT_SAMPLE_CONFIG);
        // The folder the server runs in wins.
        let tools = root.path().join("src").join("tools");
        std::fs::create_dir_all(&tools).expect("made");
        std::fs::write(tools.join("local-client-sample.config.js"), "module.exports = { mine: true };")
            .expect("written");
        std::fs::write(tools.join("local-client.js"), "module.exports = 1;").expect("written");
        assert_eq!(local_client_sample(root.path()).await, "module.exports = { mine: true };");
        let bundled = local_client(root.path()).await.expect("bundled");
        assert!(bundled.contains("module.exports = 1;") && bundled != LOCAL_CLIENT_JS.text(), "{bundled}");
    }

    #[test]
    fn the_page_of_the_process_shows_only_that_the_server_runs() {
        let handlebars = handlebars::Handlebars::new();
        let data = serde_json::json!({ "data": { "status": "running" } });
        let page = handlebars.render_template(PROCESS_PAGE, &data).expect("the template renders");
        assert!(page.contains("All systems running"));
        for internal in ["{{", "data.", "version", "Rust", "server1"] {
            assert!(!page.contains(internal), "{internal}");
        }
    }

    /// Where the runner of JavaScript keeps the module `types` : `types.js` of the assets of `am-sandbox`.
    fn types_js_of_the_runner() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../am-sandbox/assets/javascript/types.js")
    }

    /// The module `types` as code gets it at run time : the declarations compiled as the code of an account is.
    fn compiled(types_ts: &str) -> String {
        am_tsc::to_javascript(types_ts).expect("types.ts compiles").code
    }

    #[test]
    fn the_types_of_the_runner_are_the_declarations_compiled() {
        let kept = std::fs::read_to_string(types_js_of_the_runner()).expect("types.js of the runner");
        assert!(
            kept == compiled(&TYPES_TS.text()),
            "types.js of the runner is not types.ts compiled : run tools/js/compile_types.sh"
        );
        // What code reads from it at run time : the enums, and none of the features which are gone.
        for name in ["EType", "EStatusCode", "EAPIAccessType", "EHeader", "EContentType", "EResponseCase"] {
            assert!(kept.contains(&format!("    get {name} () {{")), "{name} is exported");
        }
        assert!(
            !TYPES_TS.text().contains("store-types") && !TYPES_TS.text().contains("uim"),
            "what is gone stays gone"
        );
    }

    /// Writes the module the runner gives code again, compiled from the declarations (`am-types/types.ts`) :
    /// `tools/js/compile_types.sh`.
    #[test]
    #[ignore = "writes types.js of the runner : tools/js/compile_types.sh"]
    fn write_the_types() {
        std::fs::write(types_js_of_the_runner(), compiled(&TYPES_TS.text())).expect("written");
    }

    /// The entry of the source of the local client : `local-client/local-client.ts` of this repository.
    fn source_of_the_local_client() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local-client/local-client.ts")
    }

    /// The source of the local client bundled, as the program carries it.
    fn bundle_of_the_source() -> String {
        let runtime = tokio::runtime::Builder::new_current_thread().build().expect("a runtime");
        runtime.block_on(crate::git::common::bundled(&source_of_the_local_client())).expect("the local client bundles")
    }

    #[test]
    fn the_local_client_of_the_program_is_its_source_bundled() {
        assert!(
            bundle_of_the_source() == LOCAL_CLIENT_JS.text(),
            "localClient.js is not local-client/local-client.ts bundled : run tools/js/bundle_local_client.sh"
        );
    }

    /// Writes the bundle of the local client again from its source : `tools/js/bundle_local_client.sh`.
    #[test]
    #[ignore = "writes the bundle of the local client : tools/js/bundle_local_client.sh"]
    fn write_the_local_client() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join("standalone");
        std::fs::write(assets.join("localClient.js"), bundle_of_the_source()).expect("written");
    }

    /// Writes the declarations of Node.js for the code editors again from a folder of the package `@types/node` :
    /// `tools/js/copy_editor_types.sh` (`AM_TYPES_NODE` is that folder).
    #[test]
    #[ignore = "writes the declarations of Node.js : tools/js/copy_editor_types.sh"]
    fn write_the_editor_types() {
        let folder = std::env::var("AM_TYPES_NODE").expect("AM_TYPES_NODE : the folder of the package @types/node");
        // The editors name the files by what follows `node_modules` : the folder has to be inside one.
        assert!(
            folder.replace('\\', "/").ends_with("node_modules/@types/node"),
            "{folder} is no node_modules/@types/node"
        );
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join("standalone");
        let mut read = Document::new();
        crate::sites::types::read_package(&folder, &mut read).expect("the declarations of Node.js");
        let json = am_value::json::to_string(&Bson::Document(read));
        let mut compressed = Vec::new();
        let params = brotli::enc::BrotliEncoderParams { quality: 11, lgwin: 24, ..Default::default() };
        brotli::BrotliCompress(&mut std::io::Cursor::new(json.as_bytes()), &mut compressed, &params)
            .expect("compressed");
        std::fs::write(assets.join("editor-types.json.br"), compressed).expect("written");
    }
}
