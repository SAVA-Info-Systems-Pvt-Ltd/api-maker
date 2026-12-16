//! The routes under `/api/sites/types` (`CommonApiController`). Here : the files an account's sandbox is made
//! from, as the admin panel shows them for the account to change (`getDefaultDockerfile`, …), and the declarations
//! the code editors of the panel are given : of the tables of the account, of its utility classes and of the
//! packages its code can use, and, for the editors of settings, of what settings find when the server runs them.
//!
//! The Node.js backend opens all of them without a token (its sandboxes ask them too). Here the files of the
//! sandboxes, which are the same for everybody, stay open ; the declarations of an account (`/:adminUserId/...`)
//! are what that account keeps, and are given to the token of the panel only : to the account itself, to the root
//! user and to the token of the process ([`crate::sites::reach::Asker::admit_page`]).

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use crate::app::{App, collection};
use crate::error::Thrown;
use crate::request::ApiRequest;
use crate::sandbox_files::{File, read};
use crate::sites::generic::cast_filter;
use crate::sites::instances::{errors_of, js_error, thrown_as_is};
use crate::sites::models::Model;

/// A page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Name {
    /// `POST /get-default-dockerfile`
    DefaultDockerfile,
    /// `POST /get-default-dockerfile-base`
    DefaultDockerfileBase,
    /// `POST /get-default-dockerfile-extended-base`
    DefaultDockerfileExtendedBase,
    /// `POST /get-default-pnpm-workspace-yaml`
    DefaultPnpmWorkspaceYaml,
    /// `POST /:adminUserId/db-interfaces` : the file `db-interfaces.d.ts` of the tables of an account.
    DbInterfaces,
    /// `POST /:adminUserId/language-types` : the tables of an account with their columns
    /// ([`super::schema_tables`]).
    LanguageTypes,
    /// `POST /:adminUserId/utility-class-types` : the declarations of the utility classes of an account.
    UtilityClassTypes,
    /// `POST /:adminUserId/get-common-types-from-be` : the declarations of the packages the code can use.
    CommonTypes,
    /// `POST /:adminUserId/settings-types` : the declarations of what the settings of an account find when the
    /// server runs them ([`settings_types`]) : what the editors of settings are given in place of the packages.
    SettingsTypes,
}

impl Name {
    /// The files of the sandboxes and the utility classes catch what they throw and answer it as errors; the
    /// interfaces of the tables do not, and the types of the packages only after the account was read (see
    /// [`handle`]).
    #[must_use]
    pub fn catches(self) -> bool {
        !matches!(self, Self::DbInterfaces | Self::CommonTypes)
    }

    /// Whether the page is answered without the token of the panel : the files a sandbox is made from. What an
    /// account keeps is not.
    #[must_use]
    pub fn is_public(self) -> bool {
        !matches!(
            self,
            Self::DbInterfaces
                | Self::LanguageTypes
                | Self::UtilityClassTypes
                | Self::CommonTypes
                | Self::SettingsTypes
        )
    }

    /// Whether the answer is compressed as the routes with the `compressionSettings` of the Node.js backend are.
    #[must_use]
    pub fn compresses(self) -> bool {
        matches!(
            self,
            Self::DbInterfaces
                | Self::LanguageTypes
                | Self::UtilityClassTypes
                | Self::CommonTypes
                | Self::SettingsTypes
        )
    }
}

/// Where the code editors find the declarations they are given.
const EDITOR_TYPES: &str = "file:///node_modules/@types/";

/// The file the code editors of settings are given the declarations of what settings find in.
const SETTINGS_TYPES: &str = "api-maker-settings/index.d.ts";

/// The folder of a utility class without one (`EvalUtils.UTILITY_INITIAL`).
const UTILITY_INITIAL: &str = "utils/";

/// The endings of the files of a package which are read for the code editors.
const EXTENSIONS: [&str; 2] = [".d.ts", "package.json"];

