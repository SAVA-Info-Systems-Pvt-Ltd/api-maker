//! The settings of Deno of a function, apart from the ones of the app around it. On Supabase a function has its own
//! `deno.json` or import map, or the import map of all functions, and nothing else. Deno looks at every `deno.json` of the
//! folders above a module too, and one of the app wins over the one it is told (seen with Deno 2.9.9) : where there is
//! one, the function is started with its imports alone, as an import map of absolute addresses.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::files::Shipment;

/// Where Deno finds the files of a function : where they are on this machine, or in the sandbox they are sent to.
#[derive(Debug, Clone, Copy)]
pub enum Seen<'a> {
    /// On this machine.
    Here,
    /// Below a folder of the sandbox (`folder` : a path with `/`, `{work}` for the folder the runners work in). The import
    /// map is written into a folder beside that one, so that its addresses are relative.
    Sent {
        /// The files which are sent.
        shipment: &'a Shipment,
        /// The folder they are below.
        folder: &'a str,
    },
}

/// The name of the folder the files of a function are below in its sandbox, beside the one of its import map.
pub const SENT: &str = "app";
/// What stands for that folder while addresses are worked out.
const SENT_BASE: &str = "file:///app/";

impl Seen<'_> {
    /// Whether Deno sees a file.
    fn has(self, file: &Path) -> bool {
        match self {
            Self::Here => file.is_file(),
            Self::Sent { shipment, .. } => shipment.below(file).is_some_and(|path| shipment.files.contains_key(&path)),
        }
    }

    /// The path of a file for an option of Deno.
    fn path(self, file: &Path) -> Result<String, String> {
        match self {
            Self::Here => Ok(file.display().to_string()),
            Self::Sent { shipment, folder } => shipment
                .below(file)
                .map(|path| format!("{folder}/{path}"))
                .ok_or_else(|| format!("{} is not among the files of the function", file.display())),
        }
    }

    /// An address of an import map (`./x.ts`, `../_shared/`, `/lib/`), beside which its file is, as the import map which
    /// is made of it says it.
    fn address(self, beside: &Path, address: &str) -> Option<String> {
        let shipment = match self {
            Self::Here => {
                return url::Url::from_directory_path(beside).ok()?.join(address).ok().map(Into::into);
            }
            Self::Sent { shipment, .. } => shipment,
        };
        // A path of this machine : where it is below the folder of the files, when it is.
        let (beside, address) = match address.strip_prefix('/') {
            Some(_) => (String::new(), shipment.below(Path::new(address))?),
            None => (shipment.below(beside)?, address.to_owned()),
        };
        let base = url::Url::parse(SENT_BASE).ok()?;
        let base = if beside.is_empty() { base } else { base.join(&format!("{}/", encoded(&beside))).ok()? };
        let found = base.join(&address).ok()?;
        found.as_str().strip_prefix(SENT_BASE).map(|path| format!("../{SENT}/{path}"))
    }
}

/// A path as a part of an address (` ` : `%20`).
#[must_use]
pub fn encoded(path: &str) -> String {
    let Ok(mut url) = url::Url::parse(SENT_BASE) else { return path.to_owned() };
    if let Ok(mut segments) = url.path_segments_mut() {
        segments.clear().extend(path.split('/'));
    }
    url.path().trim_start_matches('/').to_owned()
}

/// What Deno is told of the settings of a function.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Told {
    /// Its options.
    pub options: Vec<String>,
    /// An import map made for it, which the caller writes and names (`--import-map`).
    pub map: Option<String>,
}

/// What Deno is told of the settings of a function. `entry` is its first file, `settings` its `deno.json` or import map,
/// `seen` where Deno finds them.
///
/// # Errors
///
/// Settings which can not be read.
pub fn told(entry: &Path, settings: Option<&Path>, seen: Seen<'_>) -> Result<Told, String> {
    let none = || Told { options: vec!["--no-config".to_owned()], map: None };
    let Some(settings) = settings else { return Ok(none()) };
    let found = read(settings)?;
    let is_map = found.keys().all(|key| key == "imports" || key == "scopes");
    let named = settings.file_name().is_some_and(|name| name == "deno.json" || name == "deno.jsonc");
    if (named || !is_map) && !others_above(entry, settings, seen) {
        return Ok(Told { options: vec!["--config".to_owned(), seen.path(settings)?], map: None });
    }
    let imports = import_map(settings, &found, seen)?;
    let mut told = none();
    let unstable = found.get("unstable").and_then(Value::as_array).into_iter().flatten();
    told.options.extend(unstable.filter_map(Value::as_str).map(|feature| format!("--unstable-{feature}")));
    told.map = Some(Value::Object(imports).to_string());
    if found.contains_key("compilerOptions") {
        tracing::warn!(
            "functions : the compilerOptions of {} are not used : a deno.json of a folder above is in the way",
            settings.display()
        );
    }
    Ok(told)
}

