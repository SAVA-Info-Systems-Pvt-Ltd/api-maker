//! A fix said as a change of the repository makes what its button makes. On a real MongoDB (`AM_TEST_MONGODB` and
//! `AM_TEST_REDIS`), for each kind of fix : the repository of the account is written from the database, the change
//! the report says (`repository` of the action) is made in its files as a person or an AI agent makes it, then the
//! button of the same fix is pressed and the repository is written again. Both have the same files, with the same
//! code and the same keys : only the ids a save gives a new item (`_id`, `guid`) are left aside.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use bson::{Bson, Document, doc};

use super::{Model, Operation, apply, model_call, shown};
use crate::app::collection;
use crate::git::hooks::List;
use crate::git::kinds::{REPO, SyncType};
use crate::git::memfs::{MemFs, join};
use crate::git::write::{Writer, lean_document};
use crate::security::{fix_templates, scan};

/// The parts of the repository the fixes change.
const PARTS: [SyncType; 9] = [
    SyncType::Groups,
    SyncType::InstanceHooks,
    SyncType::DatabaseHooks,
    SyncType::CollectionHooks,
    SyncType::InstanceApiHooks,
    SyncType::InstanceApiSettings,
    SyncType::SystemApiSettings,
    SyncType::CustomApis,
    SyncType::AuthProviders,
];

/// The repository of the account, as a commit writes it now.
async fn written(app: &Arc<crate::app::App>, user: &Document) -> MemFs {
    let mut writer = Writer {
        app,
        fs: MemFs::new(),
        status: HashMap::new(),
        user: lean_document(user.clone()),
        admin: Document::new(),
        old_admin_user: None,
    };
    for part in PARTS {
        writer.write_kind(part, None).await.unwrap_or_else(|thrown| panic!("{part:?} is written : {thrown:?}"));
    }
    writer.fs
}

fn text(change: &Document, name: &str) -> String {
    change.get_str(name).unwrap_or_default().to_owned()
}

fn number(change: &Document, name: &str) -> usize {
    change.get(name).and_then(am_value::js::value::as_number).map_or(0, |number| {
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a line of a file")]
        let number = number as usize;
        number
    })
}

/// The YAML of a file as a document.
fn yaml_of_file(fs: &MemFs, path: &str) -> Document {
    let text = fs.read_text(path).unwrap_or_else(|| panic!("{path} is there"));
    match am_value::yaml_parse::parse_or_empty(&text) {
        Bson::Document(yaml) => yaml,
        other => panic!("{path} is a YAML object : {other}"),
    }
}

/// The document a dotted key (`apisRegex.allInstances`) is in, made when it is not there, and the last name.
fn parent_of<'a>(yaml: &'a mut Document, key: &'a str) -> (&'a mut Document, &'a str) {
    let mut names: Vec<&str> = key.split('.').collect();
    let last = names.pop().unwrap_or_default();
    let mut at = yaml;
    for name in names {
        if !matches!(at.get(name), Some(Bson::Document(_))) {
            at.insert(name, Document::new());
        }
        at = at.get_document_mut(name).expect("a document");
    }
    (at, last)
}

