//! The code is written to git in files of TypeScript, and read back from them.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use super::kinds::{REPO, SRC, SyncType};
use super::memfs::{MemFs, join};
use super::read::Reader;
use super::write::Writer;
use crate::app::App;
use crate::sites::models::Model;

/// An application which never reaches a database : writing and reading the files of an item asks none.
async fn app() -> (Arc<App>, tempfile::TempDir) {
    crate::testing::app().await
}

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

fn reader(app: &Arc<App>, fs: MemFs) -> Reader<'_> {
    super::read::for_revert(app, fs, &doc! { "_id": "u1" })
}

/// A custom API with one version and two hooks.
fn custom_api() -> Document {
    doc! {
        "_id": "a1",
        "name": "hello",
        "codeLanguage": "typescript",
        "functionBasicInfo": "export default {};",
        "apiDocs": "{}",
        "versions": [{
            "name": "Original", "version": "-1", "isActive": true,
            "apiCodeStr": "export default async () => 'hi';\n",
            "preHooks": [
                { "name": "check", "codeLanguage": "javascript", "hookCode": "export default async (g) => true;\n" },
                { "name": "audit", "hookCode": "export default async (g) => {};" },
            ],
            "postHooks": [],
        }],
    }
}

fn text(fs: &MemFs, path: &str) -> Option<String> {
    fs.read_text(&join(&[REPO, path]))
}

#[tokio::test]
async fn code_is_read_back_from_its_files() {
    let (app, _root) = app().await;
    let mut writer = writer(&app);
    let mut row = custom_api();
    let clone = row.clone();
    let dir = join(&[SRC, SyncType::CustomApis.folder(), "hello"]);
    writer
        .process_item(SyncType::CustomApis, Model::CustomApis, &dir, &mut row, "hello", &clone)
        .await
        .expect("written");
    // `row` is what the YAML of the item holds : no code.
    let main = join(&[REPO, SRC, SyncType::CustomApis.folder()]);
    let reader = reader(&app, writer.fs);
    let mut item = row.clone();
    reader.before(Model::CustomApis, &main, "hello", &mut item).expect("read");
    let version = item.get_array("versions").expect("versions")[0].as_document().cloned().expect("a version");
    assert_eq!(version.get_str("apiCodeStr").ok(), Some("export default async () => 'hi';\n"));
    let hooks = version.get_array("preHooks").expect("hooks");
    assert_eq!(
        hooks[0].as_document().and_then(|hook| hook.get_str("hookCode").ok()),
        Some("export default async (g) => true;\n")
    );
    assert_eq!(
        hooks[1].as_document().and_then(|hook| hook.get_str("hookCode").ok()),
        Some("export default async (g) => {};")
    );
    assert_eq!(item.get_str("codeLanguage").ok(), Some("typescript"));
}

/// Writes one item into a tree and gives the tree, with the row as the YAML keeps it.
async fn written(
    app: &Arc<App>,
    kind: SyncType,
    model: Model,
    folder: &str,
    mut row: Document,
) -> (MemFs, Document, String) {
    let mut writer = writer(app);
    let clone = row.clone();
    let dir = join(&[SRC, kind.folder(), folder]);
    writer.process_item(kind, model, &dir, &mut row, folder, &clone).await.expect("written");
    (writer.fs, row, dir)
}