/// The packages whose declarations every code editor of TypeScript gets, read from the packages of the backend
/// (`getCommonTypesDirectories`) : the ones of Node.js. A sandbox has only the packages its account adds (their
/// declarations are read in the sandbox), so the packages api_maker_be put in every sandbox (`ajv`, `moment`,
/// `lodash`…) are not declared any more.
const COMMON_PACKAGES: [&str; 1] = ["@types/node"];

/// The folders of packages which never hold declarations the code editors need (`SFileUtils.skipDirs`).
const SKIPPED_FOLDERS: [&str; 41] = [
    "node_modules",
    "__tests__",
    "__mocks__",
    "__fixtures__",
    "test",
    "tests",
    "testing",
    "spec",
    "specs",
    "fixture",
    "fixtures",
    "example",
    "examples",
    "demo",
    "demos",
    "doc",
    "docs",
    "documentation",
    "website",
    "site",
    "script",
    "scripts",
    "tool",
    "tools",
    "bin",
    "coverage",
    ".nyc_output",
    ".git",
    ".github",
    ".gitlab",
    ".vscode",
    ".idea",
    "bench",
    "benchmark",
    "benchmarks",
    "assets",
    "images",
    "img",
    "media",
    "ts3.1-typings",
    "ts4.8",
];

/// The declarations of the packages of the backend, read once (`commonLibraryTypeObj`) : what was read before
/// something went wrong stays, as it does in the Node.js backend.
static COMMON: tokio::sync::Mutex<Option<Arc<Document>>> = tokio::sync::Mutex::const_new(None);

/// Does what a page asks.
///
/// # Errors
///
/// When the database refuses, and what the pages throw (see [`Name::catches`]).
pub async fn handle(app: &Arc<App>, request: &ApiRequest, name: Name) -> Result<Bson, Thrown> {
    let admin = request.param("adminUserId").unwrap_or_default();
    let file = match name {
        Name::DefaultDockerfile => File::Dockerfile,
        Name::DefaultDockerfileBase => File::DockerfileBase,
        Name::DefaultDockerfileExtendedBase => File::DockerfileExtendedBase,
        Name::DefaultPnpmWorkspaceYaml => File::PnpmWorkspaceYaml,
        Name::DbInterfaces => return db_interfaces(app, admin).await,
        Name::LanguageTypes => return language_types(app, admin).await,
        Name::UtilityClassTypes => return utility_class_types(app, admin).await,
        Name::CommonTypes => return common_types(app, request, admin).await,
        Name::SettingsTypes => return Ok(Bson::Document(settings_types())),
    };
    Ok(Bson::String(read(&app.settings.app_root, file).await))
}

/// `getDBInterfacesOfAMForAdminUser` : every schema of the account, as `db-interfaces.d.ts`. The object is the
/// answer itself, without the envelope of the APIs ([`super::raw`]).
async fn db_interfaces(app: &App, admin: &str) -> Result<Bson, Thrown> {
    Ok(super::raw(Bson::Document(db_interfaces_of(app, &Bson::from(admin)).await?)))
}

/// `{ 'file:///node_modules/@types/db-interfaces.d.ts': file }` of every schema of an account.
pub(crate) async fn db_interfaces_of(app: &App, admin: &Bson) -> Result<Document, Thrown> {
    let schemas = schemas_of(app, admin).await?;
    let file = crate::sites::interfaces::db_interfaces_file(&schemas)?;
    let file = if file.is_empty() { "export namespace db {}".to_owned() } else { file };
    Ok(doc! { format!("{EDITOR_TYPES}db-interfaces.d.ts"): file })
}

/// What the code editors are told besides the files of TypeScript : the tables of the account with their columns,
/// which the statements of a migration script name.
async fn language_types(app: &App, admin: &str) -> Result<Bson, Thrown> {
    let schemas = schemas_of(app, &Bson::from(admin)).await?;
    Ok(Bson::Document(language_types_of(&schemas)))
}

/// The answer of [`language_types`] for the schemas of an account.
fn language_types_of(schemas: &[Document]) -> Document {
    doc! { "tables": super::schema_tables::tables(schemas) }
}