/// The repository with the change of a fix made by hand, as its words say it : files written, lines replaced
/// (only where the lines it names are), keys of YAML set, values added to lists or taken out.
fn made_by_hand(before: &MemFs, repository: &Document) -> MemFs {
    let mut fs = before.clone();
    for change in repository.get_array("changes").expect("changes").iter().filter_map(Bson::as_document) {
        let path = join(&[REPO, &text(change, "file")]);
        match change.get_str("change").unwrap_or_default() {
            "CREATE" | "REPLACE" => fs.write(&path, text(change, "content")),
            "DELETE" => fs.remove_all(&path),
            "EDIT" => {
                let file = fs.read_text(&path).unwrap_or_else(|| panic!("{path} is there to change : {change}"));
                let mut lines: Vec<&str> = file.split('\n').collect();
                let (from, count) = (number(change, "line") - 1, number(change, "lines"));
                assert_eq!(lines[from..from + count].join("\n"), text(change, "before"), "the lines named : {change}");
                let after = text(change, "after");
                let new: Vec<&str> =
                    if number(change, "newLines") == 0 { Vec::new() } else { after.split('\n').collect() };
                assert_eq!(new.len(), number(change, "newLines"), "{change}");
                lines.splice(from..from + count, new);
                fs.write(&path, lines.join("\n"));
            }
            kind @ ("SET" | "ADD" | "REMOVE") => {
                let mut yaml = yaml_of_file(&fs, &path);
                let key = text(change, "key");
                let (parent, last) = parent_of(&mut yaml, &key);
                if kind == "SET" {
                    parent.insert(last, change.get("value").cloned().unwrap_or(Bson::Null));
                } else {
                    let values = change.get_array("values").expect("values").clone();
                    let mut list = parent.get_array(last).cloned().unwrap_or_default();
                    if kind == "ADD" {
                        for value in values {
                            if !list.contains(&value) {
                                list.push(value);
                            }
                        }
                    } else {
                        list.retain(|value| !values.contains(value));
                    }
                    parent.insert(last, list);
                }
                fs.write(&path, crate::git::write::yaml_of(crate::sorting::sorted(&Bson::Document(yaml), None)));
            }
            other => panic!("a change of no kind : {other}"),
        }
    }
    fs
}

/// A file as it is compared : YAML without the ids a save gives a new item, and with the list of a hook said one way
/// (`pre` and `pre-hooks` alike) ; any other file as it is.
fn compared(fs: &MemFs, path: &str) -> Option<String> {
    let text = fs.read_text(path)?;
    if !path.ends_with(".yaml") {
        return Some(text);
    }
    let mut yaml = yaml_of_file(fs, path);
    for id in ["_id", "guid"] {
        yaml.remove(id);
    }
    if let Some(list) = yaml.get("hookType").and_then(List::of_hook_type) {
        yaml.insert("hookType", list.hook_type());
    }
    Some(am_value::json::to_string(&crate::sorting::sorted(&Bson::Document(yaml), None)))
}

/// The keys of the open findings.
fn open_findings(report: &Document) -> Vec<String> {
    let findings = report.get_array("findings").expect("findings").iter().filter_map(Bson::as_document);
    findings
        .filter(|finding| finding.get_str("status").ok() == Some("OPEN"))
        .map(|finding| shown(finding, "key"))
        .collect()
}

/// The open finding of a key, or the first open one of a type.
fn finding_of(report: &Document, named: &str) -> Document {
    report
        .get_array("findings")
        .expect("findings")
        .iter()
        .filter_map(Bson::as_document)
        .filter(|finding| finding.get_str("status").ok() != Some("FIXED"))
        .find(|finding| finding.get_str("key").ok() == Some(named) || finding.get_str("type").ok() == Some(named))
        .cloned()
        .unwrap_or_else(|| panic!("{named} is open in the report"))
}

/// Presses a fix of a finding after its change is made by hand, and compares the two repositories. Gives the report
/// of the scan which followed, and what the change of the fix said.
async fn press(
    app: &Arc<crate::app::App>,
    user: &Arc<Document>,
    report: &Document,
    named: &str,
    kind: &str,
    label: Option<&str>,
) -> (Document, Document) {
    let finding = finding_of(report, named);
    let action = finding
        .get_array("actions")
        .expect("actions")
        .iter()
        .filter_map(Bson::as_document)
        .find(|action| {
            action.get_str("kind").ok() == Some(kind)
                && label.is_none_or(|label| action.get_str("label").ok() == Some(label))
        })
        .cloned()
        .unwrap_or_else(|| panic!("{named} offers {kind} : {finding}"));
    let repository = action.get_document("repository").unwrap_or_else(|_| panic!("{kind} says its change : {action}"));
    assert!(
        repository.get_array("changes").is_ok_and(|changes| !changes.is_empty()),
        "{kind} of {named} changes files : {repository}"
    );
    let before = written(app, user).await;
    let by_hand = made_by_hand(&before, repository);
    let asked = doc! {
        "findingKey": shown(&finding, "key"),
        "kind": kind,
        "params": action.get_document("params").cloned().unwrap_or_default(),
    };
    let answer = apply(app, user, "tester", &asked).await.expect("applied");
    let record = answer.get_document("record").expect("a record");
    assert_eq!(record.get_bool("success").ok(), Some(true), "{kind} of {named} : {record}");
    let after = written(app, user).await;
    let paths: BTreeSet<&String> =
        before.files().keys().chain(by_hand.files().keys()).chain(after.files().keys()).collect();
    let mut changed = 0;
    for path in paths {
        let (hand, button) = (compared(&by_hand, path), compared(&after, path));
        assert_eq!(
            hand,
            button,
            "{kind} of {named} : {path}\n--- before :\n{:?}\n--- by hand :\n{:?}\n--- by the button :\n{:?}",
            before.read_text(path),
            by_hand.read_text(path),
            after.read_text(path)
        );
        changed += usize::from(compared(&before, path) != button);
    }
    assert!(changed > 0, "{kind} of {named} changes the repository");
    (answer.get_document("report").expect("the report of the scan after it").clone(), repository.clone())
}

