//! Where a commit writes a piece of an item ([`super::write::Writer`]) : the file of the repository of the account a
//! person or an AI agent changes to change that piece. The security report names these files beside its findings,
//! and writes its fixes as changes of them.
//!
//! Every name here is the one [`super::write`] gives : the folder of an item ([`item_folder`]), the file of the version
//! in use of an item with versions, the folder of the hooks of a version, the files of a token generator, the folder
//! of a hook of a part of hooks ([`super::hooks::folders`]). The tests write items with the writer and find each piece
//! in the file named here.

use bson::{Bson, Document};

use am_value::js::value::{is_truthy, to_text};

use super::hooks::List;
use super::kinds::{self, SRC, SyncType};
use super::memfs::{basename, join};
use super::write::{code_path, utility_class_folder_of};

/// The folder of an item in the folder of its part, as a commit names it (`getFolderAndYamlNameOfDBRow`, without `@`
/// and `/`, then [`kinds::folder_name`]). `None` for a part which is no folder per item (or whose folders the writer
/// names otherwise, as the hooks), and for an item whose name makes no folder.
#[must_use]
pub fn item_folder(kind: SyncType, row: &Document) -> Option<String> {
    let name_or_guid = || row.get("name").filter(|name| is_truthy(name)).or_else(|| row.get("guid")).cloned();
    let name = match kind {
        SyncType::Schemas | SyncType::InstanceApiSettings => name_or_guid(),
        // `idGit` of the WebSocket event : its name, else its guid, for the kinds of events the page knows.
        SyncType::EventsWs => {
            let known = ["INSTANCES", "CUSTOM_APIS", "SYSTEM_APIS", "WEB_SOCKET_EVENT"];
            if !row.get_str("apiCategory").is_ok_and(|category| known.contains(&category)) {
                return None;
            }
            name_or_guid()
        }
        SyncType::SystemApiSettings => row.get("apiId").cloned(),
        SyncType::UtilityClasses => Some(Bson::String(utility_class_folder_of(row).ok()?)),
        SyncType::Events => match row.get("name") {
            Some(Bson::String(name)) => Some(Bson::String(name.replace('/', " - "))),
            _ => return None,
        },
        SyncType::CustomApis
        | SyncType::Schedulers
        | SyncType::ProcessInitializers
        | SyncType::DbMigrations
        | SyncType::AuthProviders
        | SyncType::Groups
        | SyncType::ApiUsers
        | SyncType::Instances
        | SyncType::TestCases => row.get("name").cloned(),
        _ => return None,
    };
    let name = name.filter(is_truthy).map(|name| to_text(&name)).unwrap_or_default();
    let folder = kinds::folder_name(&name.replace(['@', '/'], ""));
    (!folder.is_empty()).then_some(folder)
}

/// The folder of an item : `src/<part>/<item>`.
fn item_dir(kind: SyncType, row: &Document) -> Option<(String, String)> {
    let folder = item_folder(kind, row)?;
    Some((join(&[SRC, kind.folder(), &folder]), folder))
}

/// The YAML of an item : `<item>.yaml` in its folder (a utility class names it by its own name).
#[must_use]
pub fn item_yaml_file(kind: SyncType, row: &Document) -> Option<String> {
    let (dir, folder) = item_dir(kind, row)?;
    let name = match kind {
        SyncType::UtilityClasses => row.get("name").map_or_else(|| "undefined".to_owned(), to_text),
        _ => folder,
    };
    Some(join(&[&dir, &format!("{name}{}", kinds::YAML)]))
}

/// The file of the settings of an item, TypeScript whatever its code is written in : `<item>.config.ts` of the
/// settings of an API or of a system API, of a schema, of a custom API (its Basic Info) ; `<item>.ts` of a token
/// generator (what it is).
#[must_use]
pub fn settings_file(kind: SyncType, row: &Document) -> Option<String> {
    let (dir, folder) = item_dir(kind, row)?;
    let config = format!("{folder}{}", kinds::CONFIG);
    Some(match kind {
        SyncType::InstanceApiSettings | SyncType::SystemApiSettings | SyncType::Schemas => {
            code_path(&dir, &config, kinds::SETTINGS_EXTENSION)
        }
        SyncType::CustomApis => code_path(&dir, &config, kinds::SETTINGS_EXTENSION),
        SyncType::AuthProviders => code_path(&dir, &folder, kinds::SETTINGS_EXTENSION),
        _ => return None,
    })
}