/// The schemas of the tables of an account.
async fn schemas_of(app: &App, admin: &Bson) -> Result<Vec<Document>, Thrown> {
    let filter = cast_filter(Model::Schemas, &doc! { "user": admin.clone() }).map_err(thrown_as_is)?;
    let found = crate::sites::generic::documents(app, Model::Schemas)
        .await
        .find(filter)
        .await
        .map_err(crate::engine::mongo::exception)?;
    futures_util::TryStreamExt::try_collect(found).await.map_err(crate::engine::mongo::exception)
}

/// What the code editors of settings are given where the editors of code are given the declarations of Node.js and
/// of the packages of the account ([`common_types`]) : the declarations of what settings find when the server runs
/// them ([`am_jslib::settings::DECLARATIONS`]). Settings run in no sandbox : they have no package of npm and no
/// module of Node.js but the few the server gives them, so an editor which is given this file, and neither of the
/// others, offers what is there and marks what is not. The same for every account ; the module `types`, the utility
/// classes of the account and its tables are the ones every editor of TypeScript is given.
#[must_use]
pub fn settings_types() -> Document {
    doc! { format!("{EDITOR_TYPES}{SETTINGS_TYPES}"): am_jslib::settings::DECLARATIONS }
}

/// `getUtilityClassTypesForMonacoEditor` : a module per utility class of the account, named by its folder and
/// its name.
async fn utility_class_types(app: &App, admin: &str) -> Result<Bson, Thrown> {
    let filter = cast_filter(Model::UtilityClasses, &doc! { "user": admin })?;
    let classes = app.find(collection::UTILITY_CLASSES, filter).await?;
    let mut types = Document::new();
    for class in classes.iter() {
        // The declarations are for the editors of TypeScript : a class written in another language has none.
        if am_sandbox::Family::of_language(crate::code::language_of(class).as_deref())
            != Some(am_sandbox::Family::JavaScript)
        {
            continue;
        }
        let name = match class.get("name") {
            Some(Bson::String(name)) => name.clone(),
            Some(Bson::Null) => {
                return Err(js_error("TypeError", "Cannot read properties of null (reading 'replace')"));
            }
            None | Some(Bson::Undefined) => {
                return Err(js_error("TypeError", "Cannot read properties of undefined (reading 'replace')"));
            }
            Some(_) => return Err(js_error("TypeError", "utilTemp.name.replace is not a function")),
        };
        let (module, file) = declared_as(class, &name);
        let code = class.get("utilityClassCodeTD").map_or_else(|| "undefined".to_owned(), to_text);
        types.insert(file, format!("declare module '{module}' {{ {code} }}"));
    }
    Ok(Bson::Document(types))
}

/// The module code imports a utility class of TypeScript as (`utils/Tax` : its folder of the panel and its name), and
/// the file of the declarations the code editors are given of it, named by the same folder and the name without its
/// extension (`file:///node_modules/@types/utils/Tax.d.ts`). The IDE of the editors goes from one to the class.
pub(crate) fn declared_as(class: &Document, name: &str) -> (String, String) {
    // `String.prototype.replace` with a text : the first one only.
    let plain = name.replacen(".d.ts", "", 1).replacen(".ts", "", 1);
    let folder =
        class.get("folderPath").filter(|folder| is_truthy(folder)).map_or_else(|| UTILITY_INITIAL.to_owned(), to_text);
    (format!("{folder}{name}"), format!("{EDITOR_TYPES}{folder}{plain}.d.ts"))
}

