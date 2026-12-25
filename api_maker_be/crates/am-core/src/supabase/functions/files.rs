//! The files a function is given in its sandbox : what it reads on the machine of the engine, and nothing else of it.
//!
//! - its own folder, and what the functions share beside it : the folders which begin with `_` (`_shared`), the files of
//!   the folder of the functions itself ;
//! - the files and folders `static_files` names, its `deno.json` or import map, its lock file ;
//! - the files its modules import from elsewhere : another function, `../../../packages/shared/mod.ts` of a repository with
//!   several packages. They are followed from one to the next, as the Supabase CLI does when it sends a function to
//!   supabase.com.
//!
//! They keep their places to each other, below one folder of the sandbox ([`Shipment::root`] : the deepest folder which
//! holds all of them, the app's own unless a module is above it). The `.env` files stay here : a function reads its
//! variables from its environment, as on Supabase.
//!
//! On the machine of the engine a function finds its files where they are : only what it imports from elsewhere is looked
//! for ([`looked_at`]), so that a change of it starts the function again.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use serde_json::{Map, Value};

use super::Code;

/// The folders below the one of the functions which hold nothing a function reads.
const SKIPPED: [&str; 4] = ["node_modules", ".git", ".run", ".branches"];
/// The most files, and the most bytes, a function is given : more is a mistake (a folder of data beside the code).
const MOST_FILES: usize = 20_000;
const MOST_BYTES: u64 = 512 << 20;
/// How deep folders are looked into.
const DEEPEST: usize = 24;

/// The files of a function, and where they are on this machine.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shipment {
    /// The folder all of them are below.
    pub root: PathBuf,
    /// Each file by its path below it (with `/`), and what it holds.
    pub files: BTreeMap<String, Arc<[u8]>>,
    /// The files its modules import from elsewhere, where they are on this machine.
    pub elsewhere: Vec<PathBuf>,
    /// Its modules ask for a model of Supabase's runtime ([`Looked::has_models`]).
    pub has_models: bool,
}

/// What the modules of a function say, on this machine.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Looked {
    /// The files they import from elsewhere than its [`places`].
    pub elsewhere: Vec<PathBuf>,
    /// They ask for a model of Supabase's runtime (`new Supabase.ai.Session(…)`).
    pub has_models: bool,
}

impl Shipment {
    /// The path below [`Shipment::root`] of a file or a folder of this machine, with `/`. `None` for one which is not
    /// below it.
    #[must_use]
    pub fn below(&self, path: &Path) -> Option<String> {
        slashed(path.strip_prefix(&self.root).ok()?)
    }
}

/// A path with `/` between its parts. `None` for one which is no text.
fn slashed(path: &Path) -> Option<String> {
    let parts: Option<Vec<&str>> = path.components().map(|part| part.as_os_str().to_str()).collect();
    parts.map(|parts| parts.join("/"))
}

/// Whether a file stays on this machine : the variables of the functions (`.env`, `.env.local`), what an editor or a
/// system leaves.
fn stays(name: &str) -> bool {
    name == ".env" || name.starts_with(".env.") || name == ".DS_Store"
}

/// What was found so far.
#[derive(Default)]
struct Found {
    files: BTreeMap<PathBuf, Arc<[u8]>>,
    bytes: u64,
    /// Only modules are looked at : nothing is sent anywhere.
    only_modules: bool,
}

impl Found {
    fn take(&mut self, path: PathBuf) -> Result<(), String> {
        if self.files.contains_key(&path) {
            return Ok(());
        }
        // What is no module is not read when nothing is sent : a folder of pictures beside the code stays where it is.
        let is_read = !self.only_modules || is_module(&path);
        let holds = if is_read { std::fs::read(&path) } else { Ok(Vec::new()) };
        let holds = holds.map_err(|error| format!("{} : {error}", path.display()))?;
        self.bytes += holds.len() as u64;
        if self.files.len() >= MOST_FILES || self.bytes > MOST_BYTES {
            return Err(format!(
                "its files are more than a sandbox is given ({MOST_FILES} files, {} MB) : keep what is no code out of the folder of the functions",
                MOST_BYTES >> 20
            ));
        }
        self.files.insert(path, Arc::from(holds));
        Ok(())
    }