/// The settings of a collection which ask for the person token of `customers_token`.
fn settings(collection: &str, account: &str) -> Document {
    let code = format!(
        "import * as T from 'types';\n\nlet settings: T.IInstanceApiSettingsTypes = {{\n    name: '{collection}',\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,\n    authProviders: ['customers_token'],\n}};\nmodule.exports = settings;"
    );
    doc! {
        "name": collection, "instanceName": "mongodb", "databaseName": "shop", "collectionName": collection,
        "apiId": "__COLLECTION_SETTINGS__", "instanceApiSettingCode": code, "user": account, "active": true,
    }
}

/// A hook of a collection, as the panel saves one.
fn hooks(collection: &str, account: &str, hook: Document) -> Document {
    doc! {
        "instanceName": "mongodb", "databaseName": "shop", "collectionName": collection, "user": account, "active": true,
        "preHooks": [hook], "postHooks": [],
    }
}

/// The row scoping hook of the report for a collection of the test.
fn scoping(guard_internal_calls: bool) -> String {
    fix_templates::row_scope_hook_code(&fix_templates::RowScopeHook {
        level: "COLLECTION".to_owned(),
        owner_column: "customer_id".to_owned(),
        identity: "authAMDB".to_owned(),
        identity_field: "_id".to_owned(),
        deny_unscopable_apis: true,
        stamp_owner_on_writes: true,
        guard_internal_calls,
        generated_at: Some(0),
        ..fix_templates::RowScopeHook::default()
    })
    .trim()
    .to_owned()
}

