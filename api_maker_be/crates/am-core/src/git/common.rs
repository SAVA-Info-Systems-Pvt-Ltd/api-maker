//! The files of the repository which are no item (`GitUtilsHelper.writeDBInterfaces`, `writeEditorConfigFileIfNotExists`,
//! `writeGitIgnoreIfNotExists`, `writeTSConfigIfNotExists`, `writePackageJsonIfNotExists`, `writeLocalClientAlways`,
//! `writeLocalClientSampleConfigFile`, `writeAutoIncrements`, `writeAMTypes`), `AGENTS.md`, and the skills for AI
//! agents.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use bson::{Bson, Document, doc};
use parking_lot::Mutex;

use am_value::js::value::to_text;

use super::kinds::{self, REPO, SRC, SyncType};
use super::memfs::join;
use super::write::{Writer, status_of_kind};
use crate::app::collection;
use crate::error::Thrown;
use crate::sites::models::Model;

/// `.editorconfig` of a repository which has none.
const EDITOR_CONFIG: &str = "# Editor configuration, see https://editorconfig.org
root = true

[*]
charset = utf-8
indent_style = space
indent_size = 4
insert_final_newline = false
trim_trailing_whitespace = true";

/// `.gitignore` of a repository which has none.
const GIT_IGNORE: &str = ".idea
.vscode
.local-client
local-client.config.js
node_modules
coverage
";

/// The local client last bundled : its entry, when the entry was changed, and the bundle.
static LOCAL_CLIENT: Mutex<Option<(PathBuf, Option<SystemTime>, String)>> = Mutex::new(None);

/// What Node.js throws for a file it can not read.
fn not_read(path: &Path, error: &std::io::Error) -> Thrown {
    let message = match error.kind() {
        std::io::ErrorKind::NotFound => format!("ENOENT: no such file or directory, open '{}'", path.display()),
        _ => format!("{error}, open '{}'", path.display()),
    };
    Thrown::exception(message)
}