/// A file of settings : JSON, which may have comments.
pub(super) fn read(path: &Path) -> Result<Map<String, Value>, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("{} : {error}", path.display()))?;
    let parsed = am_value::json5::parse(&text).map_err(|error| format!("{} : {error}", path.display()))?;
    match serde_json::from_str(&am_value::json::to_string(&parsed)) {
        Ok(Value::Object(found)) => Ok(found),
        _ => Err(format!("{} is no JSON object", path.display())),
    }
}

/// Whether a folder of a module, or one above it, has settings of Deno which are not these.
fn others_above(entry: &Path, settings: &Path, seen: Seen<'_>) -> bool {
    entry
        .ancestors()
        .skip(1)
        .flat_map(|folder| ["deno.json", "deno.jsonc"].map(|file| folder.join(file)))
        .any(|file| file != settings && seen.has(&file))
}

/// The import map of settings, its addresses as they are from the folder it is written into.
fn import_map(settings: &Path, found: &Map<String, Value>, seen: Seen<'_>) -> Result<Map<String, Value>, String> {
    let beside = settings.parent().unwrap_or(settings);
    if let Some(named) = found.get("importMap").and_then(Value::as_str) {
        let named = beside.join(named);
        return import_map(&named, &read(&named)?, seen);
    }
    let absolute = |address: &str| match address {
        _ if address.starts_with("./") || address.starts_with("../") || address.starts_with('/') => {
            seen.address(beside, address).unwrap_or_else(|| address.to_owned())
        }
        _ => address.to_owned(),
    };
    let imports = |listed: &Map<String, Value>| {
        let mut made: Map<String, Value> = listed
            .iter()
            .filter_map(|(name, address)| Some((absolute(name), Value::String(absolute(address.as_str()?)))))
            .collect();
        // `"hono": "npm:hono@4"` is the modules below it too (`hono/cors`), as in a `deno.json`.
        for (name, address) in listed {
            let Some(package) = address.as_str().filter(|_| !name.ends_with('/')) else { continue };
            let Some((scheme, package)) =
                package.split_once(':').filter(|(scheme, _)| matches!(*scheme, "npm" | "jsr"))
            else {
                continue;
            };
            let below = format!("{scheme}:/{}/", package.trim_matches('/'));
            made.entry(format!("{name}/")).or_insert(Value::String(below));
        }
        made
    };
    let mut map = Map::new();
    if let Some(Value::Object(listed)) = found.get("imports") {
        map.insert("imports".to_owned(), imports(listed).into());
    }
    if let Some(Value::Object(scopes)) = found.get("scopes") {
        let scopes =
            scopes.iter().filter_map(|(scope, listed)| Some((absolute(scope), imports(listed.as_object()?).into())));
        map.insert("scopes".to_owned(), scopes.collect::<Map<_, _>>().into());
    }
    Ok(map)
}

/// The lock file beside the settings of a function, when it has one.
#[must_use]
pub fn lock_of(settings: Option<&Path>) -> Option<PathBuf> {
    settings?.parent().map(|beside| beside.join("deno.lock")).filter(|lock| lock.is_file())
}