    /// Takes every file below a folder. A link is followed where it leads to a file or a folder below `within` : nothing
    /// a link names elsewhere is taken.
    fn folder(&mut self, folder: &Path, within: &Path, depth: usize) -> Result<(), String> {
        if depth > DEEPEST {
            return Ok(());
        }
        let Ok(entries) = std::fs::read_dir(folder) else { return Ok(()) };
        let mut entries: Vec<std::fs::DirEntry> = entries.filter_map(Result::ok).collect();
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            let is_link = entry.file_type().is_ok_and(|kind| kind.is_symlink());
            if is_link && !leads_below(&path, within) {
                continue;
            }
            if path.is_dir() {
                if !SKIPPED.contains(&name.as_str()) {
                    self.folder(&path, within, depth + 1)?;
                }
            } else if path.is_file() && !stays(&name) {
                self.take(path)?;
            }
        }
        Ok(())
    }
}

impl Found {
    /// Whether a module asks for a model of Supabase's runtime.
    fn has_models(&self) -> bool {
        let modules = self.files.iter().filter(|(path, _)| is_module(path));
        modules.map(|(_, holds)| String::from_utf8_lossy(holds)).any(|text| text.contains("ai.Session"))
    }
}

/// Whether a link leads to something below a folder.
fn leads_below(link: &Path, folder: &Path) -> bool {
    match (std::fs::canonicalize(link), std::fs::canonicalize(folder)) {
        (Ok(to), Ok(folder)) => to.starts_with(folder),
        _ => false,
    }
}

/// The folder of a function : the one below the folder of the functions its first file is in ; that folder itself for a
/// function whose first file is directly in it, or elsewhere.
fn own_folder(code: &Code) -> PathBuf {
    let below = code.entry.strip_prefix(&code.folder).unwrap_or(&code.entry);
    let mut parts = below.components();
    match (parts.next(), parts.next()) {
        (Some(first), Some(_)) => code.folder.join(first),
        _ => code.folder.clone(),
    }
}

/// What a function has on this machine, whose change is one of the function : its own folder, and beside it what the
/// functions share.
#[must_use]
pub fn places(code: &Code) -> Vec<PathBuf> {
    let own = own_folder(code);
    let mut places = vec![own.clone()];
    if own != code.folder {
        let beside = std::fs::read_dir(&code.folder).into_iter().flatten().filter_map(Result::ok);
        places.extend(beside.filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            let is_shared = if path.is_dir() { name.starts_with('_') } else { !stays(&name) };
            is_shared.then_some(path)
        }));
    }
    places.sort();
    places
}

/// Looks at the modules of a function on this machine.
#[must_use]
pub fn looked_at(app: &Path, code: &Code) -> Looked {
    let mut found = Found { only_modules: true, ..Found::default() };
    // (What can not be read is said by Deno, which reads it too.)
    if places_of(&mut found, app, code).is_err() {
        return Looked::default();
    }
    let map = code.settings.as_deref().map(local_addresses).unwrap_or_default();
    let elsewhere = follow(&mut found, &map).unwrap_or_default();
    Looked { elsewhere, has_models: found.has_models() }
}

fn places_of(found: &mut Found, app: &Path, code: &Code) -> Result<(), String> {
    for place in places(code) {
        if place.is_dir() {
            found.folder(&place, app, 0)?;
        } else if place.is_file() {
            found.take(place)?;
        }
    }
    Ok(())
}