impl Writer<'_> {
    /// `writeDBInterfaces` : `src/types/db-interfaces.d.ts`, the declarations of the tables of the administrator.
    pub(crate) async fn write_db_interfaces(&mut self) -> Result<(), Thrown> {
        let admin = self.admin.get("_id").cloned().unwrap_or(Bson::Undefined);
        let files = crate::sites::types::db_interfaces_of(self.app, &admin).await?;
        let file = files.values().next().map(to_text).unwrap_or_default();
        self.fs.mkdir_all(&join(&[REPO, SRC, kinds::TYPES]));
        self.write_and_add(
            status_of_kind(SyncType::DbInterfaces),
            &join(&[SRC, kinds::TYPES, kinds::DB_INTERFACES_FILE]),
            file,
        );
        Ok(())
    }

    /// `writeEditorConfigFileIfNotExists`
    pub(crate) fn write_editor_config(&mut self) {
        let name = SyncType::EditorConfigFile.name();
        if !self.fs.exists(&join(&[REPO, name])) {
            self.write_and_add(status_of_kind(SyncType::EditorConfigFile), name, EDITOR_CONFIG);
        }
    }

    /// `writeGitIgnoreIfNotExists` : the one of a new repository, or the lines API Maker needs added to the one
    /// the repository has.
    pub(crate) fn write_git_ignore(&mut self) {
        let name = SyncType::GitIgnoreFile.name();
        let Some(mut content) = self.fs.read_text(&join(&[REPO, name])) else {
            self.write_and_add(status_of_kind(SyncType::GitIgnoreFile), name, GIT_IGNORE);
            return;
        };
        let mut write = false;
        if !content.contains("local-client.config.js") {
            content = format!("{}\nlocal-client.config.js", trim_js(&content));
            write = true;
        }
        if !content.contains(".idea") {
            content = format!("{}\n.idea", trim_js(&content));
            write = true;
        }
        // What the tests and the local client leave in the folder is not part of the project.
        for (known, line) in [("coverage", "coverage"), (".local-client", ".local-client")] {
            let has = content.split('\n').map(|row| row.strip_suffix('\r').unwrap_or(row)).any(|row| {
                let row = trim_js(row);
                let row = row.strip_prefix('/').unwrap_or(row);
                row.strip_suffix('/').unwrap_or(row) == known
            });
            if !has {
                content = format!("{}\n{line}", trim_js(&content));
                write = true;
            }
        }
        if write {
            self.write_and_add(status_of_kind(SyncType::GitIgnoreFile), name, content);
        }
    }

    /// `writeTSConfigIfNotExists` : `tsconfig.json`, with a path for every active utility class of the installation
    /// (each of its versions too).
    pub(crate) async fn write_ts_config(&mut self) -> Result<(), Thrown> {
        let mut paths: Document = Document::new();
        // The paths are from the folder of `tsconfig.json` : TypeScript 6 refuses `baseUrl`.
        let mut star = vec!["./node_modules/*".to_owned(), "./am-types/*".to_owned()];
        let users = self.app.find(collection::USERS, doc! { "active": true }).await?;
        if !users.is_empty() {
            star.push("./src/types/*".to_owned());
        }
        paths.insert("*", unique(star));
        let filter = crate::sites::generic::cast_filter(Model::UtilityClasses, &doc! { "active": true })?;
        let classes = self.app.find(Model::UtilityClasses.spec().collection, filter).await?;
        for class in classes.iter() {
            // The paths of TypeScript are for the classes written in it : a class of another language is found by the
            // file of the project of its language (`pyproject.toml`, `composer.json`, `am/rust/project.rs`).
            if am_sandbox::Family::of_language(crate::code::language_of(class).as_deref())
                != Some(am_sandbox::Family::JavaScript)
            {
                continue;
            }
            let class = super::write::lean_document(Document::clone(class));
            let name = class.get("name").map_or_else(|| "undefined".to_owned(), to_text);
            let key = format!("{}{name}", class.get("folderPath").map_or_else(|| "undefined".to_owned(), to_text));
            let mut list: Vec<String> = match paths.get(&key) {
                Some(Bson::Array(items)) => items.iter().map(to_text).collect(),
                _ => Vec::new(),
            };
            let folder = kinds::folder_name(&super::write::utility_class_folder_of(&class)?);
            let utility = SyncType::UtilityClasses.folder();
            list.push(format!("./src/{utility}/{folder}/{}.ts", kinds::folder_name(&name)));
            let versions = match class.get("versions") {
                Some(Bson::Array(versions)) => versions.clone(),
                Some(Bson::Null) | None | Some(Bson::Undefined) => {
                    return Err(crate::sites::hooks::common::js_error(
                        "TypeError",
                        "utilityClass.versions is not iterable",
                    ));
                }
                Some(_) => {
                    return Err(crate::sites::hooks::common::js_error(
                        "TypeError",
                        "utilityClass.versions is not iterable",
                    ));
                }
            };
            for version in &versions {
                let number = version
                    .as_document()
                    .and_then(|version| version.get("version"))
                    .map_or_else(|| "undefined".to_owned(), to_text);
                list.push(format!("./src/{utility}/{folder}/versions/{number}/{name}.ts"));
            }
            paths.insert(key, unique(list));
        }
        let paths = crate::sorting::sorted(&Bson::Document(paths), None);
        // What an editor (VS Code, WebStorm) checks the code with : as the editor of the admin panel does (modules
        // found as Node.js finds them, not strict), in a form TypeScript 5.4 to 6 takes. TypeScript 6 refuses the
        // resolution `Node` and `baseUrl`, is strict and reads no declarations of `@types` unless told : `types`
        // names the ones of Node.js (`module`, `require`, `process`), which `package.json` lists.
        let mut config = doc! {
            "compilerOptions": {
                "target": "ES2020",
                "module": "Preserve",
                "lib": ["ES2021", "DOM"],
                "rootDir": "./",
                "moduleResolution": "Bundler",
                "paths": paths,
                "types": ["node"],
                "strict": false,
                "pretty": true,
                "skipLibCheck": true,
                "preserveSymlinks": true,
            },
        };
        // The folder of each SSR website is a project of its own (its `tsconfig.json` takes JSX) : this one leaves
        // them to theirs.
        let account = self.admin.get("_id").or_else(|| self.user.get("_id")).and_then(|id| match id {
            Bson::ObjectId(id) => Some(*id),
            Bson::String(text) => bson::oid::ObjectId::parse_str(text).ok(),
            _ => None,
        });
        if let Some(account) = account
            && !crate::ssr::store::websites_of(self.app, account).await?.is_empty()
        {
            config.insert(
                "exclude",
                vec!["node_modules".to_owned(), format!("{}/{}", kinds::SRC, crate::ssr::git::FOLDER)],
            );
        }
        let text = am_value::json::to_string_pretty(&Bson::Document(config), 4);
        self.write_and_add(status_of_kind(SyncType::TsConfig), SyncType::TsConfig.name(), text);
        Ok(())
    }

    /// `writePackageJsonIfNotExists` : `package.json` with every package of JavaScript of every administrator (and of
    /// the user), each at its highest version : the packages of the environment of JavaScript of each, or the list of
    /// api_maker_be (`dependencies.nodeJS`) of an account which has no such environment yet.
    pub(crate) async fn write_package_json(&mut self) -> Result<(), Thrown> {
        let user_id = self.user.get("_id").cloned().unwrap_or(Bson::Undefined);
        let filter = crate::sites::users::cast_filter(
            collection::USERS,
            &doc! { "$or": [{ "active": true, "userType": "ADMIN" }, { "_id": user_id }] },
        )?;
        let users = self.app.find(collection::USERS, filter).await?;
        let mut all: Vec<Document> = Vec::new();
        for user in users.iter() {
            let id = user.get("_id").cloned().unwrap_or(Bson::Undefined);
            let settings = crate::sites::users::settings_of(self.app, id).await?;
            let account = doc! { "settings": settings };
            let packages =
                crate::sandbox_env::environment_of_family(self.app, &account, am_sandbox::Family::JavaScript)
                    .map(|environment| environment.packages)
                    .unwrap_or_default();
            all.extend(packages.into_iter().map(|package| {
                // A package without a version is whatever is current : `*` for npm.
                let version = if package.version.is_empty() { ANY_VERSION.to_owned() } else { package.version };
                doc! { "name": package.name, "version": version }
            }));
        }
        // `_.groupBy(all, 'name')` : the groups in the order of their first package, as the keys of an object.
        let mut groups: Vec<(String, Vec<Document>)> = Vec::new();
        let mut group_of_name: HashMap<String, usize> = HashMap::new();
        for package in all {
            let name = package.get("name").map_or_else(|| "undefined".to_owned(), to_text);
            match group_of_name.get(&name) {
                Some(&at) => groups[at].1.push(package),
                None => {
                    group_of_name.insert(name.clone(), groups.len());
                    groups.push((name, vec![package]));
                }
            }
        }
        let mut dependencies = Document::new();
        for (name, mut packages) in order_like_object_keys(groups) {
            // A version which is named wins over "whatever is current", which can not be compared.
            if packages.iter().any(|package| package.get_str("version").ok() != Some(ANY_VERSION)) {
                packages.retain(|package| package.get_str("version").ok() != Some(ANY_VERSION));
            }
            sort_by_version(&mut packages)?;
            let version =
                packages.first().and_then(|package| package.get("version")).cloned().unwrap_or(Bson::Undefined);
            dependencies.insert(name, version);
        }
        let dependencies = crate::sorting::sorted(&Bson::Document(dependencies), None);
        // The declarations of Node.js the editors read (`types` of `tsconfig.json`) : `npm install` brings them.
        let mut package = doc! {
            "name": "am-migration",
            "___gitFramework": "1.0.0",
            // `npm run check` : the types of the whole project, without the server. The compiler is one of the packages
            // below : `npx tsc` in a project without it installs another package of that name.
            "scripts": {
                "start": "node localClient.js",
                "test": "node localClient.js test",
                "security": "node localClient.js security",
                "check": "tsc --noEmit -p tsconfig.json",
            },
            "dependencies": dependencies,
        };
        let mut tools = Document::new();
        for (name, version) in [NODE_TYPES, TYPESCRIPT] {
            // An account which has the package for its code has one version of it.
            if !package.get_document("dependencies").is_ok_and(|packages| packages.contains_key(name)) {
                tools.insert(name, version);
            }
        }
        package.insert("devDependencies", tools);
        let text = am_value::json::to_string_pretty(&Bson::Document(package), 4);
        self.write_and_add(status_of_kind(SyncType::PackageJson), SyncType::PackageJson.name(), text);
        Ok(())
    }

    /// `writeLocalClientAlways` : `localClient.js`, the local client which works with this version of API Maker.
    pub(crate) async fn write_local_client(&mut self) -> Result<(), Thrown> {
        let content = crate::standalone::local_client(&self.app.settings.app_root).await?;
        self.write_and_add(status_of_kind(SyncType::LocalClient), SyncType::LocalClient.name(), content);
        Ok(())
    }

    /// `writeLocalClientSampleConfigFile` : `local-client-sample.config.js`.
    pub(crate) async fn write_local_client_sample(&mut self) -> Result<(), Thrown> {
        let content = crate::standalone::local_client_sample(&self.app.settings.app_root).await;
        let name = SyncType::LocalClientConfigSample.name();
        self.write_and_add(status_of_kind(SyncType::LocalClientConfigSample), name, content);
        Ok(())
    }

    /// `writeAutoIncrements` : the counters of the auto increment fields of the administrator, for the
    /// administrator only, by their instance, database, table and field.
    ///
    /// The Node.js backend sorts the keys after their values were read, so a counter can stand next to the key of
    /// another one; here every key keeps its own value.
    pub(crate) async fn write_auto_increments(&mut self) -> Result<(), Thrown> {
        let user_id = self.user.get("_id").map(to_text);
        let admin_id = self.admin.get("_id").map(to_text);
        if user_id != admin_id {
            return Ok(());
        }
        let api_path = self.admin.get("apiPath").map_or_else(|| "undefined".to_owned(), to_text);
        let branch = self.admin.get("gitBranch").map_or_else(|| "undefined".to_owned(), to_text);
        let prefix = format!("AM:important:auto-increment:{api_path}");
        let keys = crate::kv::listed(self.app, &format!("{prefix}*")).await;
        let values = crate::kv::values(self.app, &keys).await;
        let mut pairs: Vec<(String, Option<String>)> =
            keys.into_iter().zip(values.into_iter().chain(std::iter::repeat(None))).collect();
        pairs.sort_by(|left, right| left.0.encode_utf16().cmp(right.0.encode_utf16()));
        let admin = self.admin.get("_id").cloned().unwrap_or(Bson::Undefined);
        let filter = crate::sites::generic::cast_filter(Model::Instances, &doc! { "user": admin })?;
        let instances = self.app.find(collection::INSTANCES, filter).await?;
        let mut counters = Document::new();
        for (key, value) in pairs {
            let mut key = key.replacen(&format!("{prefix}:"), "", 1);
            for instance in instances.iter() {
                let id = instance
                    .get("_id")
                    .map(|id| to_text(&super::write::lean(id.clone())))
                    .unwrap_or_else(|| "undefined".to_owned());
                let name = instance.get("name").map_or_else(|| "undefined".to_owned(), to_text);
                key = key.replacen(&id, &name, 1);
            }
            counters.insert(key.replace(':', " 👉 "), value.map_or(Bson::Null, Bson::String));
        }
        if counters.is_empty() {
            return Ok(());
        }
        let file = format!("{}_{branch}.yml", kinds::AUTO_INCREMENTS_PREFIX);
        let path = join(&[SRC, SyncType::AutoIncrements.folder(), &file]);
        self.write_and_add(
            status_of_kind(SyncType::AutoIncrements),
            &path,
            super::write::yaml_of(Bson::Document(counters)),
        );
        Ok(())
    }

    /// `writeAMTypes` : `am-types/types.ts`, the declarations of API Maker. They are the ones this program carries,
    /// whatever the folder it runs in holds.
    pub(crate) fn write_am_types(&mut self) {
        self.fs.mkdir_all(&join(&[REPO, kinds::AM_TYPES]));
        let path = join(&[kinds::AM_TYPES, kinds::TYPES_TS]);
        self.write_and_add(status_of_kind(SyncType::AmTypes), &path, crate::standalone::TYPES_TS.text().into_owned());
    }

    /// `AGENTS.md` : the guide for AI agents of this version of API Maker, in its block of the file
    /// ([`super::agents_md`]). What the account wrote around the block stays. A file which is that already is not
    /// written.
    pub(crate) fn write_agents_md(&mut self) {
        let name = SyncType::AgentsMd.name();
        let current = self.fs.read_text(&join(&[REPO, name]));
        if let Some(text) = super::agents_md::merged(current.as_deref()) {
            self.write_and_add(status_of_kind(SyncType::AgentsMd), name, text);
        }
    }

    /// The skills for AI agents of this version of the server ([`crate::skills`]) in one of their two folders of the
    /// repository (`.agents/skills`, `.claude/skills`) :
    ///
    /// - a skill of the server is written where its folder is missing or is the server's (its `SKILL.md` says
    ///   `written-by: server`) : a file whose text is the one of today is not written again, a file this version does
    ///   not have is deleted ;
    /// - a folder of the server which names a skill this version does not have is deleted ;
    /// - every other folder is the team's own : nothing is written into it, moved or deleted, even when it has the
    ///   name of a skill of the server.
    pub(crate) fn write_skills(&mut self, kind: SyncType) {
        let root = kind.folder();
        let base = join(&[REPO, root]);
        let is_the_servers = |fs: &super::memfs::MemFs, folder: &str| {
            fs.read_text(&join(&[folder, crate::skills::SKILL_MD]))
                .is_some_and(|text| crate::skills::is_the_servers(&text))
        };
        for name in crate::skills::NAMES {
            let folder = join(&[&base, name]);
            if self.fs.exists(&folder) && !is_the_servers(&self.fs, &folder) {
                continue;
            }
            let today: std::collections::BTreeMap<&str, &str> = crate::skills::files_of(name).collect();
            let inside_folder = format!("{folder}/");
            let gone: Vec<String> = self
                .fs
                .files_under(&folder)
                .filter(|(path, _)| path.strip_prefix(&inside_folder).is_none_or(|inside| !today.contains_key(inside)))
                .map(|(path, _)| path.clone())
                .collect();
            for path in gone {
                self.remove_and_note(kind, &path);
            }
            for (inside, text) in today {
                let path = join(&[root, name, inside]);
                if self.fs.read(&join(&[REPO, &path])) != Some(text.as_bytes()) {
                    self.write_and_add(status_of_kind(kind), &path, text);
                }
            }
        }
        for entry in self.fs.read_dir(&base) {
            let folder = join(&[&base, &entry.name]);
            if entry.is_folder
                && !crate::skills::NAMES.contains(&entry.name.as_str())
                && is_the_servers(&self.fs, &folder)
            {
                let gone: Vec<String> = self.fs.files_under(&folder).map(|(path, _)| path.clone()).collect();
                for path in gone {
                    self.remove_and_note(kind, &path);
                }
                self.fs.remove_all(&folder);
            }
        }
    }

    /// A file of the repository the server takes away (its whole path) : gone from the tree, and noted under its
    /// part, so that the Git page lists the deletion under that part.
    fn remove_and_note(&mut self, kind: SyncType, path: &str) {
        let mut status = doc! { "filePath": path };
        status.extend(status_of_kind(kind));
        self.status.insert(path.to_owned(), status);
        self.fs.remove_all(path);
    }
}