/// The version of an item whose code is the code of the item : the active one, else its `Original` (`-1`), else its
/// first one ([`super::read::code_in_use`]).
fn version_in_use(versions: &[Bson]) -> Option<&Document> {
    let versions: Vec<&Document> = versions.iter().filter_map(Bson::as_document).collect();
    versions
        .iter()
        .find(|version| version.get("isActive").is_some_and(is_truthy))
        .or_else(|| {
            versions.iter().find(|version| version.get("version").is_some_and(|number| to_text(number) == "-1"))
        })
        .or_else(|| versions.first())
        .copied()
}

/// Whether the versions of an item are the one version of the new way (`-1`) : its code is next to its YAML.
fn is_single(versions: &[Bson]) -> bool {
    versions.len() == 1
        && versions[0].as_document().and_then(|version| version.get("version")).and_then(Bson::as_str) == Some("-1")
}

/// The folder of a version (`writeVersionsToGit`) : the folder of the item for the one version of the new way, else
/// `versions/<version>` in it.
fn version_dir(base: &str, versions: &[Bson], version: &Document) -> String {
    if is_single(versions) {
        base.to_owned()
    } else {
        join(&[base, kinds::VERSIONS, &version.get("version").map(to_text).unwrap_or_default()])
    }
}

/// The file of the code of a version (`writeVersionsToGit`) : `<item><extension>`, or `<name of the version>
/// <extension>` in the folder of a version which is not `-1` ; the extension of the language of the item (`row`).
fn version_file(base: &str, row: &Document, item_name: &str, versions: &[Bson], version: &Document) -> String {
    let stem = if is_single(versions) || version.get("version").and_then(Bson::as_str) == Some("-1") {
        kinds::folder_name(item_name)
    } else {
        kinds::folder_name(&version.get("name").map_or_else(|| "undefined".to_owned(), to_text))
    };
    code_path(&version_dir(base, versions, version), &stem, kinds::code_extension(row))
}

/// The file of the code of an item with versions (`row`, in the folder `base`) : the one of its version in use ;
/// without versions, the file a pull reads as its one version (`<item><extension>`).
fn versioned_file(base: &str, row: &Document, item_name: &str) -> String {
    let versions = row.get_array("versions").map(Vec::as_slice).unwrap_or_default();
    match version_in_use(versions) {
        Some(version) => version_file(base, row, item_name, versions, version),
        None => code_path(base, &kinds::folder_name(item_name), kinds::code_extension(row)),
    }
}

/// The name of an item the files of its versions are named by : its name, else the name of its folder.
fn item_name(row: &Document, base: &str) -> String {
    row.get("name").filter(|name| is_truthy(name)).map_or_else(|| basename(base).to_owned(), to_text)
}

/// The file of the code of an item : the version in use of a custom API, a scheduler, a WebSocket event or a utility
/// class ; the one file of a process initializer or a migration script.
#[must_use]
pub fn item_code_file(kind: SyncType, row: &Document) -> Option<String> {
    let (base, folder) = item_dir(kind, row)?;
    Some(match kind {
        SyncType::ProcessInitializers | SyncType::DbMigrations | SyncType::TestCases => {
            code_path(&base, &folder, kinds::code_extension(row))
        }
        // A WebSocket event names the files of its versions by its folder.
        SyncType::EventsWs => versioned_file(&base, row, basename(&base)),
        SyncType::CustomApis | SyncType::Schedulers | SyncType::UtilityClasses => {
            versioned_file(&base, row, &item_name(row, &base))
        }
        _ => return None,
    })
}

/// The file of a hook of a version of a custom API (`writePrePostHooksToGit`) : `pre-hooks/<hook>.ts` in the folder of
/// the version.
#[must_use]
pub fn version_hook_file(row: &Document, version_name: &str, list: List, hook: &Document) -> Option<String> {
    let (base, _) = item_dir(SyncType::CustomApis, row)?;
    let versions = row.get_array("versions").ok()?;
    let version = versions
        .iter()
        .filter_map(Bson::as_document)
        .find(|version| version.get("version").is_some_and(|number| to_text(number) == version_name))?;
    let dir = join(&[&version_dir(&base, versions, version), list.folder()]);
    let stem = kinds::folder_name(&hook.get("name").map_or_else(|| "undefined".to_owned(), to_text));
    Some(code_path(&dir, &stem, kinds::code_extension(hook)))
}