/// The files of a function. `app` : the folder of the app, which the functions are below.
///
/// # Errors
///
/// A file which can not be read, and more files than a sandbox is given.
pub fn of(app: &Path, code: &Code) -> Result<Shipment, String> {
    let mut found = Found::default();
    places_of(&mut found, app, code)?;
    for named in &code.files {
        if named.is_dir() {
            found.folder(named, app, 0)?;
        } else if named.is_file() {
            found.take(named.clone())?;
        }
    }
    let lock = super::settings::lock_of(code.settings.as_deref());
    for file in std::iter::once(&code.entry).chain(&code.settings).chain(&lock) {
        found.take(file.clone())?;
    }
    let map = code.settings.as_deref().map(local_addresses).unwrap_or_default();
    let elsewhere = follow(&mut found, &map)?;
    let has_models = found.has_models();
    let root = root_of(app, found.files.keys());
    let files = found
        .files
        .into_iter()
        .filter_map(|(path, holds)| Some((slashed(path.strip_prefix(&root).ok()?)?, holds)))
        .collect();
    Ok(Shipment { root, files, elsewhere, has_models })
}

/// The deepest folder which holds the app and every file.
fn root_of<'a>(app: &Path, files: impl Iterator<Item = &'a PathBuf>) -> PathBuf {
    let mut root = app.to_path_buf();
    for file in files {
        while !file.starts_with(&root) {
            if !root.pop() {
                break;
            }
        }
    }
    root
}

/// The names of an import map which lead to files of this machine : `@shared/` and `/app/packages/shared/`.
fn local_addresses(settings: &Path) -> Vec<(String, PathBuf)> {
    let Ok(found) = super::settings::read(settings) else { return Vec::new() };
    let beside = settings.parent().unwrap_or(settings);
    if let Some(named) = found.get("importMap").and_then(Value::as_str) {
        return local_addresses(&beside.join(named));
    }
    let mut addresses = Vec::new();
    let mut read = |listed: &Map<String, Value>| {
        for (name, address) in listed {
            let Some(address) = address.as_str().filter(|address| is_local(address)) else { continue };
            // (A name which is a path itself is no name of a package : the path it stands for is what is imported.)
            let mut to = plain(&beside.join(address));
            if address.ends_with('/') {
                to.push("");
            }
            addresses.push((name.clone(), to));
        }
    };
    if let Some(Value::Object(listed)) = found.get("imports") {
        read(listed);
    }
    if let Some(Value::Object(scopes)) = found.get("scopes") {
        scopes.values().filter_map(Value::as_object).for_each(&mut read);
    }
    // The longest name first : `@app/db/` before `@app/`.
    addresses.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
    addresses
}

/// Whether an address names a file by its path.
fn is_local(address: &str) -> bool {
    address.starts_with("./") || address.starts_with("../") || address.starts_with('/')
}

/// A path without its `.` and `..`.
fn plain(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                plain.pop();
            }
            part => plain.push(part),
        }
    }
    plain
}

/// What a module names after `import` or `from`, and the address of a worker (`new URL('../x.ts', import.meta.url)`, the
/// first group). (What only looks like one names no file, and is left out.)
static NAMED: LazyLock<regex::Regex> = LazyLock::new(|| {
    #[expect(clippy::expect_used, reason = "a pattern which is written here")]
    regex::Regex::new(
        r#"(?:\b(?:from|import)\s*\(?\s*|\b(new\s+URL)\s*\(\s*)(?:"([^"\n]{1,1000})"|'([^'\n]{1,1000})'|`([^`$\n]{1,1000})`)"#,
    )
    .expect("a pattern")
});

/// Whether a file may import others.
fn is_module(path: &Path) -> bool {
    let extension = path.extension().and_then(|extension| extension.to_str()).unwrap_or_default();
    matches!(extension, "ts" | "tsx" | "mts" | "js" | "jsx" | "mjs")
}

/// Takes the files the modules found so far import by a path or by a name of the import map, and the ones those import, and
/// gives them. One which is not there is left out : Deno says so when the function starts.
fn follow(found: &mut Found, map: &[(String, PathBuf)]) -> Result<Vec<PathBuf>, String> {
    let mut taken = Vec::new();
    let mut waiting: Vec<PathBuf> = found.files.keys().filter(|path| is_module(path)).cloned().collect();
    while let Some(module) = waiting.pop() {
        let Some(holds) = found.files.get(&module).cloned() else { continue };
        let text = String::from_utf8_lossy(&holds);
        for named in NAMED.captures_iter(&text) {
            let Some(name) = (2..=4).find_map(|group| named.get(group)).map(|name| name.as_str()) else { continue };
            let Some(path) = path_of(name, &module, map) else { continue };
            // A file which is only read is one of `static_files`, as on Supabase : the settings of the app are none.
            if named.get(1).is_some() && !is_module(&path) {
                continue;
            }
            if found.files.contains_key(&path) || !path.is_file() || path.file_name().is_none_or(is_kept_here) {
                continue;
            }
            found.take(path.clone())?;
            taken.push(path.clone());
            if is_module(&path) {
                waiting.push(path);
            }
        }
    }
    taken.sort();
    Ok(taken)
}