#[tokio::test]
async fn settings_are_a_file_of_typescript() {
    let (app, _root) = app().await;
    // The settings of a table and of a system API, a schema : `.ts`, also for a row which
    // names a language (settings name none : one saved before they were TypeScript only can still carry it).
    for (kind, model, field, file) in [
        (SyncType::InstanceApiSettings, Model::InstanceApiSettings, "instanceApiSettingCode", "orders.config.ts"),
        (SyncType::SystemApiSettings, Model::SystemApiSettings, "sysApiSettingCode", "orders.config.ts"),
        (SyncType::Schemas, Model::Schemas, "propertiesCode", "orders.config.ts"),
    ] {
        for named in [None, Some("python")] {
            let mut row = doc! { "_id": "i1", "name": "orders", field: "the code" };
            if let Some(language) = named {
                row.insert("codeLanguage", language);
            }
            let (fs, kept, dir) = written(&app, kind, model, "orders", row).await;
            let files: Vec<&str> =
                fs.files().keys().filter_map(|path| path.strip_prefix(&format!("{REPO}/{dir}/"))).collect();
            assert_eq!(files, [file], "{named:?}");
            assert_eq!(text(&fs, &format!("{dir}/{file}")).as_deref(), Some("the code"), "{file}");
            assert!(kept.get(field).is_none(), "{field} is a file, not a value of the YAML");
            let mut item = kept;
            reader(&app, fs).before(model, &join(&[REPO, SRC, kind.folder()]), "orders", &mut item).expect("read");
            assert_eq!(item.get_str(field).ok(), Some("the code"), "{file}");
        }
        // A file of another language is no settings : it is not read in their place, and names no language.
        let stem = file.strip_suffix(".ts").unwrap_or(file);
        let main = join(&[REPO, SRC, kind.folder()]);
        let mut fs = MemFs::new();
        fs.write(&join(&[&main, "orders", "orders.yaml"]), "name: orders\n");
        fs.write(&join(&[&main, "orders", &format!("{stem}.py")]), "async def main(g):\n    return {}\n");
        let mut item = doc! { "name": "orders" };
        reader(&app, fs).before(model, &main, "orders", &mut item).expect("read");
        assert_eq!(item.get(field), Some(&Bson::Undefined), "{file}");
        assert!(item.get("codeLanguage").is_none(), "{file}");
    }
}

#[tokio::test]
async fn the_folder_of_an_item_is_its_name_as_every_tool_takes_a_folder() {
    let (app, _root) = app().await;
    let writer = writer(&app);
    for (model, row, folder, named) in [
        (Model::Schedulers, doc! { "name": "Daily report (EU)" }, "Daily_report_EU_", "Daily report (EU)"),
        (Model::CustomApis, doc! { "name": "orders@v2/list" }, "ordersv2list", "ordersv2list"),
        (Model::AmEvents, doc! { "name": "orders/created" }, "orders-created", "orders - created"),
        (
            Model::UtilityClasses,
            doc! { "name": "Formatter", "folderPath": "lib/text" },
            "lib-text--Formatter",
            "lib - text -- Formatter",
        ),
        (Model::SystemApiSettings, doc! { "apiId": "ENCRYPT_DATA" }, "ENCRYPT_DATA", "ENCRYPT_DATA"),
        (Model::Groups, doc! { "name": "" }, "", ""),
    ] {
        let (written, _) = writer.folder_and_yaml_name(model, &mut row.clone()).await.expect("a folder");
        assert_eq!(written, folder, "{row}");
        assert!(!written.contains(' '), "{written}");
        // What a repository written before has as the folder of the row.
        let (before, _) = writer.name_and_yaml_name(model, &mut row.clone()).await.expect("a name");
        assert_eq!(before, named, "{row}");
    }
}

#[tokio::test]
async fn the_files_of_an_item_with_a_name_of_many_words_are_named_as_its_folder() {
    let (app, _root) = app().await;
    let mut writer = writer(&app);
    let mut row = doc! {
        "_id": "s1", "name": "Daily report", "codeLanguage": "typescript",
        "versions": [
            { "name": "first try", "version": "1", "isActive": false, "apiCodeStr": "one", "preHooks": [], "postHooks": [] },
            { "name": "Original", "version": "-1", "isActive": true, "apiCodeStr": "two", "preHooks": [{ "name": "double it", "hookCode": "hook" }], "postHooks": [] },
        ],
    };
    let clone = row.clone();
    let (folder, _) = writer.folder_and_yaml_name(Model::Schedulers, &mut row.clone()).await.expect("a folder");
    let dir = join(&[SRC, SyncType::Schedulers.folder(), &folder]);
    writer
        .process_item(SyncType::Schedulers, Model::Schedulers, &dir, &mut row, &folder, &clone)
        .await
        .expect("written");
    assert_eq!(dir, "src/schedulers/Daily_report");
    assert_eq!(text(&writer.fs, &format!("{dir}/versions/1/first_try.ts")).as_deref(), Some("one"));
    assert_eq!(text(&writer.fs, &format!("{dir}/versions/-1/Daily_report.ts")).as_deref(), Some("two"));
    assert_eq!(text(&writer.fs, &format!("{dir}/versions/-1/pre-hooks/double_it.ts")).as_deref(), Some("hook"));
    let spaces: Vec<&String> = writer.fs.files().keys().filter(|path| path.contains(' ')).collect();
    assert!(spaces.is_empty(), "{spaces:?}");
    // Read back by the names the YAML keeps : the names themselves are not changed.
    let mut item = row.clone();
    assert_eq!(item.get_str("name").ok(), Some("Daily report"));
    reader(&app, writer.fs)
        .before(Model::Schedulers, &join(&[REPO, SRC, SyncType::Schedulers.folder()]), &folder, &mut item)
        .expect("read");
    let versions = item.get_array("versions").expect("versions");
    assert_eq!(versions[0].as_document().and_then(|version| version.get_str("apiCodeStr").ok()), Some("one"));
    let second = versions[1].as_document().expect("a version");
    assert_eq!(second.get_str("apiCodeStr").ok(), Some("two"));
    assert_eq!(
        second
            .get_array("preHooks")
            .ok()
            .and_then(|hooks| hooks[0].as_document())
            .and_then(|hook| hook.get_str("hookCode").ok()),
        Some("hook")
    );
}