#[tokio::test]
#[expect(clippy::too_many_lines, reason = "one account, and every kind of fix pressed on it in turn")]
async fn a_fix_made_in_the_repository_is_the_one_its_button_makes() {
    let Some((app, _root)) = crate::testing::installation("security_fix_parity").await else { return };
    let person = crate::testing::person(&app, "ADMIN", "owner@shop.io", "secret-1").await;
    let account = person.get_str("_id").expect("an id").to_owned();
    let user_id = bson::oid::ObjectId::parse_str(&account).expect("an id");
    let kept = |name: &str| app.meta.database().collection::<Document>(name);
    let user =
        Arc::new(kept(collection::USERS).find_one(doc! { "_id": user_id }).await.expect("read").expect("the person"));
    kept(collection::INSTANCES)
        .insert_one(doc! { "user": user_id, "active": true, "name": "mongodb", "type": "MONGO_DB" })
        .await
        .expect("kept");
    // The tables, as their schemas describe them : the users table, and tables whose rows belong to its persons.
    let owned =
        doc! { "customer_id": { "__type": "objectId", "collection": "customers" }, "amount": { "__type": "number" } };
    for (table, properties) in [
        (
            "customers",
            doc! { "email": { "__type": "string" }, "password": { "__type": "string" }, "account_number": { "__type": "string", "validations": { "unique": true } } },
        ),
        ("orders", owned.clone()),
        ("invoices", owned.clone()),
        ("payments", owned.clone()),
        ("shipments", owned.clone()),
        ("refunds", owned.clone()),
        ("tickets", doc! { "account_number": { "__type": "string" }, "subject": { "__type": "string" } }),
    ] {
        let schema = doc! { "user": user_id, "active": true, "instanceName": "mongodb", "databaseName": "shop", "collectionName": table, "properties": properties };
        kept(collection::SCHEMAS).insert_one(schema).await.expect("kept");
    }
    // Another database, whose settings ask for the person token of all its tables : one of them has no settings of its own.
    let notes = doc! { "user": user_id, "active": true, "instanceName": "mongodb", "databaseName": "crm", "collectionName": "notes", "properties": { "customer_id": { "__type": "objectId", "collection": "customers", "database": "shop" }, "words": { "__type": "string" } } };
    kept(collection::SCHEMAS).insert_one(notes).await.expect("kept");
    // The persons sign in with the token of the users table.
    let provider_code = "import * as T from 'types';\n\nlet dbTokenGenerator: T.IAuthTokenAMDB = {\n    name: 'customers_token',\n    instance: 'mongodb',\n    database: 'shop',\n    collection: 'customers',\n    usernameColumn: 'email',\n    passwordColumn: 'password',\n    expiresInSeconds: 3600,\n};\nmodule.exports = dbTokenGenerator;";
    let fields = "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    return {};\n}\nmodule.exports = main;";
    let provider = doc! {
        "name": "customers_token", "generatorType": "DB_TOKEN_GENERATOR", "dbTokenGeneratorCode": provider_code,
        "fieldsGeneratorFunCode": fields, "codeLanguage": "typescript", "user": &account, "active": true,
    };
    model_call(&app, Model::TokenGenerators, Operation::Create, None, provider).await.expect("the provider is saved");
    // A group which reaches everything, with a sensitive system API ; another one, which reaches nothing.
    let group = doc! {
        "name": "app", "user": &account, "active": true,
        "apisRegex": {
            "allInstances": true, "allDatabases": false, "allCollections": false, "allInstanceApis": false,
            "allFields": true, "allCustomApis": false, "allSystemApis": false,
            "allWebSocketEvents": false,
        },
        "queryParams": {
            "instanceNames": [], "databaseNames": [], "collectionNames": [], "supportedApiNames": [], "fields": [],
            "customApiNames": [], "systemApiNames": ["EXECUTE_PLAIN_QUERY", "HASH_DATA"],
            "webSocketEventNames": [],
        },
    };
    model_call(&app, Model::Groups, Operation::Create, None, group).await.expect("the group is saved");
    model_call(
        &app,
        Model::Groups,
        Operation::Create,
        None,
        doc! { "name": "other", "user": &account, "active": true },
    )
    .await
    .expect("the other group is saved");
    // A third one nobody has.
    let old = doc! { "name": "old", "user": &account, "active": true, "apisRegex": { "allInstances": true } };
    model_call(&app, Model::Groups, Operation::Create, None, old).await.expect("the group of nobody is saved");
    let api_user =
        doc! { "user": user_id, "active": true, "name": "shop", "username": "shop", "groupNames": ["app", "other"] };
    kept(collection::API_USERS).insert_one(api_user).await.expect("kept");
    // The tables which ask for the person token, with their hooks : one switched off, one for another group only and
    // without the guard of the internal calls, one which scopes get-all only.
    for table in ["orders", "payments", "shipments", "refunds", "tickets"] {
        model_call(&app, Model::InstanceApiSettings, Operation::Create, None, settings(table, &account))
            .await
            .unwrap_or_else(|refused| panic!("the settings of {table} : {refused}"));
    }
    let of_database = settings("crm", &account);
    let of_database = {
        let mut of = of_database;
        for name in ["collectionName", "apiId"] {
            of.insert(name, "__DATABASE_SETTINGS__");
        }
        of.insert("databaseName", "crm");
        of
    };
    model_call(&app, Model::InstanceApiSettings, Operation::Create, None, of_database)
        .await
        .expect("the settings of crm");
    let hook = |name: &str, code: &str, active: bool| {
        doc! { "_id": bson::oid::ObjectId::new().to_hex(), "name": name, "hookCode": code, "isActive": active, "hookType": "pre-hooks", "codeLanguage": "typescript", "runOnNativeProcess": false }
    };
    let partial = "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    if (!g.req.isApiRequestFromUser) return;\n    g.req.query.find = { $and: [g.req.query.find || {}, { customer_id: g.req.auth.authAMDB._id }] };\n}\nmodule.exports = main;";
    let mut gated = hook("Scope shipments", &scoping(false), true);
    gated.insert("groupNames", vec!["other"]);
    for (table, one) in [
        ("payments", hook("Row scope - payments", &scoping(true), false)),
        ("shipments", gated),
        ("refunds", hook("Mine only", partial, true)),
    ] {
        model_call(&app, Model::CollectionHooks, Operation::Create, None, hooks(table, &account, one))
            .await
            .unwrap_or_else(|refused| panic!("the hooks of {table} : {refused}"));
    }
    // A public system API, and a public custom API which turns the checks of TLS off.
    let system_code = "import * as T from 'types';\nlet systemApi: T.ISystemApiSettingsTypes = {\n    enableCaching: false,\n    acceptOnlyEncryptedData: false,\n    apiAccessType: T.EAPIAccessType.IS_PUBLIC,\n};\nmodule.exports = systemApi;";
    let system = doc! { "apiId": "ENCRYPT_DATA", "sysApiSettingCode": system_code, "user": &account, "active": true };
    model_call(&app, Model::SystemApiSettings, Operation::Create, None, system).await.expect("the system API settings");
    let basic_info = "import * as T from 'types';\n\nlet customApi: T.ICustomApiSettingsTypes = {\n    name: 'orders_report',\n    requestMethod: T.ERequestMethod.POST,\n    path: '/orders-report',\n    apiAccessType: T.EAPIAccessType.IS_PUBLIC,\n};\nmodule.exports = customApi;";
    let code = "module.exports = async (g: any) => {\n    const options = {\n        url: 'https://partner.example/orders',\n        rejectUnauthorized: false,\n    };\n    return options;\n};";
    let api = doc! { "name": "orders_report", "functionBasicInfo": basic_info, "functionCode": code, "user": &account, "active": true };
    model_call(&app, Model::CustomApis, Operation::Create, None, api).await.expect("the custom API is saved");

    let report = scan::scan(&app, &user, "tester", Some(&doc! { "includeLiveCatalog": false }), Vec::new(), &doc! {})
        .await
        .expect("a scan")
        .report;

    // Each kind of fix, made by hand and by its button : the same repository.
    let (report, deleted) = press(&app, &user, &report, "GROUP_UNUSED|old", "DELETE_GROUP", None).await;
    assert_eq!(
        text(deleted.get_array("changes").expect("changes")[0].as_document().expect("a change"), "change"),
        "DELETE"
    );
    let (report, revoked) = press(&app, &user, &report, "GROUP_DANGEROUS_SYSTEM_API|app", "REVOKE_GRANT", None).await;
    assert_eq!(revoked.get_array("changes").map(Vec::len).ok(), Some(1), "{revoked}");
    let (report, off) = press(&app, &user, &report, "GROUP_ALL_FIELDS|app", "NARROW_GROUP", None).await;
    assert_eq!(off.get_array("changes").map(Vec::len).ok(), Some(1), "one flag off : {off}");
    let (report, frozen) = press(
        &app,
        &user,
        &report,
        "GROUP_ALL_INSTANCES|app",
        "NARROW_GROUP",
        Some("Freeze to an explicit allow-list"),
    )
    .await;
    let added: usize = frozen
        .get_array("changes")
        .expect("changes")
        .iter()
        .filter_map(Bson::as_document)
        .filter(|change| change.get_str("key").ok() == Some("queryParams.supportedApiNames"))
        .map(|change| change.get_array("values").map(Vec::len).unwrap_or_default())
        .sum();
    assert_eq!(added, 8 * crate::security::all_instance_api_ids().len(), "every API of the 8 tables : {frozen}");
    let (report, _) = press(&app, &user, &report, "SYSTEM_API_PUBLIC|ENCRYPT_DATA", "REQUIRE_TOKEN_ACCESS", None).await;
    let (report, fixed) = press(&app, &user, &report, "CODE_TLS_VERIFY_DISABLED", "APPLY_CODE_FIX", None).await;
    let edit = fixed.get_array("changes").expect("changes")[0].as_document().expect("a change").clone();
    assert_eq!(
        (edit.get_str("file").ok(), edit.get_i64("line").ok()),
        (Some("src/custom_apis/orders_report/orders_report.ts"), Some(4)),
        "{edit}"
    );
    let (report, _) =
        press(&app, &user, &report, "CUSTOM_API_PUBLIC|orders_report", "REQUIRE_TOKEN_ACCESS", None).await;
    // Whose the rows are, in new settings which go on asking for the person token as the ones of the database do.
    let (report, owned) =
        press(&app, &user, &report, "ROW_SCOPE_MISSING|mongodb:crm:notes", "SET_ROW_ACCESS", None).await;
    let written = owned.get_array("changes").expect("changes")[1]
        .as_document()
        .map(|change| text(change, "content"))
        .expect("the settings");
    assert!(written.contains("authProviders: ['customers_token'], // as its database"), "{written}");
    assert!(written.contains("rowOwner: { column: 'customer_id', identity: 'authAMDB._id' },"), "{written}");
    let stored =
        kept(collection::INSTANCE_API_SETTINGS).find_one(doc! { "name": "notes" }).await.expect("read").expect("saved");
    assert_eq!(
        (stored.get_str("rowAccess").ok(), stored.get_str("apiAccessType").ok()),
        (Some("owner"), Some("TOKEN_ACCESS")),
        "{stored}"
    );
    assert!(
        !open_findings(&report).iter().any(|key| key.starts_with("ROW_SCOPE_MISSING|mongodb:crm")),
        "{:?}",
        open_findings(&report)
    );
    let (report, _) =
        press(&app, &user, &report, "ROW_SCOPE_NO_PERSON_TOKEN|mongodb:shop:invoices", "REQUIRE_PERSON_TOKEN", None)
            .await;
    // Into settings which are there : what they said stays. Then the columns persons may write themselves.
    let (report, _) =
        press(&app, &user, &report, "ROW_SCOPE_MISSING|mongodb:shop:invoices", "SET_ROW_ACCESS", None).await;
    press(&app, &user, &report, "ROW_WRITE_TRUSTED_COLUMN|mongodb:shop:invoices", "MARK_WRITABLE_COLUMNS", None).await;
    let stored = kept(collection::INSTANCE_API_SETTINGS)
        .find_one(doc! { "name": "invoices" })
        .await
        .expect("read")
        .expect("saved");
    assert_eq!(stored.get_array("authProviders").ok(), Some(&vec![Bson::from("customers_token")]), "{stored}");
    assert_eq!(stored.get_array("personsMayWrite").ok(), Some(&vec![Bson::from("amount")]), "{stored}");
    // The values of a new row are asked for, so the report says no change of a file for them : what the dialog sends is written
    // into the settings, and the server takes it from their code.
    let key = "ROW_WRITE_TRUSTED_COLUMN|mongodb:shop:refunds";
    let asked = doc! { "findingKey": key, "kind": "SET_SERVER_WRITES", "params": { "columns": ["amount"], "types": { "amount": "number" }, "values": { "amount": "0" } } };
    let answer = apply(&app, &user, "tester", &asked).await.expect("applied");
    assert!(answer.get_document("record").is_ok_and(|record| record.get_bool("success").unwrap_or(false)), "{answer}");
    let report = answer.get_document("report").expect("the report of the scan after it").clone();
    let stored = kept(collection::INSTANCE_API_SETTINGS)
        .find_one(doc! { "name": "refunds" })
        .await
        .expect("read")
        .expect("saved");
    assert_eq!(
        stored
            .get_document("serverWrites")
            .ok()
            .and_then(|writes| writes.get("amount"))
            .map(am_value::js::value::to_text),
        Some("0".to_owned()),
        "{stored}"
    );
    assert!(
        stored.get_str("instanceApiSettingCode").is_ok_and(|code| code.contains("serverWrites: { amount: 0 },")),
        "{stored}"
    );
    assert!(!open_findings(&report).iter().any(|open| open == key), "{:?}", open_findings(&report));
    // The rules of the columns of a group : the amount of an order is read, everything else stays as it was.
    let (report, _) =
        press(&app, &user, &report, "ROW_WRITE_TRUSTED_COLUMN|mongodb:shop:orders", "SET_COLUMN_RULES", None).await;
    let group = kept(collection::GROUPS).find_one(doc! { "name": "app" }).await.expect("read").expect("the group");
    let of_orders = ["mongodb", "shop", "orders"]
        .into_iter()
        .try_fold(group.get_document("fields").expect("fields"), |at, name| at.get_document(name).ok());
    let both = |write: bool| doc! { "allowRead": true, "allowWrite": write };
    assert_eq!(of_orders, Some(&doc! { "customer_id": both(true), "amount": both(false) }), "{group}");
    let left = report.get_array("findings").expect("findings").iter().filter_map(Bson::as_document);
    let left: Vec<&Document> = left.filter(|finding| text(finding, "status") == "OPEN").collect();
    for closed in ["ROW_WRITE_TRUSTED_COLUMN|mongodb:shop:orders", "ROW_WRITE_TRUSTED_COLUMN|mongodb:shop:invoices"] {
        assert!(
            !left.iter().any(|finding| text(finding, "key") == closed),
            "{:?}",
            left.iter().find(|finding| text(finding, "key") == closed)
        );
    }
    let (report, added_hook) =
        press(&app, &user, &report, "ROW_SCOPE_MISSING|mongodb:shop:orders", "ADD_ROW_SCOPE_HOOK", None).await;
    let files: Vec<String> = added_hook
        .get_array("changes")
        .expect("changes")
        .iter()
        .filter_map(Bson::as_document)
        .map(|change| text(change, "file"))
        .collect();
    assert_eq!(
        files,
        [
            "src/collection_hooks/Row_scope-orders/Row_scope-orders.yaml",
            "src/collection_hooks/Row_scope-orders/Row_scope-orders.ts"
        ]
    );
    let (report, _) =
        press(&app, &user, &report, "ROW_SCOPE_MISSING|mongodb:shop:tickets", "ADD_TOKEN_FIELD", None).await;
    let (report, _) =
        press(&app, &user, &report, "ROW_SCOPE_HOOK_INACTIVE|mongodb:shop:payments", "ACTIVATE_HOOK", None).await;
    let (report, _) = press(
        &app,
        &user,
        &report,
        "ROW_SCOPE_GROUP_GATED|mongodb:shop:shipments",
        "SET_HOOK_GROUPS",
        Some("Run \"Scope shipments\" for these groups too"),
    )
    .await;
    let (report, guarded) =
        press(&app, &user, &report, "ROW_SCOPE_NO_INTERNAL_GUARD", "ADD_INTERNAL_GUARD", None).await;
    let insert = guarded.get_array("changes").expect("changes")[0].as_document().expect("a change").clone();
    assert_eq!(insert.get_i64("lines").ok(), Some(0), "lines added : {insert}");
    let (report, _) =
        press(&app, &user, &report, "ROW_SCOPE_PARTIAL|mongodb:shop:refunds", "REPLACE_HOOK_CODE", None).await;
    let (report, _) =
        press(&app, &user, &report, "USERS_TABLE_EXPOSED|mongodb:shop:customers", "ADD_ROW_SCOPE_HOOK", None).await;

    // The report the repository holds says every fix it still offers as such a change.
    let markdown = crate::security::render::markdown(&report);
    assert!(markdown.contains("**How to fix it**"), "{markdown}");
    crate::testing::drop_database(&app).await;
}