fn is_kept_here(name: &std::ffi::OsStr) -> bool {
    stays(&name.to_string_lossy())
}

/// The file of this machine a module names, when it names one.
fn path_of(name: &str, module: &Path, map: &[(String, PathBuf)]) -> Option<PathBuf> {
    // (`./x.ts?raw` is `./x.ts`.)
    let name = name.split(['?', '#']).next().unwrap_or_default();
    if name.starts_with("file:") {
        return url::Url::parse(name).ok()?.to_file_path().ok();
    }
    for (known, to) in map {
        if known.ends_with('/') {
            if let Some(rest) = name.strip_prefix(known.as_str()) {
                return Some(plain(&to.join(rest)));
            }
        } else if known == name {
            return Some(to.clone());
        }
    }
    is_local(name).then(|| plain(&module.parent().unwrap_or(module).join(name)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(folder.path()).unwrap();
        for (path, text) in files {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        (folder, root)
    }

    fn code(folder: &Path, name: &str) -> Code {
        Code {
            entry: folder.join(name).join("index.ts"),
            folder: folder.to_path_buf(),
            settings: None,
            files: Vec::new(),
        }
    }

    fn names(shipment: &Shipment) -> Vec<&str> {
        shipment.files.keys().map(String::as_str).collect()
    }

    #[test]
    fn a_function_is_given_the_folder_of_the_functions_without_the_secrets() {
        let (_folder, root) = app(&[
            ("supabase/functions/.env", "KEY=secret"),
            ("supabase/functions/hello/index.ts", "import { cors } from '../_shared/cors.ts'"),
            ("supabase/functions/hello/.env.local", "KEY=secret"),
            ("supabase/functions/hello/page.html", "<p>"),
            ("supabase/functions/hello/node_modules/x/index.js", ""),
            ("supabase/functions/_shared/cors.ts", ""),
            ("supabase/functions/import_map.json", "{}"),
            ("supabase/functions/other/index.ts", ""),
            ("supabase/pages/mail.html", "<p>"),
            ("supabase/seed.sql", "-- not a function's"),
            (".env", "KEY=secret"),
        ]);
        let mut code = code(&root.join("supabase/functions"), "hello");
        code.files = vec![root.join("supabase/pages"), root.join("supabase/missing")];
        let shipment = of(&root, &code).unwrap();
        assert_eq!(shipment.root, root);
        assert_eq!(
            names(&shipment),
            [
                "supabase/functions/_shared/cors.ts",
                "supabase/functions/hello/index.ts",
                "supabase/functions/hello/page.html",
                "supabase/functions/import_map.json",
                "supabase/pages/mail.html"
            ]
        );
        assert!(shipment.elsewhere.is_empty(), "{:?}", shipment.elsewhere);
        let below = |path: &str| root.join("supabase/functions").join(path);
        assert_eq!(places(&code), [below("_shared"), below("hello"), below("import_map.json")]);
        // One whose first file is in the folder of the functions itself has all of it.
        code.entry = below("alone.ts");
        assert_eq!(places(&code), [root.join("supabase/functions")]);
        code.entry = below("hello/index.ts");
        assert_eq!(shipment.below(&code.entry).as_deref(), Some("supabase/functions/hello/index.ts"));
        assert_eq!(shipment.below(Path::new("/elsewhere/x")), None);
    }

    #[test]
    fn what_its_modules_import_from_elsewhere_comes_with_it() {
        let (_folder, root) = app(&[
            (
                "apps/api/supabase/functions/jobs/index.ts",
                "import { run } from '../../../../../packages/jobs/mod.ts'\nimport { db } from '@db/client.ts'\nimport x from \"npm:x@1\"\nexport * from './own.ts'\nconst late = await import(`../../lib/late.ts?v=1`)\nnew Worker(new URL('../../lib/worker.ts', import.meta.url), { type: 'module' })\nimport data from '../../lib/data.json' with { type: 'json' }\nimport no from '../../lib/missing.ts'\nimport env from '../../.env'\nconst settings = await Deno.readTextFile(new URL('../../config.toml', import.meta.url))",
            ),
            ("apps/api/supabase/functions/jobs/own.ts", ""),
            (
                "apps/api/supabase/functions/jobs/deno.json",
                r#"{ "imports": { "@db/": "../../../../../packages/db/src/", "zod": "npm:zod@3" } }"#,
            ),
            ("apps/api/supabase/lib/late.ts", ""),
            ("apps/api/supabase/lib/worker.ts", ""),
            ("apps/api/supabase/lib/data.json", "{}"),
            ("apps/api/supabase/lib/unused.ts", ""),
            ("apps/api/supabase/.env", "KEY=secret"),
            ("apps/api/supabase/config.toml", "project_id = 'x'"),
            ("packages/jobs/mod.ts", "export { run } from './deep/run.ts'"),
            ("packages/jobs/deep/run.ts", "import '../mod.ts'"),
            ("packages/jobs/other.ts", ""),
            ("packages/db/src/client.ts", "import type { T } from './types.ts'"),
            ("packages/db/src/types.ts", ""),
        ]);
        let mut code = code(&root.join("apps/api/supabase/functions"), "jobs");
        code.settings = Some(root.join("apps/api/supabase/functions/jobs/deno.json"));
        let shipment = of(&root.join("apps/api"), &code).unwrap();
        // The packages are above the app : the files keep their places below the folder which holds all of them.
        assert_eq!(shipment.root, root);
        assert_eq!(
            names(&shipment),
            [
                "apps/api/supabase/functions/jobs/deno.json",
                "apps/api/supabase/functions/jobs/index.ts",
                "apps/api/supabase/functions/jobs/own.ts",
                "apps/api/supabase/lib/data.json",
                "apps/api/supabase/lib/late.ts",
                "apps/api/supabase/lib/worker.ts",
                "packages/db/src/client.ts",
                "packages/db/src/types.ts",
                "packages/jobs/deep/run.ts",
                "packages/jobs/mod.ts",
            ]
        );
        // On this machine nothing is sent : what it imports from elsewhere is known, so that a change of it is seen.
        let looked = looked_at(&root.join("apps/api"), &code);
        assert_eq!((&looked.elsewhere, looked.elsewhere.len()), (&shipment.elsewhere, 7));
        assert!(!looked.has_models && !shipment.has_models);
        // One which asks for a model of Supabase's runtime, also in a file it imports from elsewhere.
        std::fs::write(root.join("packages/jobs/deep/run.ts"), "export const s = new Supabase.ai.Session('gte-small')")
            .unwrap();
        assert!(
            looked_at(&root.join("apps/api"), &code).has_models
                && of(&root.join("apps/api"), &code).unwrap().has_models
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_app_is_not_followed() {
        let (_elsewhere, outside) = app(&[("secret.txt", "of the machine"), ("folder/also.txt", "")]);
        let (_folder, root) = app(&[("supabase/functions/hello/index.ts", ""), ("shared/a.ts", "")]);
        let hello = root.join("supabase/functions/hello");
        std::os::unix::fs::symlink(outside.join("secret.txt"), hello.join("secret.txt")).unwrap();
        std::os::unix::fs::symlink(outside.join("folder"), hello.join("folder")).unwrap();
        std::os::unix::fs::symlink(root.join("shared"), hello.join("shared")).unwrap();
        let shipment = of(&root, &code(&root.join("supabase/functions"), "hello")).unwrap();
        assert_eq!(names(&shipment), ["supabase/functions/hello/index.ts", "supabase/functions/hello/shared/a.ts"]);
    }
}