#[tokio::test]
async fn a_repository_written_before_is_read_by_the_names_it_has() {
    let (app, _root) = app().await;
    // `src/Schedulers/Daily report/Daily report.ts`, a hook named with spaces, a listener in a folder with spaces.
    let main = join(&[REPO, SRC, SyncType::Schedulers.name()]);
    let mut fs = MemFs::new();
    fs.write(&join(&[&main, "Daily report", "Daily report.yaml"]), "name: Daily report\n");
    fs.write(&join(&[&main, "Daily report", "Daily report.ts"]), "code of before");
    fs.write(&join(&[&main, "Daily report", "pre-hooks", "double it.ts"]), "hook of before");
    let events = join(&[REPO, SRC, SyncType::Events.name()]);
    fs.write(&join(&[&events, "orders - created", "orders - created.yaml"]), "name: orders/created\n");
    fs.write(&join(&[&events, "orders - created", "listeners", "send a mail", "send a mail.ts"]), "listener of before");
    assert_eq!(super::kinds::folder_in(&fs, SyncType::Schedulers), "Schedulers");
    let reader = reader(&app, fs);
    let mut item = doc! { "name": "Daily report", "versions": [{ "name": "Original", "version": "-1", "isActive": true, "preHooks": [{ "name": "double it" }], "postHooks": [] }] };
    reader.before(Model::Schedulers, &main, "Daily report", &mut item).expect("read");
    let version = item.get_array("versions").expect("versions")[0].as_document().cloned().expect("a version");
    assert_eq!(version.get_str("apiCodeStr").ok(), Some("code of before"));
    assert_eq!(
        version
            .get_array("preHooks")
            .ok()
            .and_then(|hooks| hooks[0].as_document())
            .and_then(|hook| hook.get_str("hookCode").ok()),
        Some("hook of before")
    );
    let mut event = doc! { "name": "orders/created", "eventListeners": [{ "name": "send a mail", "versions": [{ "name": "Original", "version": "-1", "isActive": true }] }] };
    reader.before(Model::AmEvents, &events, "orders - created", &mut event).expect("read");
    let listener = event.get_array("eventListeners").expect("listeners")[0].as_document().cloned().expect("a listener");
    assert_eq!(
        listener
            .get_array("versions")
            .ok()
            .and_then(|versions| versions[0].as_document())
            .and_then(|version| version.get_str("apiCodeStr").ok()),
        Some("listener of before")
    );
}

#[tokio::test]
async fn a_version_of_before_put_where_the_item_is_today_is_read_by_its_one_yaml() {
    let (app, _root) = app().await;
    // What a revert to an old commit makes : the files of `src/Test cases/Orders are listed` in `src/test_cases/Orders_are_listed`.
    let main = join(&[REPO, SRC, SyncType::TestCases.folder()]);
    let mut fs = MemFs::new();
    fs.write(&join(&[&main, "Orders_are_listed", "Orders are listed.yaml"]), "name: Orders are listed\n");
    fs.write(&join(&[&main, "Orders_are_listed", "Orders are listed.ts"]), "the test of before");
    let mut item = doc! { "name": "Orders are listed" };
    reader(&app, fs).before(Model::AmTestCases, &main, "Orders_are_listed", &mut item).expect("read");
    assert_eq!(item.get_str("testCaseCode").ok(), Some("the test of before"));
}