/// The declarations of Node.js for the editors, at the version of Node.js the sandboxes run by default.
const NODE_TYPES: (&str, &str) = ("@types/node", "^22.0.0");

/// The compiler of `npm run check`, at the version `tsconfig.json` is written for.
const TYPESCRIPT: (&str, &str) = ("typescript", "^6.0.0");

/// The version of a package which names none, in `package.json`.
const ANY_VERSION: &str = "*";

/// `String.prototype.trim`.
fn trim_js(text: &str) -> &str {
    text.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
}

/// `[...new Set(list)]`
fn unique(list: Vec<String>) -> Vec<String> {
    let mut seen: crate::FastSet<String> = crate::FastSet::default();
    list.into_iter().filter(|item| seen.insert(item.clone())).collect()
}

/// The groups as the keys of an object list them : the keys which are positions of an array first, in their
/// order.
fn order_like_object_keys<T>(groups: Vec<(String, T)>) -> Vec<(String, T)> {
    let (mut indexed, others): (Vec<_>, Vec<_>) =
        groups.into_iter().partition(|(key, _)| am_value::json::array_index(key).is_some());
    indexed.sort_by_key(|(key, _)| am_value::json::array_index(key));
    indexed.into_iter().chain(others).collect()
}

/// The packages of one name, the highest version first (the sort of `writePackageJsonIfNotExists` with
/// `compare-versions` 3.6) : a version of an address goes after the one it is compared with.
///
/// # Errors
///
/// What `compare-versions` throws for a version which is no semantic version.
fn sort_by_version(packages: &mut [Document]) -> Result<(), Thrown> {
    let version = |package: &Document| package.get("version").cloned().unwrap_or(Bson::Undefined);
    let compare = |a: &Document, b: &Document| -> Result<i32, Thrown> {
        let (left, right) = (version(a), version(b));
        let is_address = |value: &Bson| matches!(value, Bson::String(text) if text.starts_with("http"));
        if is_address(&left) || is_address(&right) {
            return Ok(1);
        }
        // `compare(a, b, '<')` is true when a is lower : the higher goes first.
        Ok(match crate::sites::packages::compare_versions(&left, &right)? {
            -1 => 1,
            0 => 0,
            _ => -1,
        })
    };
    v8_sort(packages, compare)
}

