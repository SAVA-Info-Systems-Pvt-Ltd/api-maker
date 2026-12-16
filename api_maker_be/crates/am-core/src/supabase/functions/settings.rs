//! The settings of Deno of a function, apart from the ones of the app around it. On Supabase a function has its own
//! `deno.json` or import map, or the import map of all functions, and nothing else. Deno looks at every `deno.json` of the
//! folders above a module too, and one of the app wins over the one it is told (seen with Deno 2.9.9) : where there is
//! one, the function is started with its imports alone, as an import map of absolute addresses.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

/// What Deno is told of the settings of a function. `entry` is its first file, `settings` its `deno.json` or import map,
/// `map` the file an import map made here is written to.
///
/// # Errors
///
/// Settings which can not be read.
pub fn told(entry: &Path, settings: Option<&Path>, map: &Path) -> Result<Vec<OsString>, String> {
    let Some(settings) = settings else { return Ok(vec!["--no-config".into()]) };
    let found = read(settings)?;
    let is_map = found.keys().all(|key| key == "imports" || key == "scopes");
    let named = settings.file_name().is_some_and(|name| name == "deno.json" || name == "deno.jsonc");
    if (named || !is_map) && !others_above(entry, settings) {
        return Ok(vec!["--config".into(), settings.into()]);
    }
    let imports = import_map(settings, &found)?;
    std::fs::write(map, Value::Object(imports).to_string()).map_err(|error| format!("{} : {error}", map.display()))?;
    let mut told: Vec<OsString> = vec!["--no-config".into(), "--import-map".into(), map.into()];
    let unstable = found.get("unstable").and_then(Value::as_array).into_iter().flatten();
    told.extend(unstable.filter_map(Value::as_str).map(|feature| format!("--unstable-{feature}").into()));
    if found.contains_key("compilerOptions") {
        tracing::warn!(
            "functions : the compilerOptions of {} are not used : a deno.json of a folder above is in the way",
            settings.display()
        );
    }
    Ok(told)
}

/// A file of settings : JSON, which may have comments.
fn read(path: &Path) -> Result<Map<String, Value>, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("{} : {error}", path.display()))?;
    let parsed = am_value::json5::parse(&text).map_err(|error| format!("{} : {error}", path.display()))?;
    match serde_json::from_str(&am_value::json::to_string(&parsed)) {
        Ok(Value::Object(found)) => Ok(found),
        _ => Err(format!("{} is no JSON object", path.display())),
    }
}

/// Whether a folder of a module, or one above it, has settings of Deno which are not these.
fn others_above(entry: &Path, settings: &Path) -> bool {
    entry
        .ancestors()
        .skip(1)
        .flat_map(|folder| ["deno.json", "deno.jsonc"].map(|file| folder.join(file)))
        .any(|file| file != settings && file.is_file())
}

/// The import map of settings, its addresses absolute : it is read from another folder.
fn import_map(settings: &Path, found: &Map<String, Value>) -> Result<Map<String, Value>, String> {
    let beside = settings.parent().unwrap_or(settings);
    if let Some(named) = found.get("importMap").and_then(Value::as_str) {
        let named = beside.join(named);
        return import_map(&named, &read(&named)?);
    }
    let base = url::Url::from_directory_path(beside).map_err(|()| format!("{} is no folder", beside.display()))?;
    let absolute = |address: &str| match address {
        _ if address.starts_with("./") || address.starts_with("../") || address.starts_with('/') => {
            base.join(address).map_or_else(|_| address.to_owned(), Into::into)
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
        let map = root.join("map.json");
        let of = |name: &str, settings: &str| {
            told(
                &root.join("functions").join(name).join("index.ts"),
                Some(&root.join("functions").join(settings)),
                &map,
            )
            .unwrap()
        };
        let settings = root.join("functions/one/deno.json");
        assert_eq!(of("one", "one/deno.json"), [OsString::from("--config"), settings.into()]);
        assert_eq!(
            of("two", "import_map.json"),
            [OsString::from("--no-config"), "--import-map".into(), map.clone().into()]
        );
        let written: Value = serde_json::from_str(&std::fs::read_to_string(&map).unwrap()).unwrap();
        let shared = url::Url::from_file_path(root.join("functions/_shared/y.ts")).unwrap();
        assert_eq!(written, json!({ "imports": { "y": shared.as_str() } }));
        assert_eq!(told(&root.join("functions/two/index.ts"), None, &map).unwrap(), ["--no-config"]);
        assert!(told(&root.join("x.ts"), Some(&root.join("missing.json")), &map).is_err());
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
        let map = root.join("map.json");
        let told =
            told(&root.join("functions/one/index.ts"), Some(&root.join("functions/one/deno.json")), &map).unwrap();
        assert_eq!(
            told,
            [OsString::from("--no-config"), "--import-map".into(), map.clone().into(), "--unstable-kv".into()]
        );
        let written: Value = serde_json::from_str(&std::fs::read_to_string(&map).unwrap()).unwrap();
        let shared = url::Url::from_file_path(root.join("functions/_shared/x.ts")).unwrap();
        assert_eq!(
            written,
            json!({ "imports": { "x": shared.as_str(), "hono": "npm:hono@4", "hono/": "npm:/hono@4/" } })
        );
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
        let made = import_map(&settings, &read(&settings).unwrap()).unwrap();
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