/// `getCommonTypesFromBE` : the declarations of the packages of the backend every editor gets, then the ones of
/// the packages of the account, read where they are installed : in its sandbox.
async fn common_types(app: &Arc<App>, request: &ApiRequest, admin: &str) -> Result<Bson, Thrown> {
    // The account is read before the work which catches what it throws.
    let filter = cast_filter(Model::Users, &doc! { "_id": admin }).map_err(thrown_as_is)?;
    let user = app.find_one(collection::USERS, filter).await?;
    match account_types(app, request, user.as_deref()).await {
        Ok(types) => Ok(Bson::Document(types)),
        Err(Thrown::NotDone(what)) => Err(Thrown::NotDone(what)),
        // `catch (e)` : what went wrong is the error of the answer.
        Err(thrown) => Err(Thrown::Errors(errors_of(thrown))),
    }
}

/// The declarations for an account (the `try` of `getCommonTypesFromBE`) : the common ones, then the ones of the
/// packages of the environment of JavaScript of the account, read in its sandbox. A custom API with a sandbox of its
/// own (the body names its group, `enableSeparateSandboxForThis`) gets the packages of that group, as its custom APIs
/// say them together, read in a sandbox of the group.
async fn account_types(app: &Arc<App>, request: &ApiRequest, user: Option<&Document>) -> Result<Document, Thrown> {
    let mut types = Document::clone(&*common(&app.settings.app_root).await?);
    let body = match &request.body {
        Bson::Document(body) => Some(body),
        Bson::Null => {
            return Err(js_error(
                "TypeError",
                "Cannot read properties of null (reading 'enableSeparateSandboxForThis')",
            ));
        }
        Bson::Undefined => {
            return Err(js_error(
                "TypeError",
                "Cannot read properties of undefined (reading 'enableSeparateSandboxForThis')",
            ));
        }
        _ => None,
    };
    let Some(user) = user else { return Ok(types) };
    let separate = body.filter(|body| body.get("enableSeparateSandboxForThis").is_some_and(is_truthy));
    // The panel names the group only : its packages are the ones its custom APIs say together.
    let (account, _) =
        crate::sandbox_env::account_of_code(app, user, None, am_sandbox::Family::JavaScript, None, separate).await?;
    let packages = names_of_packages(&account.environment.packages);
    if packages.is_empty() {
        return Ok(types);
    }
    let directories: Vec<Bson> = packages
        .into_iter()
        .map(|name| {
            Bson::Document(
                doc! { "path": name, "extArr": EXTENSIONS.iter().map(|ext| Bson::from(*ext)).collect::<Vec<_>>() },
            )
        })
        .collect();
    let timeout_ms = match app.settings.am.sandbox.sandbox_req_timeout.saturating_mul(1000) {
        0 => 13_000,
        timeout => timeout,
    };
    let reached =
        app.sandboxes.reach(&account).await.map_err(|error| crate::code::could_not_run(&error, timeout_ms))?;
    let asked = reached.there().ask("types", Bson::Document(doc! { "directories": directories }));
    let Ok(told) = tokio::time::timeout(Duration::from_millis(timeout_ms), asked).await else {
        return Err(Thrown::exception("AM_TCP_TIMEOUT"));
    };
    match told {
        Ok(Bson::Document(read)) => types.extend(read),
        Ok(_) => {}
        Err(am_sandbox::Wrong::Exception { message, .. }) => {
            return Err(Thrown::exception(format!("The sandbox could not read the types : {message}")));
        }
        Err(am_sandbox::Wrong::Errors(errors)) => {
            let message = errors.first().map(to_text).unwrap_or_default();
            return Err(Thrown::exception(format!("The sandbox could not read the types : {message}")));
        }
    }
    Ok(types)
}

/// The names of the packages whose declarations are read, a name once, in the order they were first named.
fn names_of_packages(packages: &[am_sandbox::Package]) -> Vec<Bson> {
    let mut seen = std::collections::HashSet::with_capacity(packages.len());
    packages
        .iter()
        .filter(|package| seen.insert(package.name.as_str()))
        .map(|package| Bson::String(package.name.clone()))
        .collect()
}