/// The settings of npm of a function (its private packages : a registry, its token) : the `.npmrc` of its own folder, else
/// the one of all functions. Deno looks for one beside its settings and in the home of its person.
#[must_use]
pub fn npmrc_of(places: &[&Path]) -> Option<PathBuf> {
    places.iter().map(|place| place.join(".npmrc")).find(|file| file.is_file())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// A folder of an app with files, its path without links.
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

    #[test]
    fn a_function_has_its_own_settings() {
        let (_folder, root) = app(&[
            ("functions/one/index.ts", ""),
            (
                "functions/one/deno.json",
                r#"{ /* mine */ "imports": { "x": "./x.ts", }, "compilerOptions": { "jsx": "react-jsx" } }"#,
            ),
            ("functions/two/index.ts", ""),
            ("functions/import_map.json", r#"{ "imports": { "y": "./_shared/y.ts" } }"#),
        ]);
        let of = |name: &str, settings: &str| {
            let entry = root.join("functions").join(name).join("index.ts");
            told(&entry, Some(&root.join("functions").join(settings)), Seen::Here).unwrap()
        };
        let settings = root.join("functions/one/deno.json");
        assert_eq!(
            of("one", "one/deno.json"),
            Told { options: vec!["--config".to_owned(), settings.display().to_string()], map: None }
        );
        let shared = url::Url::from_file_path(root.join("functions/_shared/y.ts")).unwrap();
        let two = of("two", "import_map.json");
        assert_eq!(
            (two.options.as_slice(), map_of(&two)),
            (["--no-config".to_owned()].as_slice(), json!({ "imports": { "y": shared.as_str() } }))
        );
        let none = told(&root.join("functions/two/index.ts"), None, Seen::Here).unwrap();
        assert_eq!(none, Told { options: vec!["--no-config".to_owned()], map: None });
        assert!(told(&root.join("x.ts"), Some(&root.join("missing.json")), Seen::Here).is_err());
    }

    /// The import map which was made.
    fn map_of(told: &Told) -> Value {
        serde_json::from_str(told.map.as_deref().unwrap_or("null")).unwrap()
    }

    #[test]
    fn settings_of_the_app_are_not_the_functions() {
        let (_folder, root) = app(&[
            ("deno.json", r#"{ "imports": { "x": "./of_the_app.ts" } }"#),
            ("functions/one/index.ts", ""),
            (
                "functions/one/deno.json",
                r#"{ "imports": { "x": "../_shared/x.ts", "hono": "npm:hono@4" }, "unstable": ["kv"] }"#,
            ),
        ]);
        let (entry, settings) = (root.join("functions/one/index.ts"), root.join("functions/one/deno.json"));
        let found = told(&entry, Some(&settings), Seen::Here).unwrap();
        assert_eq!(found.options, ["--no-config", "--unstable-kv"]);
        let shared = url::Url::from_file_path(root.join("functions/_shared/x.ts")).unwrap();
        assert_eq!(
            map_of(&found),
            json!({ "imports": { "x": shared.as_str(), "hono": "npm:hono@4", "hono/": "npm:/hono@4/" } })
        );
    }

    /// In a sandbox the files are below a folder of their own, and what is above it on this machine is not there.
    #[test]
    fn the_settings_of_a_function_are_the_same_in_a_sandbox() {
        let (_folder, root) = app(&[
            ("deno.json", r#"{ "imports": { "x": "./of_the_app.ts" } }"#),
            ("functions/one/index.ts", ""),
            ("functions/one/deno.json", r#"{ "imports": { "x": "../_shared/x.ts" } }"#),
            ("functions/two/index.ts", ""),
            (
                "functions/two/maps/all.json",
                r#"{ "imports": { "y": "../../_shared/y.ts", "@db/": "../../../db files/", "z": "npm:zod@3" }, "scopes": { "./old/": { "y": "./y.ts" } } }"#,
            ),
        ]);
        let sent = |files: &[&str]| Shipment {
            root: root.clone(),
            files: files.iter().map(|path| ((*path).to_owned(), std::sync::Arc::from(&b""[..]))).collect(),
            ..Shipment::default()
        };
        let folder = "{work}/edge/one/app";
        let shipment = sent(&["functions/one/index.ts", "functions/one/deno.json"]);
        let seen = Seen::Sent { shipment: &shipment, folder };
        let entry = root.join("functions/one/index.ts");
        let settings = root.join("functions/one/deno.json");
        assert_eq!(
            told(&entry, Some(&settings), seen).unwrap().options,
            ["--config", "{work}/edge/one/app/functions/one/deno.json"],
            "the settings of the app stay on this machine"
        );
        // One which is sent too is in the way there as it is here.
        let shipment = sent(&["deno.json", "functions/one/index.ts", "functions/one/deno.json"]);
        let found = told(&entry, Some(&settings), Seen::Sent { shipment: &shipment, folder }).unwrap();
        assert_eq!(found.options, ["--no-config"]);
        assert_eq!(map_of(&found), json!({ "imports": { "x": "../app/functions/_shared/x.ts" } }));
        let (entry, settings) = (root.join("functions/two/index.ts"), root.join("functions/two/maps/all.json"));
        let found = told(&entry, Some(&settings), Seen::Sent { shipment: &shipment, folder }).unwrap();
        assert_eq!(
            map_of(&found),
            json!({
                "imports": {
                    "y": "../app/functions/_shared/y.ts", "@db/": "../app/db%20files/", "z": "npm:zod@3", "z/": "npm:/zod@3/",
                },
                "scopes": { "../app/functions/two/maps/old/": { "y": "../app/functions/two/maps/y.ts" } },
            })
        );
        assert_eq!(encoded("a b/c#d/é.ts"), "a%20b/c%23d/%C3%A9.ts");
    }

    #[test]
    fn an_import_map_is_read_from_another_folder() {
        let (_folder, root) = app(&[
            ("a/deno.json", r#"{ "importMap": "./maps/all.json" }"#),
            (
                "a/maps/all.json",
                r#"{ "imports": { "@std/": "jsr:@std/", "std": "jsr:@std/async@1", "std/": "https://deno.land/std/", "./local": "../local.ts" },
                     "scopes": { "./old/": { "z": "npm:zod@3" } } }"#,
            ),
        ]);
        let settings = root.join("a/deno.json");
        let made = import_map(&settings, &read(&settings).unwrap(), Seen::Here).unwrap();
        let at = |path: &str| url::Url::from_file_path(root.join(path)).unwrap().to_string();
        assert_eq!(
            Value::Object(made),
            json!({
                "imports": { "@std/": "jsr:@std/", "std": "jsr:@std/async@1", "std/": "https://deno.land/std/", at("a/maps/local"): at("a/local.ts") },
                "scopes": { format!("{}/", at("a/maps/old")): { "z": "npm:zod@3", "z/": "npm:/zod@3/" } },
            })
        );
    }
}