/// `Array.prototype.sort` of V8 with a function which may throw : the run at the start, then a binary insertion
/// of the rest (the whole sort for fewer than 64 items; longer lists sort the same with a function which keeps
/// its word).
fn v8_sort<T: Clone>(items: &mut [T], compare: impl Fn(&T, &T) -> Result<i32, Thrown>) -> Result<(), Thrown> {
    let length = items.len();
    if length < 2 {
        return Ok(());
    }
    // `CountAndMakeRun`
    let mut run = 2;
    let descending = compare(&items[1], &items[0])? < 0;
    let mut previous = 1;
    for index in 2..length {
        let order = compare(&items[index], &items[previous])?;
        if (descending && order >= 0) || (!descending && order < 0) {
            break;
        }
        previous = index;
        run += 1;
    }
    if descending {
        items[..run].reverse();
    }
    // `BinaryInsertionSort`
    for start in run..length {
        let pivot = items[start].clone();
        let (mut left, mut right) = (0, start);
        while left < right {
            let middle = left + ((right - left) >> 1);
            if compare(&pivot, &items[middle])? < 0 {
                right = middle;
            } else {
                left = middle + 1;
            }
        }
        items[left..=start].rotate_right(1);
    }
    Ok(())
}

/// `bundleLocalClient` : the local client as one file, the modules it requires by a relative path put into it.
/// A built local client (`local-client.js` without such requires) is as it is. The last bundle is kept until its
/// entry changes.
pub(crate) async fn bundled(entry: &Path) -> Result<String, Thrown> {
    let changed = tokio::fs::metadata(entry).await.ok().and_then(|meta| meta.modified().ok());
    // Looked at and let go before anything is waited for.
    let kept = match LOCAL_CLIENT.lock().as_ref() {
        Some((path, when, bundle)) if path == entry && *when == changed && changed.is_some() => Some(bundle.clone()),
        _ => None,
    };
    if let Some(bundle) = kept {
        return Ok(bundle);
    }
    let entry_owned = entry.to_path_buf();
    // Its TypeScript is compiled by the program `am_tools`, asked from the thread which reads the files.
    let runtime = tokio::runtime::Handle::current();
    let bundle = tokio::task::spawn_blocking(move || bundle_of(&entry_owned, &runtime))
        .await
        .map_err(|error| Thrown::exception(error.to_string()))??;
    *LOCAL_CLIENT.lock() = Some((entry.to_path_buf(), changed, bundle.clone()));
    Ok(bundle)
}