/// What a pull reads is what was pushed : nothing appears which was not there, nothing which was there goes.
#[tokio::test]
async fn an_api_without_documentation_has_no_file_of_it() {
    let (app, _root) = app().await;
    let main = join(&[REPO, SRC, SyncType::CustomApis.folder()]);
    let api = |docs: Option<Bson>| {
        let mut row = custom_api();
        row.remove("apiDocs");
        if let Some(docs) = docs {
            row.insert("apiDocs", docs);
        }
        row
    };
    // No documentation, in each way a row can have none : no file, and nothing read back.
    for none in [None, Some(Bson::Null), Some(Bson::Undefined)] {
        let (fs, kept, dir) = written(&app, SyncType::CustomApis, Model::CustomApis, "hello", api(none.clone())).await;
        assert_eq!(text(&fs, &format!("{dir}/hello.docs.json")), None, "{none:?}");
        let mut item = kept;
        reader(&app, fs).before(Model::CustomApis, &main, "hello", &mut item).expect("read");
        assert_eq!(item.get("apiDocs"), Some(&Bson::Undefined), "{none:?}");
    }
    // Documentation, an empty one too, is the file as it is.
    for docs in ["", "{}", "[{\"insert\":\"undefined\"}]"] {
        let (fs, kept, dir) =
            written(&app, SyncType::CustomApis, Model::CustomApis, "hello", api(Some(Bson::String(docs.to_owned()))))
                .await;
        assert_eq!(text(&fs, &format!("{dir}/hello.docs.json")).as_deref(), Some(docs));
        let mut item = kept;
        reader(&app, fs).before(Model::CustomApis, &main, "hello", &mut item).expect("read");
        assert_eq!(item.get_str("apiDocs").ok(), Some(docs));
    }
    // A repository written before has the text `undefined` in the file of an API which had none.
    for old in ["undefined", "null", " undefined\n"] {
        let (mut fs, kept, dir) = written(&app, SyncType::CustomApis, Model::CustomApis, "hello", api(None)).await;
        fs.write(&join(&[REPO, &dir, "hello.docs.json"]), old);
        let mut item = kept;
        reader(&app, fs).before(Model::CustomApis, &main, "hello", &mut item).expect("read");
        assert_eq!(item.get("apiDocs"), Some(&Bson::Undefined), "{old:?}");
    }
}

#[tokio::test]
async fn the_code_of_a_web_socket_event_comes_back_with_its_versions() {
    let (app, _root) = app().await;
    let main = join(&[REPO, SRC, SyncType::EventsWs.folder()]);
    let check = "async function main(g) { return { canConnect: true }; }\nmodule.exports = main;";
    let row = doc! {
        "_id": "w1", "name": "orders", "idGit": "orders", "apiCategory": "WEB_SOCKET_EVENT",
        "canUserConnectViaWSCode": check, "canUserConnectViaWSCodeJS": "compiled", "canUserConnectViaWSCodeMap": "{}",
        "versions": [{ "name": "Original", "version": "-1", "isActive": true, "apiCodeStr": check, "preHooks": [], "postHooks": [] }],
    };
    let (fs, kept, dir) = written(&app, SyncType::EventsWs, Model::WebSocketEvents, "orders", row).await;
    assert_eq!(text(&fs, &format!("{dir}/orders.ts")).as_deref(), Some(check));
    assert!(kept.get("canUserConnectViaWSCode").is_none(), "the code is a file, not a value of the YAML");
    // Read back, the event has its code again : the save compiles it, and who connects is checked.
    let mut item = kept;
    reader(&app, fs).before(Model::WebSocketEvents, &main, "orders", &mut item).expect("read");
    assert_eq!(item.get_str("canUserConnectViaWSCode").ok(), Some(check));

    // Several versions : the code of the event is the one of the version in use.
    let row = doc! {
        "_id": "w2", "name": "stock", "idGit": "stock",
        "versions": [
            { "name": "first", "version": "1", "isActive": false, "apiCodeStr": "first", "preHooks": [], "postHooks": [] },
            { "name": "second", "version": "2", "isActive": true, "apiCodeStr": "second", "preHooks": [], "postHooks": [] },
        ],
    };
    let (fs, kept, _) = written(&app, SyncType::EventsWs, Model::WebSocketEvents, "stock", row).await;
    let mut item = kept;
    reader(&app, fs).before(Model::WebSocketEvents, &main, "stock", &mut item).expect("read");
    assert_eq!(item.get_str("canUserConnectViaWSCode").ok(), Some("second"));

    // An event without code stays one.
    let (fs, kept, _) = written(
        &app,
        SyncType::EventsWs,
        Model::WebSocketEvents,
        "plain",
        doc! { "_id": "w3", "name": "plain", "idGit": "plain", "versions": [] },
    )
    .await;
    let mut item = kept;
    reader(&app, fs).before(Model::WebSocketEvents, &main, "plain", &mut item).expect("read");
    assert!(item.get("canUserConnectViaWSCode").is_none());
}