/// The declarations of the packages every editor gets, read once.
async fn common(app_root: &Path) -> Result<Arc<Document>, Thrown> {
    let mut kept = COMMON.lock().await;
    if let Some(read) = kept.as_ref() {
        return Ok(Arc::clone(read));
    }
    let root = std::path::absolute(app_root).unwrap_or_else(|_| app_root.to_path_buf());
    let root = root.to_string_lossy().into_owned();
    let (read, failed) = tokio::task::spawn_blocking(move || common_of(&root))
        .await
        .unwrap_or_else(|error| (Document::new(), Some(error.to_string())));
    let read = Arc::new(read);
    *kept = Some(Arc::clone(&read));
    match failed {
        Some(message) => Err(Thrown::exception(message)),
        None => Ok(read),
    }
}

/// `addTypesOfDefaultLibrariesInReturnObj` : the folder of the packages is the one of the backend, or the one of
/// the project the backend is installed in. A server without such a folder (installed from a release)
/// gives the declarations built into the program. Gives what was read, and what went wrong.
fn common_of(app_root: &str) -> (Document, Option<String>) {
    let mut read = Document::new();
    let here = join(app_root, "node_modules");
    let above = join(&join(&join(app_root, ".."), ".."), "node_modules");
    let Some(modules) = [here, above].into_iter().find(|folder| Path::new(folder).exists()) else {
        return (Document::clone(&crate::standalone::editor_types()), None);
    };
    for package in COMMON_PACKAGES {
        if let Err(message) = read_package(&join(&modules, package), &mut read) {
            return (read, Some(message));
        }
    }
    if read.is_empty() {
        return (Document::clone(&crate::standalone::editor_types()), None);
    }
    (read, None)
}

/// `getFilesFromDirectoryRecursivelyAndSetNodeModulesProtocol` : the `package.json` of a package, then its
/// declarations, from the folder its `types` (or `typings`) names.
pub(crate) fn read_package(folder: &str, read: &mut Document) -> Result<(), String> {
    let package_json = join(folder, "package.json");
    let mut root = folder.to_owned();
    if let Ok(bytes) = std::fs::read(&package_json) {
        let raw = String::from_utf8_lossy(&bytes).into_owned();
        read.insert(editor_path(&package_json), raw.as_str());
        if let Ok(Bson::Document(package)) = am_value::json::parse(&raw) {
            let entry = package.get("types").filter(|entry| is_truthy(entry)).or_else(|| package.get("typings"));
            // What is no text throws in `path.resolve`, and the whole package is read.
            if let Some(Bson::String(entry)) = entry.filter(|entry| is_truthy(entry)) {
                let resolved = resolve(folder, entry);
                if let Ok(found) = std::fs::metadata(&resolved) {
                    root = if found.is_dir() { resolved } else { dirname(&resolved) };
                }
            }
        }
    }
    read_folder(&root, read)
}

/// `_scanMonaco` : the declarations in a folder and in the folders in it, but the ones never needed.
fn read_folder(folder: &str, read: &mut Document) -> Result<(), String> {
    // A folder which can not be listed is left out.
    let Ok(entries) = std::fs::read_dir(folder) else { return Ok(()) };
    let mut folders = Vec::new();
    for entry in entries.flatten() {
        // The kind of the entry itself : a link is neither a file nor a folder.
        let Ok(kind) = entry.file_type() else { continue };
        let name = entry.file_name().to_string_lossy().into_owned();
        if kind.is_dir() {
            if !SKIPPED_FOLDERS.contains(&name.as_str()) {
                folders.push(join(folder, &name));
            }
        } else if kind.is_file() && name != "package.json" && EXTENSIONS.iter().any(|ext| name.ends_with(ext)) {
            let path = join(folder, &name);
            let bytes = std::fs::read(&path).map_err(|error| node_error(&error, &path))?;
            read.insert(editor_path(&path), String::from_utf8_lossy(&bytes).into_owned());
        }
    }
    for inner in folders {
        read_folder(&inner, read)?;
    }
    Ok(())
}

/// The name of a file for the code editors : `file:///node_modules` and what follows the first `node_modules`
/// of its path (up to the next one).
fn editor_path(path: &str) -> String {
    format!("file:///node_modules{}", path.split("node_modules").nth(1).unwrap_or_default())
}