/// The file of the code of a listener of an event : the version in use of the listener, in
/// `listeners/<listener>` of the folder of the event.
#[must_use]
pub fn listener_file(row: &Document, listener: &Document) -> Option<String> {
    let (base, _) = item_dir(SyncType::Events, row)?;
    let Some(Bson::String(name)) = listener.get("name") else { return None };
    let dir = join(&[&base, kinds::LISTENERS, &kinds::folder_name(name)]);
    Some(versioned_file(&dir, listener, &item_name(listener, &dir)))
}

/// The file of a function of a token generator, in the language of the generator : `<item>.fg<extension>` (fields),
/// `.tg` (custom generator), `.tv` (custom validator).
#[must_use]
pub fn provider_function_file(row: &Document, field: &str) -> Option<String> {
    let part = match field {
        "fieldsGeneratorFunCode" => ".fg",
        "customTokenGeneratorFunCode" => ".tg",
        "customTokenValidatorFunCode" => ".tv",
        _ => return None,
    };
    let (dir, folder) = item_dir(SyncType::AuthProviders, row)?;
    Some(code_path(&dir, &format!("{folder}{part}"), kinds::code_extension(row)))
}

/// The folder of a hook of a part of hooks : `src/<part>/<folder>`.
fn hook_dir(kind: SyncType, folder: &str) -> String {
    join(&[SRC, kind.folder(), folder])
}

/// The file of the code of a hook of a part of hooks, in its folder ([`super::hooks::folders`]) : `<folder>
/// <extension>`, the extension of the language of the hook (`codeLanguage`, TypeScript for none).
#[must_use]
pub fn hook_code_file(kind: SyncType, folder: &str, language: Option<&str>) -> String {
    code_path(&hook_dir(kind, folder), folder, am_sandbox::Family::extension_of_language(language))
}