/// The relative requires of a module : `require('./x')`, `require("../y")`.
fn relative_requires(code: &str) -> Vec<(std::ops::Range<usize>, String)> {
    static PATTERN: std::sync::LazyLock<Option<regress::Regex>> =
        std::sync::LazyLock::new(|| regress::Regex::new(r#"\brequire\((["'])(\.{1,2}\/[^"']+)\1\)"#).ok());
    let Some(pattern) = PATTERN.as_ref() else { return Vec::new() };
    pattern
        .find_iter(code)
        .filter_map(|found| found.group(2).map(|request| (found.range(), code[request].to_owned())))
        .collect()
}

fn bundle_of(entry: &Path, runtime: &tokio::runtime::Handle) -> Result<String, Thrown> {
    let extension = entry.extension().map(|extension| format!(".{}", extension.to_string_lossy())).unwrap_or_default();
    let mut ids: crate::FastMap<PathBuf, usize> = crate::FastMap::default();
    let mut codes: Vec<String> = Vec::new();
    add_module(entry, &extension, &mut ids, &mut codes, runtime)?;
    if codes.len() == 1 {
        return Ok(codes.remove(0));
    }
    let mut lines = vec!["'use strict';".to_owned(), "const __lcModules = [".to_owned()];
    lines.extend(codes.iter().map(|code| format!("function (module, exports) {{\n{code}\n}},")));
    lines.extend(
        [
            "];",
            "const __lcCache = [];",
            "function __lcRequire(id) {",
            "    if (!__lcCache[id]) {",
            "        // The entry runs as the real module of the file, so \"require.main === module\" holds in it (see the end of local-client.ts).",
            "        __lcCache[id] = id === 0 ? module : { exports: {} };",
            "        __lcModules[id].call(__lcCache[id].exports, __lcCache[id], __lcCache[id].exports);",
            "    }",
            "    return __lcCache[id].exports;",
            "}",
            "module.exports = __lcRequire(0);",
            "",
        ]
        .map(str::to_owned),
    );
    Ok(lines.join("\n"))
}

/// `addModule` : the id of a module, its code read (and compiled from TypeScript), its relative requires turned
/// into `__lcRequire(<id>)`.
fn add_module(
    path: &Path,
    extension: &str,
    ids: &mut crate::FastMap<PathBuf, usize>,
    codes: &mut Vec<String>,
    runtime: &tokio::runtime::Handle,
) -> Result<usize, Thrown> {
    if let Some(id) = ids.get(path) {
        return Ok(*id);
    }
    let id = codes.len();
    ids.insert(path.to_path_buf(), id);
    codes.push(String::new());
    let bytes = std::fs::read(path).map_err(|error| not_read(path, &error))?;
    let mut code = String::from_utf8_lossy(&bytes).into_owned();
    if extension == ".ts" {
        code = match runtime.block_on(crate::tools::tools().compile(&code)) {
            Ok(Ok(made)) => made.code,
            Ok(Err(refused)) => return Err(Thrown::exception(refused)),
            Err(unavailable) => {
                return Err(crate::tools::unavailable("The local client could not be compiled", &unavailable));
            }
        };
    }
    let requires = relative_requires(&code);
    let mut by_request: crate::FastMap<&str, usize> = crate::FastMap::default();
    for (_, request) in &requires {
        if by_request.contains_key(request.as_str()) {
            continue;
        }
        let resolved = resolve_module(path, request, extension)?;
        let required = add_module(&resolved, extension, ids, codes, runtime)?;
        by_request.insert(request, required);
    }
    let mut out = String::with_capacity(code.len());
    let mut at = 0;
    for (range, request) in &requires {
        out.push_str(&code[at..range.start]);
        let required = by_request.get(request.as_str()).copied().unwrap_or(0);
        out.push_str(&format!("__lcRequire({required})"));
        at = range.end;
    }
    out.push_str(&code[at..]);
    codes[id] = out;
    Ok(id)
}

/// `resolveModule` : `<request>.<extension>`, or `<request>/index.<extension>`.
fn resolve_module(from: &Path, request: &str, extension: &str) -> Result<PathBuf, Thrown> {
    let folder = from.parent().unwrap_or_else(|| Path::new("/"));
    let base = folder.join(request);
    let base = normalized(&base);
    let base = base.to_string_lossy();
    let base = base.strip_suffix(".js").unwrap_or(&base).to_owned();
    let candidates = [PathBuf::from(format!("{base}{extension}")), Path::new(&base).join(format!("index{extension}"))];
    candidates
        .into_iter()
        .find(|candidate| candidate.exists())
        .ok_or_else(|| Thrown::exception(format!("Local client : cannot resolve '{request}' from {}", from.display())))
}

/// `path.resolve` of a path made of a folder and a request : `.` and `..` resolved.
fn normalized(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packages_are_sorted_highest_first() {
        let mut packages: Vec<Document> =
            ["1.0.0", "3.1.0", "2.0.0"].iter().map(|version| doc! { "name": "x", "version": *version }).collect();
        sort_by_version(&mut packages).expect("sorted");
        let versions: Vec<&str> =
            packages.iter().map(|package| package.get_str("version").unwrap_or_default()).collect();
        assert_eq!(versions, ["3.1.0", "2.0.0", "1.0.0"]);
    }

    #[test]
    fn relative_requires_are_found() {
        let found = relative_requires("const a = require('./a'); const b = require(\"../b/c.js\"); require('fs');");
        let requests: Vec<&str> = found.iter().map(|(_, request)| request.as_str()).collect();
        assert_eq!(requests, ["./a", "../b/c.js"]);
    }
}