/// What `fs.readFile` of Node.js rejects with.
fn node_error(error: &std::io::Error, path: &str) -> String {
    let said = match error.kind() {
        std::io::ErrorKind::NotFound => "ENOENT: no such file or directory",
        std::io::ErrorKind::PermissionDenied => "EACCES: permission denied",
        std::io::ErrorKind::IsADirectory => return "EISDIR: illegal operation on a directory, read".to_owned(),
        _ => return error.to_string(),
    };
    format!("{said}, open '{path}'")
}

/// `path.join` of two parts of a path of POSIX.
fn join(base: &str, part: &str) -> String {
    normalize(&format!("{base}/{part}"))
}

/// `path.resolve(folder, entry)` : the entry from the folder, or the entry when it begins at the root.
fn resolve(folder: &str, entry: &str) -> String {
    if entry.starts_with('/') { normalize(entry) } else { join(folder, entry) }
}

/// `path.dirname` of a path of POSIX without a slash at its end.
fn dirname(path: &str) -> String {
    match path.rfind('/') {
        Some(0) => "/".to_owned(),
        Some(at) => path[..at].to_owned(),
        None => ".".to_owned(),
    }
}

/// `path.normalize` of POSIX, without the slash at the end : `.` and empty parts go, `..` takes the part
/// before it away.
fn normalize(path: &str) -> String {
    let absolute = path.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|last| *last != "..") {
                    parts.pop();
                } else if !absolute {
                    parts.push("..");
                }
            }
            part => parts.push(part),
        }
    }
    let joined = parts.join("/");
    match (absolute, joined.is_empty()) {
        (true, _) => format!("/{joined}"),
        (false, true) => ".".to_owned(),
        (false, false) => joined,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_editors_are_told_the_tables_of_the_account_with_their_columns() {
        let schemas = [doc! {
            "instanceName": "mysql_8", "databaseName": "inventory", "collectionName": "orders",
            "properties": { "id": { "__type": "number", "isPrimaryKey": true }, "amount": "number" },
        }];
        let answer = language_types_of(&schemas);
        // The editors read the answer by its one key : the tables.
        assert_eq!(answer.keys().collect::<Vec<_>>(), ["tables"]);
        assert_eq!(
            answer.get_document("tables").ok(),
            Some(&doc! { "mysql_8": { "inventory": { "orders": {
                "id": { "type": "number", "primary": true },
                "amount": { "type": "number" },
            } } } })
        );
        assert!(!Name::LanguageTypes.is_public());
        assert!(Name::LanguageTypes.compresses());
    }

    #[test]
    fn paths_are_made_as_the_path_module_of_node_makes_them() {
        assert_eq!(join("/a/b/c", ".."), "/a/b");
        assert_eq!(join(&join(&join("/a/b/c", ".."), ".."), "node_modules"), "/a/node_modules");
        assert_eq!(join("/", ".."), "/");
        assert_eq!(join("/a/node_modules", "@types/node"), "/a/node_modules/@types/node");
        assert_eq!(resolve("/a/node_modules/ajv", "./dist/ajv.d.ts"), "/a/node_modules/ajv/dist/ajv.d.ts");
        assert_eq!(resolve("/a/node_modules/ajv", "/x/y/"), "/x/y");
        assert_eq!(resolve("/a/node_modules/ajv", "../b/index.d.ts"), "/a/node_modules/b/index.d.ts");
        assert_eq!(dirname("/a/node_modules/ajv/dist/ajv.d.ts"), "/a/node_modules/ajv/dist");
        assert_eq!(dirname("/x"), "/");
        assert_eq!(normalize("a/../.."), "..");
    }

    #[test]
    fn a_file_is_named_by_what_follows_the_first_node_modules() {
        assert_eq!(editor_path("/p/node_modules/ajv/dist/ajv.d.ts"), "file:///node_modules/ajv/dist/ajv.d.ts");
        // A package in the packages of another one : the part between the first two.
        assert_eq!(editor_path("/p/node_modules/am/node_modules/ajv/x.d.ts"), "file:///node_modules/am/");
        assert_eq!(editor_path("/p/elsewhere/x.d.ts"), "file:///node_modules");
    }

    #[test]
    fn the_editors_of_settings_are_given_what_settings_find_and_no_package() {
        let files = settings_types();
        // One file, where the editors look for declarations.
        assert_eq!(files.keys().collect::<Vec<_>>(), ["file:///node_modules/@types/api-maker-settings/index.d.ts"]);
        let declared =
            files.get_str("file:///node_modules/@types/api-maker-settings/index.d.ts").expect("the declarations");
        assert_eq!(declared, am_jslib::settings::DECLARATIONS);
        // The modules settings have, with and without `node:`, and no other one of Node.js.
        let modules: Vec<&str> = declared
            .lines()
            .filter_map(|line| line.strip_prefix("declare module '"))
            .filter_map(|rest| rest.split('\'').next())
            .collect();
        assert_eq!(modules, ["buffer", "node:buffer", "crypto", "node:crypto", "util", "node:util"]);
        // `types` and the utility classes are declared by the pages which know them : declared twice, a module
        // would be the two together.
        assert!(!modules.contains(&"types") && !declared.contains("declare module 'utils/"));
        // What code in a sandbox has, and settings have not, is not declared : the editors are given none of the
        // declarations of Node.js (`@types/node`), which this page stands in for.
        for none in [
            "declare module 'fs'",
            "declare module 'path'",
            "declare module 'http'",
            "declare namespace NodeJS",
            "readFileSync",
            "fetch(",
            "declare var",
            "declare class URL",
        ] {
            assert!(!declared.contains(none), "`{none}` is declared for the editors of settings");
        }
        assert!(!COMMON_PACKAGES.iter().any(|package| declared.contains(package)));
        // Every page of declarations of an account needs its token, and is answered compressed : this one too.
        assert!(!Name::SettingsTypes.is_public() && Name::SettingsTypes.compresses() && Name::SettingsTypes.catches());
    }

    #[test]
    fn a_package_is_read_from_the_folder_its_types_name() {
        let root = std::env::temp_dir().join(format!("am-types-{}", std::process::id()));
        let package = root.join("node_modules").join("pkg");
        std::fs::create_dir_all(package.join("dist").join("inner")).unwrap();
        std::fs::create_dir_all(package.join("dist").join("test")).unwrap();
        std::fs::create_dir_all(package.join("src")).unwrap();
        std::fs::write(package.join("package.json"), r#"{"name":"pkg","types":"./dist/index.d.ts"}"#).unwrap();
        std::fs::write(package.join("dist").join("index.d.ts"), "export {}").unwrap();
        std::fs::write(package.join("dist").join("index.js"), "x").unwrap();
        std::fs::write(package.join("dist").join("inner").join("more.d.ts"), "export {}").unwrap();
        std::fs::write(package.join("dist").join("inner").join("package.json"), "{}").unwrap();
        std::fs::write(package.join("dist").join("inner").join("x.package.json"), "{}").unwrap();
        std::fs::write(package.join("dist").join("test").join("left.d.ts"), "export {}").unwrap();
        std::fs::write(package.join("src").join("outside.d.ts"), "export {}").unwrap();
        let mut read = Document::new();
        let folder = std::path::absolute(&package).unwrap().to_string_lossy().into_owned();
        read_package(&folder, &mut read).unwrap();
        let mut names: Vec<&str> = read.keys().map(String::as_str).collect();
        names.sort_unstable();
        assert_eq!(
            names,
            [
                "file:///node_modules/pkg/dist/index.d.ts",
                "file:///node_modules/pkg/dist/inner/more.d.ts",
                "file:///node_modules/pkg/dist/inner/x.package.json",
                "file:///node_modules/pkg/package.json",
            ]
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}