/// The YAML of a hook of a part of hooks : `<folder>.yaml` in its folder.
#[must_use]
pub fn hook_yaml_file(kind: SyncType, folder: &str) -> String {
    join(&[&hook_dir(kind, folder), &format!("{folder}{}", kinds::YAML)])
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bson::doc;

    use super::*;
    use crate::app::App;
    use crate::git::kinds::REPO;
    use crate::git::memfs::MemFs;
    use crate::git::write::Writer;

    fn writer(app: &Arc<App>) -> Writer<'_> {
        Writer {
            app,
            fs: MemFs::new(),
            status: std::collections::HashMap::new(),
            user: Document::new(),
            admin: Document::new(),
            old_admin_user: None,
        }
    }

    /// The files of an item as the writer writes them, under the folder the writer names it by : the files of its
    /// code ; its YAML is written by the writer of the part (`writeDBItemsToGit`), here at the name the writer gives.
    async fn written(app: &Arc<App>, kind: SyncType, row: &Document) -> MemFs {
        let model = crate::git::model_of(kind).expect("a part of items");
        let mut writer = writer(app);
        let mut item = row.clone();
        let (folder, yaml) = writer.folder_and_yaml_name(model, &mut item).await.expect("named");
        let dir = join(&[SRC, kind.folder(), &folder]);
        let clone = item.clone();
        writer.process_item(kind, model, &dir, &mut item, &folder, &clone).await.expect("written");
        let yaml = join(&[&dir, &format!("{}{}", yaml.unwrap_or(folder), kinds::YAML)]);
        writer.fs.write(&join(&[REPO, &yaml]), "the YAML");
        writer.fs
    }

    fn paths(fs: &MemFs) -> Vec<&String> {
        fs.files().keys().collect()
    }

    fn text(fs: &MemFs, path: &str) -> Option<String> {
        fs.read_text(&join(&[REPO, path]))
    }

    fn version(name: &str, number: &str, active: bool, code: &str) -> Bson {
        Bson::Document(
            doc! { "name": name, "version": number, "isActive": active, "apiCodeStr": code, "preHooks": [], "postHooks": [] },
        )
    }

    /// The code of every item with versions is found in the file named here : the one version of the new way next to
    /// the YAML, the version in use of several in its folder, whatever its name holds.
    #[tokio::test]
    async fn the_code_of_an_item_is_in_the_file_of_its_version_in_use() {
        let (app, _root) = crate::testing::app().await;
        let one = doc! { "_id": "a1", "name": "Order report", "codeLanguage": "typescript", "versions": [version("Original", "-1", true, "single")] };
        let many = doc! {
            "_id": "a2", "name": "a@b/c", "codeLanguage": "javascript",
            "versions": [version("first", "1", false, "old"), version("second try", "2", true, "in use")],
        };
        let none_active = doc! { "_id": "a3", "name": "plain", "versions": [version("x", "3", false, "first"), version("Original", "-1", false, "original")] };
        for (kind, extra) in [
            (SyncType::CustomApis, doc! { "functionBasicInfo": "info" }),
            (SyncType::Schedulers, doc! {}),
            (SyncType::UtilityClasses, doc! { "folderPath": "utils/" }),
            (SyncType::EventsWs, doc! { "apiCategory": "WEB_SOCKET_EVENT" }),
        ] {
            for (row, code) in [(&one, "single"), (&many, "in use"), (&none_active, "original")] {
                let mut row = row.clone();
                row.extend(extra.clone());
                let fs = written(&app, kind, &row).await;
                let path = item_code_file(kind, &row).expect("a file");
                assert_eq!(text(&fs, &path).as_deref(), Some(code), "{kind:?} {path}\n{:?}", paths(&fs));
            }
        }
        // One file of code : a process initializer, a migration script.
        for kind in [SyncType::ProcessInitializers, SyncType::DbMigrations] {
            let row = doc! { "_id": "p1", "name": "warm up", "codeLanguage": "typescript", "processInitializerCode": "code", "dbMigrationScriptCode": "code" };
            let fs = written(&app, kind, &row).await;
            let path = item_code_file(kind, &row).expect("a file");
            assert_eq!(text(&fs, &path).as_deref(), Some("code"), "{kind:?} {path}");
        }
        assert_eq!(item_code_file(SyncType::Groups, &doc! { "name": "x" }), None);
    }

    /// The hooks of a version, the listeners of an event and the functions of a token generator are found where the
    /// writer puts them.
    #[tokio::test]
    async fn the_hooks_listeners_and_functions_are_in_the_files_named_here() {
        let (app, _root) = crate::testing::app().await;
        let hooks = |code: &str| {
            doc! {
                "preHooks": [{ "_id": "h1", "name": "check it", "codeLanguage": "javascript", "hookCode": format!("{code} js") }],
                "postHooks": [{ "_id": "h2", "name": "audit", "hookCode": format!("{code} ts") }],
            }
        };
        for versions in [
            vec![{
                let mut one = doc! { "name": "Original", "version": "-1", "isActive": true, "apiCodeStr": "x" };
                one.extend(hooks("single"));
                Bson::Document(one)
            }],
            vec![version("first", "1", false, "a"), {
                let mut second = doc! { "name": "second", "version": "2", "isActive": true, "apiCodeStr": "b" };
                second.extend(hooks("many"));
                Bson::Document(second)
            }],
        ] {
            let row = doc! { "_id": "a1", "name": "orders", "functionBasicInfo": "info", "versions": versions.clone() };
            let fs = written(&app, SyncType::CustomApis, &row).await;
            let number = if versions.len() == 1 { "-1" } else { "2" };
            let word = if versions.len() == 1 { "single" } else { "many" };
            let version = versions.last().and_then(Bson::as_document).expect("a version");
            for (list, at, language) in [(List::Pre, 0, "js"), (List::Post, 0, "ts")] {
                let hook = version.get_array(list.key()).expect("hooks")[at].as_document().expect("a hook");
                let path = version_hook_file(&row, number, list, hook).expect("a file");
                assert_eq!(text(&fs, &path).as_deref(), Some(format!("{word} {language}").as_str()), "{path}");
            }
            let settings = settings_file(SyncType::CustomApis, &row).expect("the settings");
            assert_eq!(text(&fs, &settings).as_deref(), Some("info"), "{settings}");
        }

        let event = doc! {
            "_id": "e1", "name": "orders/created",
            "eventListeners": [
                { "_id": "l1", "name": "notify all", "codeLanguage": "javascript", "versions": [version("Original", "-1", true, "js code")] },
                { "_id": "l2", "name": "log", "versions": [version("first", "1", false, "a"), version("second", "2", true, "b")] },
            ],
        };
        let fs = written(&app, SyncType::Events, &event).await;
        for (at, code) in [(0, "js code"), (1, "b")] {
            let listener = event.get_array("eventListeners").expect("listeners")[at].as_document().expect("one");
            let path = listener_file(&event, listener).expect("a file");
            assert_eq!(text(&fs, &path).as_deref(), Some(code), "{path}");
        }

        let provider = doc! {
            "_id": "t1", "name": "tokens", "generatorType": "CUSTOM_TOKEN_GENERATOR", "codeLanguage": "typescript",
            "dbTokenGeneratorCode": "info", "customTokenGeneratorFunCode": "make", "customTokenValidatorFunCode": "check", "fieldsGeneratorFunCode": "fields",
        };
        let fs = written(&app, SyncType::AuthProviders, &provider).await;
        for (field, code) in [
            ("customTokenGeneratorFunCode", "make"),
            ("customTokenValidatorFunCode", "check"),
            ("fieldsGeneratorFunCode", "fields"),
        ] {
            let path = provider_function_file(&provider, field).expect("a file");
            assert_eq!(text(&fs, &path).as_deref(), Some(code), "{path}");
        }
        assert_eq!(provider_function_file(&provider, "other"), None);
        let basic = settings_file(SyncType::AuthProviders, &provider).expect("its Basic Info");
        assert_eq!(text(&fs, &basic).as_deref(), Some("info"), "{basic}");
    }

    /// The settings, the YAML of items and the files of hooks are named as the writer names them.
    #[tokio::test]
    async fn settings_yaml_and_hooks_are_named_as_the_writer_names_them() {
        let (app, _root) = crate::testing::app().await;
        for (kind, row, field) in [
            (
                SyncType::InstanceApiSettings,
                doc! { "_id": "s1", "name": "public orders", "instanceApiSettingCode": "code" },
                "instanceApiSettingCode",
            ),
            (
                SyncType::SystemApiSettings,
                doc! { "_id": "s2", "apiId": "GET_SECRET", "sysApiSettingCode": "code" },
                "sysApiSettingCode",
            ),
        ] {
            let fs = written(&app, kind, &row).await;
            let path = settings_file(kind, &row).expect("a file");
            assert_eq!(text(&fs, &path).as_deref(), Some("code"), "{field} {path}");
            let yaml = item_yaml_file(kind, &row).expect("a YAML");
            assert_eq!(text(&fs, &yaml).as_deref(), Some("the YAML"), "{yaml}\n{:?}", paths(&fs));
        }
        let class = doc! { "_id": "u1", "name": "Tax", "folderPath": "utils/", "versions": [version("Original", "-1", true, "x")] };
        let fs = written(&app, SyncType::UtilityClasses, &class).await;
        let yaml = item_yaml_file(SyncType::UtilityClasses, &class).expect("a YAML");
        assert_eq!(yaml, "src/utility_classes/utils---Tax/Tax.yaml");
        assert_eq!(text(&fs, &yaml).as_deref(), Some("the YAML"), "{yaml}");
        let group = doc! { "_id": "g1", "name": "Sales@team/eu" };
        let fs = written(&app, SyncType::Groups, &group).await;
        let yaml = item_yaml_file(SyncType::Groups, &group).expect("a YAML");
        assert_eq!(yaml, "src/groups/Salesteameu/Salesteameu.yaml");
        assert_eq!(text(&fs, &yaml).as_deref(), Some("the YAML"), "{yaml}");
        // A hook : its folder, the extension of TypeScript.
        assert_eq!(
            hook_code_file(SyncType::CollectionHooks, "Row_scope-orders", Some("javascript")),
            "src/collection_hooks/Row_scope-orders/Row_scope-orders.ts"
        );
        assert_eq!(hook_code_file(SyncType::InstanceHooks, "Audit", None), "src/instance_hooks/Audit/Audit.ts");
        assert_eq!(
            hook_yaml_file(SyncType::CollectionHooks, "Row_scope-orders"),
            "src/collection_hooks/Row_scope-orders/Row_scope-orders.yaml"
        );
    }
}