#[test]
fn the_code_in_use_is_the_active_version_then_the_original_then_the_first() {
    let version = |number: &str, active: bool, code: &str| {
        Bson::Document(doc! { "version": number, "isActive": active, "apiCodeStr": code })
    };
    let of = |versions: Vec<Bson>| {
        super::read::code_in_use(&doc! { "versions": versions })
            .map(|code| code.as_str().unwrap_or_default().to_owned())
    };
    assert_eq!(of(vec![version("-1", false, "original"), version("2", true, "active")]).as_deref(), Some("active"));
    assert_eq!(of(vec![version("2", false, "other"), version("-1", false, "original")]).as_deref(), Some("original"));
    assert_eq!(of(vec![version("2", false, "first"), version("3", false, "next")]).as_deref(), Some("first"));
    assert_eq!(of(vec![version("-1", true, "")]), None, "a version without code is no code");
    assert_eq!(of(Vec::new()), None);
    assert_eq!(super::read::code_in_use(&doc! { "name": "x" }), None);
}

#[tokio::test]
async fn a_function_of_a_token_generator_which_has_no_code_stays_without() {
    let (app, _root) = app().await;
    let main = join(&[REPO, SRC, SyncType::AuthProviders.folder()]);
    // A generator of users of a table : the file of its fields is there to be written in, and holds nothing.
    let row =
        doc! { "_id": "t1", "name": "logins", "generatorType": "DB_TOKEN_GENERATOR", "dbTokenGeneratorCode": "info" };
    let (fs, kept, dir) = written(&app, SyncType::AuthProviders, Model::TokenGenerators, "logins", row).await;
    assert_eq!(text(&fs, &format!("{dir}/logins.fg.ts")).as_deref(), Some(""));
    let mut item = kept;
    reader(&app, fs).before(Model::TokenGenerators, &main, "logins", &mut item).expect("read");
    assert_eq!(item.get_str("dbTokenGeneratorCode").ok(), Some("info"));
    assert!(item.get("fieldsGeneratorFunCode").is_none(), "an empty file is no code");

    // The same for the functions of a custom generator which were never written.
    let row = doc! { "_id": "t2", "name": "custom", "generatorType": "CUSTOM_TOKEN_GENERATOR", "dbTokenGeneratorCode": "info", "customTokenGeneratorFunCode": "make" };
    let (fs, kept, _) = written(&app, SyncType::AuthProviders, Model::TokenGenerators, "custom", row).await;
    let mut item = kept;
    reader(&app, fs).before(Model::TokenGenerators, &main, "custom", &mut item).expect("read");
    assert_eq!(item.get_str("customTokenGeneratorFunCode").ok(), Some("make"));
    assert!(item.get("customTokenValidatorFunCode").is_none() && item.get("fieldsGeneratorFunCode").is_none());
}

#[test]
fn the_moment_of_a_password_is_the_one_the_repository_says() {
    use super::read::password_moment;
    let date = Bson::DateTime(bson::DateTime::from_millis(1_791_080_503_959));
    // As the YAML has it (a text), or as a row has it (a date).
    assert_eq!(password_moment(Some(&Bson::String("2026-10-04T02:21:43.959Z".to_owned()))), Some(date.clone()));
    assert_eq!(password_moment(Some(&date)), Some(date));
    // No moment, or what is no date : the save keeps the moment it made.
    for none in [
        None,
        Some(Bson::Null),
        Some(Bson::Undefined),
        Some(Bson::String(String::new())),
        Some(Bson::String("soon".to_owned())),
        Some(Bson::Int32(5)),
    ] {
        assert_eq!(password_moment(none.as_ref()), None, "{none:?}");
    }
}
