//! The rules of [`super`] with the code of every language : hooks graded on their code whatever it is written in,
//! the fix written in the language the hooks of a table are in, the actions which fix a hook in place, a later hook
//! which throws the scoping away, and the findings of the code itself.

use super::*;
use crate::security::hook_analyzer;

/// An account : `orders` owned by customers, `customers` the users table of `users_token`, the group `shop_app`
/// which reaches what a list screen and a form of `orders` call, the person token asked everywhere.
fn account() -> Document {
    let table = |name: &str, columns: &[&str]| {
        doc! {
            "instanceName": "mongodb", "instanceType": "MONGO_DB", "databaseName": "shop", "collectionName": name,
            "columns": columns.to_vec(), "primaryKey": "_id", "hasSchema": true, "relations": [],
            "hashedColumns": [], "encryptedColumns": [], "fromLiveCatalog": false,
        }
    };
    doc! {
        "now": bson::DateTime::from_millis(1_790_000_000_000),
        "instances": [{ "_id": "i1", "name": "mongodb", "type": "MONGO_DB", "reachable": true, "databases": ["shop"] }],
        "collections": [
            table("orders", &["_id", "customer_id", "total"]),
            table("customers", &["_id", "customer_id", "email", "password", "groups"]),
        ],
        "groups": [{
            "_id": "id-shop_app", "name": "shop_app", "active": true, "apisRegex": {},
            "queryParams": {
                "instanceNames": ["mongodb"], "databaseNames": ["mongodb:shop"], "collectionNames": ["mongodb:shop:orders"],
                "supportedApiNames": [
                    "mongodb:shop:orders:SCHEMA_GET_ALL", "mongodb:shop:orders:SCHEMA_POST_QUERY",
                    "mongodb:shop:orders:SCHEMA_POST_BULK_INSERT", "mongodb:shop:orders:SCHEMA_POST_AGGREGATE",
                ],
            },
            "apiUserNames": ["app"],
        }, {
            "_id": "id-back_office", "name": "back_office", "active": true, "apisRegex": {},
            "queryParams": {
                "instanceNames": ["mongodb"], "databaseNames": ["mongodb:shop"], "collectionNames": ["mongodb:shop:orders"],
                "supportedApiNames": ["mongodb:shop:orders:SCHEMA_GET_ALL"],
            },
            "apiUserNames": ["office"],
        }],
        "apiUsers": [
            { "_id": "u1", "name": "app", "username": "app", "groupNames": ["shop_app"], "active": true },
            { "_id": "u2", "name": "office", "username": "office", "groupNames": ["back_office"], "active": true },
        ],
        "authProviders": [{
            "_id": "p1", "name": "users_token", "generatorType": "DB_TOKEN_GENERATOR", "active": true,
            "instance": "mongodb", "database": "shop", "collection": "customers", "usernameColumn": "email",
            "passwordColumn": "password", "groupsColumn": "groups", "condition": { "active": true },
            "expiresInSeconds": 3600, "select": { "_id": 1, "customer_id": 1, "email": 1 },
        }],
        "defaultSecretAuthProviders": ["users_token"],
        "apiSettings": [], "hooks": [], "customApis": [], "codeUnits": [],
    }
}

/// A pre-hook of `orders`, at a level, in a language, read as the scan reads it.
fn hook(name: &str, language: &str, code: &str, order: i64) -> Document {
    let analysis = hook_analyzer::analyze_in_now(code, Some(language));
    assert_eq!(analysis.parse_error, None, "{name}");
    doc! {
        "level": "COLLECTION", "docId": "doc1", "docName": "orders", "instanceName": "mongodb", "databaseName": "shop",
        "collectionName": "orders", "hookId": name, "name": name, "codeLanguage": language, "isActive": true,
        "groupNames": [], "code": code, "analysis": analysis.to_document(), "order": order,
    }
}

fn with(mut account: Document, key: &str, items: Vec<Document>) -> Document {
    account.insert(key, items);
    account
}

fn findings(account: &Document) -> Vec<Document> {
    evaluate(&Snapshot::of(account))
}

fn of_type<'a>(findings: &'a [Document], kind: &str) -> &'a Document {
    findings.iter().find(|finding| finding.get_str("type").ok() == Some(kind)).unwrap_or_else(|| {
        panic!(
            "{kind} : {:#?}",
            findings.iter().map(|finding| finding.get_str("type").unwrap_or_default()).collect::<Vec<_>>()
        )
    })
}

fn action<'a>(finding: &'a Document, kind: &str) -> &'a Document {
    finding
        .get_array("actions")
        .expect("actions")
        .iter()
        .filter_map(Bson::as_document)
        .find(|action| action.get_str("kind").ok() == Some(kind))
        .unwrap_or_else(|| panic!("{kind} in {finding}"))
}

fn param<'a>(action: &'a Document, key: &str) -> Option<&'a Bson> {
    action.get_document("params").ok().and_then(|params| params.get(key))
}

/// A hook already runs for `orders` on Bun (it checks the total) : the new hook is written for Bun too, a hook on
/// another runtime next to it would be refused at its save.
#[test]
fn a_new_hook_is_written_in_the_language_of_the_hooks_already_there() {
    let check = "const main = async (g: T.IAMGlobal) => {\n    if ((g.req.body.total || 0) < 0) {\n        throw [{ message: 'total', code: 400 }];\n    }\n};\nmodule.exports = main;\n";
    let mut on_bun = hook("check total", "typescript", check, 0);
    on_bun.insert("codeRuntime", "bun");
    let found = findings(&with(account(), "hooks", vec![on_bun]));
    let missing = of_type(&found, "ROW_SCOPE_MISSING");
    assert_eq!(missing.get_str("suggestedCodeLanguage").ok(), Some("typescript"));
    assert!(missing.get_str("suggestedCode").is_ok_and(|code| code.contains("const OWNER_COLUMN = 'customer_id';")));
    let add = action(missing, "ADD_ROW_SCOPE_HOOK");
    assert_eq!(param(add, "codeLanguage"), Some(&Bson::from("typescript")));
    assert_eq!(param(add, "codeRuntime"), Some(&Bson::from("bun")));
    assert_eq!(param(add, "languageLocked"), Some(&Bson::Boolean(true)));
    let languages = add.get_document("choices").and_then(|choices| choices.get_array("languages")).expect("languages");
    assert_eq!(languages.len(), Family::ALL.len());
    // No hook there : TypeScript, on the runtime the admin picks.
    let mut apis = account();
    apis.insert("customApis", vec![doc! { "_id": "c1", "name": "a", "codeLanguage": "javascript" }]);
    let found = findings(&apis);
    let add = action(of_type(&found, "ROW_SCOPE_MISSING"), "ADD_ROW_SCOPE_HOOK");
    assert_eq!(
        (param(add, "codeLanguage"), param(add, "languageLocked"), param(add, "codeRuntime")),
        (Some(&Bson::from("typescript")), Some(&Bson::Boolean(false)), None)
    );
    // Nothing of the account says : TypeScript.
    let found = findings(&account());
    let missing = of_type(&found, "ROW_SCOPE_MISSING");
    assert_eq!(missing.get_str("suggestedCodeLanguage").ok(), Some("typescript"));
}

/// The hook of the documentation, in every language, scopes `orders` : no finding of the row gate is left on it but
/// what it leaves open on purpose.
#[test]
fn hooks_of_every_language_are_graded_on_their_code() {
    for family in Family::ALL {
        let code = fix_templates::row_scope_hook_code(&fix_templates::RowScopeHook {
            level: "COLLECTION".to_owned(),
            owner_column: "customer_id".to_owned(),
            identity: "authAMDB".to_owned(),
            identity_field: "customer_id".to_owned(),
            deny_unscopable_apis: true,
            stamp_owner_on_writes: true,
            guard_internal_calls: true,
            generated_at: Some(0),
            language: Some(family),
            ..fix_templates::RowScopeHook::default()
        });
        let found = findings(&with(account(), "hooks", vec![hook("scope", family.language().0, &code, 0)]));
        let of_orders: Vec<&str> = found
            .iter()
            .filter(|finding| {
                finding
                    .get_document("target")
                    .is_ok_and(|target| target.get_str("collectionName").ok() == Some("orders"))
            })
            .map(|finding| finding.get_str("type").unwrap_or_default())
            // The columns only the system decides are another matter than whose the rows are.
            .filter(|kind| *kind != "ROW_WRITE_TRUSTED_COLUMN")
            .collect();
        assert!(of_orders.is_empty(), "{family:?} : {of_orders:?}");
        // The review of the hook says its language, when it is not TypeScript.
        let reviewed = found.iter().find_map(|finding| finding.get_array("hooksReviewed").ok());
        assert!(reviewed.is_none(), "{family:?}");
    }
}

/// What a hook leaves open is fixed in place, in its language : rewritten, given the guard of the internal calls, run
/// for the groups it misses.
#[test]
fn a_hook_is_fixed_in_place_in_its_language() {
    let partial = "async function main(g) {\n    const me = g.req.auth.authAMDB.customer_id;\n    g.req.query.find = { $and: [g.req.query.find || {}, { customer_id: me }] };\n}\nmodule.exports = main;\n";
    let mut gated = hook("only get all", "typescript", partial, 0);
    gated.insert("groupNames", vec!["shop_app"]);
    let found = findings(&with(account(), "hooks", vec![gated]));
    // Partial : rewritten, the owner and the identity chosen, the new hook beside it the other way.
    let some = of_type(&found, "ROW_SCOPE_PARTIAL");
    let rewrite = action(some, "REPLACE_HOOK_CODE");
    assert_eq!(rewrite.get_bool("isRecommended").ok(), Some(true));
    for (key, value) in [
        ("hookId", "only get all"),
        ("codeLanguage", "typescript"),
        ("ownerColumn", "customer_id"),
        ("identity", "authAMDB"),
        ("identityField", "customer_id"),
        ("level", "COLLECTION"),
    ] {
        assert_eq!(param(rewrite, key), Some(&Bson::from(value)), "{key}");
    }
    assert_eq!(action(some, "ADD_ROW_SCOPE_HOOK").get_bool("isRecommended").ok(), Some(false));
    assert_eq!(some.get_str("suggestedCodeLanguage").ok(), Some("typescript"));
    // The guard of the internal calls, added to the hook.
    let guard = action(of_type(&found, "ROW_SCOPE_NO_INTERNAL_GUARD"), "ADD_INTERNAL_GUARD");
    assert_eq!(
        (param(guard, "hookId"), param(guard, "codeLanguage")),
        (Some(&Bson::from("only get all")), Some(&Bson::from("typescript")))
    );
    // The groups it does not run for : added, or every group.
    let gated = of_type(&found, "ROW_SCOPE_GROUP_GATED");
    let groups: Vec<Vec<Bson>> = gated
        .get_array("actions")
        .expect("actions")
        .iter()
        .filter_map(Bson::as_document)
        .filter(|action| action.get_str("kind").ok() == Some("SET_HOOK_GROUPS"))
        .map(|action| param(action, "groupNames").and_then(Bson::as_array).cloned().unwrap_or_default())
        .collect();
    assert_eq!(groups, [vec![Bson::from("shop_app"), Bson::from("back_office")], vec![]]);
    // Aggregate : the grant revoked, or the hook rewritten to refuse it.
    let around = of_type(&found, "ROW_SCOPE_BYPASS_APIS");
    assert_eq!(action(around, "REPLACE_HOOK_CODE").get_bool("isRecommended").ok(), Some(false));
    assert_eq!(action(around, "REVOKE_GRANT").get_bool("isRecommended").ok(), Some(true));
    // A hook of the database scopes other tables too : a new hook for this one, never a rewrite.
    let mut of_database = hook("of the database", "typescript", partial, 0);
    of_database.insert("level", "DATABASE");
    let found = findings(&with(account(), "hooks", vec![of_database]));
    let some = of_type(&found, "ROW_SCOPE_PARTIAL");
    assert!(
        !some
            .get_array("actions")
            .expect("actions")
            .iter()
            .any(|action| action.as_document().and_then(|action| action.get_str("kind").ok())
                == Some("REPLACE_HOOK_CODE"))
    );
}

/// The account, with the items of the orders : each item hangs on an order by `order_id`, nothing of an item says
/// whose it is, and `shop_app` reads and writes them.
fn items_account() -> Document {
    let mut account = account();
    account.get_array_mut("collections").expect("collections").push(Bson::Document(doc! {
        "instanceName": "mongodb", "instanceType": "MONGO_DB", "databaseName": "shop", "collectionName": "order_items",
        "columns": ["_id", "order_id", "qty"], "primaryKey": "_id", "hasSchema": true,
        "relations": [{ "column": "order_id", "targetCollection": "orders" }],
        "links": [{ "field": "order_id", "isVirtual": false, "targetCollection": "orders" }],
        "hashedColumns": [], "encryptedColumns": [], "fromLiveCatalog": false,
    }));
    let group = account
        .get_array_mut("groups")
        .expect("groups")
        .iter_mut()
        .filter_map(Bson::as_document_mut)
        .find(|group| group.get_str("name").ok() == Some("shop_app"))
        .expect("shop_app");
    let params = group.get_document_mut("queryParams").expect("queryParams");
    params.get_array_mut("collectionNames").expect("collections").push(Bson::from("mongodb:shop:order_items"));
    let apis = params.get_array_mut("supportedApiNames").expect("apis");
    for api in [
        "SCHEMA_POST_QUERY",
        "SCHEMA_GET_BY_ID",
        "SCHEMA_POST_BULK_INSERT",
        "SCHEMA_PUT_UPDATE_BY_ID",
        "SCHEMA_POST_AGGREGATE",
    ] {
        apis.push(Bson::from(format!("mongodb:shop:order_items:{api}")));
    }
    account
}

/// A pre-hook of `order_items`, read as the scan reads it.
fn items_hook(name: &str, language: &str, code: &str, order: i64) -> Document {
    let mut hook = hook(name, language, code, order);
    hook.insert("docId", "doc2");
    hook.insert("docName", "order_items");
    hook.insert("collectionName", "order_items");
    hook
}

/// The types of the findings about the items.
fn of_items(found: &[Document]) -> Vec<String> {
    found
        .iter()
        .filter(|finding| {
            finding
                .get_document("target")
                .is_ok_and(|target| target.get_str("collectionName").ok() == Some("order_items"))
        })
        .map(|finding| finding.get_str("type").unwrap_or_default().to_owned())
        .collect()
}

/// The items hang on the orders persons own : the finding offers the hook of the report through the orders, written
/// in the language of the hooks of the items. Installed, it is read as one which scopes every family, and nothing of the
/// row gate is left open on the items.
#[test]
fn the_hook_through_the_orders_once_installed_leaves_nothing_of_the_items_open() {
    let check = "const main = async (g: T.IAMGlobal) => {\n    if ((g.req.body.qty || 0) < 0) {\n        throw [{ message: 'qty', code: 400 }];\n    }\n};\nmodule.exports = main;\n";
    let checking = items_hook("check qty", "typescript", check, 0);
    let account = with(items_account(), "hooks", vec![checking.clone()]);
    let found = findings(&account);
    assert_eq!(of_items(&found), ["ROW_SCOPE_THROUGH_PARENT"]);
    let through = of_type(&found, "ROW_SCOPE_THROUGH_PARENT");
    assert_eq!(through.get_str("suggestedCodeLanguage").ok(), Some("typescript"));
    // The settings of the table are the fix to take, the hook does the same in code.
    assert_eq!(action(through, "SET_ROW_ACCESS").get_bool("isRecommended").ok(), Some(true));
    let add = action(through, "ADD_ROW_SCOPE_HOOK");
    assert_eq!(add.get_bool("isRecommended").ok(), Some(false));
    assert_eq!(param(add, "codeLanguage"), Some(&Bson::from("typescript")));
    assert_eq!(param(add, "ownerColumn"), Some(&Bson::from("order_id")));
    let params = add.get_document("params").expect("params");
    let code = fix_templates::row_scope_code_of_action(
        params,
        ("mongodb", "shop", "order_items"),
        "COLLECTION",
        Family::JavaScript,
        Some(1_790_000_000_000),
    )
    .expect("the hook");
    assert_eq!(through.get_str("suggestedCode").ok().map(str::trim), Some(code.trim()));
    assert!(code.contains("const LINK_COLUMN = 'order_id';") && code.contains("collection: 'orders'"), "{code}");
    // The fix said as the change of the repository : the hook's own folder, its code the same hook.
    let changes = add
        .get_document("repository")
        .and_then(|repository| repository.get_array("changes"))
        .unwrap_or_else(|_| panic!("the change of the repository : {add}"));
    let written: Vec<&str> = changes
        .iter()
        .filter_map(Bson::as_document)
        .filter(|change| change.get_str("language").ok() == Some("typescript"))
        .filter_map(|change| change.get_str("content").ok())
        .collect();
    assert_eq!(written.iter().map(|content| content.trim()).collect::<Vec<_>>(), [code.trim()], "{changes:?}");
    // Installed after the check : nothing of the row gate is left on the items.
    let scope = items_hook("Row scope - order_items", "typescript", &code, 1);
    let found = findings(&with(items_account(), "hooks", vec![checking, scope]));
    assert_eq!(of_items(&found), Vec::<String>::new());
}

/// A hook of the items which scopes some of their APIs : rewritten in place as the hook through the orders, never as a
/// hook which filters by an owner column the items do not have.
#[test]
fn a_partial_hook_of_the_items_is_rewritten_through_the_orders() {
    let partial = "async function main(g) {\n    const me = g.req.auth.authAMDB.customer_id;\n    g.req.query.find = { $and: [g.req.query.find || {}, { order_id: me }] };\n}\nmodule.exports = main;\n";
    let found = findings(&with(items_account(), "hooks", vec![items_hook("only by id", "typescript", partial, 0)]));
    let some = of_type(&found, "ROW_SCOPE_PARTIAL");
    let rewrite = action(some, "REPLACE_HOOK_CODE");
    assert_eq!(param(rewrite, "ownerColumn"), Some(&Bson::from("order_id")));
    assert!(param(rewrite, "through").and_then(Bson::as_array).is_some_and(|steps| steps.len() == 1), "{rewrite}");
    assert!(
        rewrite
            .get_str("description")
            .is_ok_and(|said| said.contains("which hang on the rows of the person in \"orders\""))
    );
    let code = fix_templates::row_scope_code_of_action(
        rewrite.get_document("params").expect("params"),
        ("mongodb", "shop", "order_items"),
        "COLLECTION",
        Family::JavaScript,
        Some(0),
    )
    .expect("the hook");
    assert!(code.contains("const LINK_COLUMN = 'order_id';") && code.contains("g.sys.db.query"), "{code}");
    // The new hook beside it, the other way, goes through the orders too.
    let add = action(some, "ADD_ROW_SCOPE_HOOK");
    assert!(param(add, "through").is_some(), "{add}");
    assert_eq!(some.get_str("suggestedCode").ok().map(|code| code.contains("LINK_COLUMN")), Some(true));
}

/// A hook which runs after the row scoping and gives the filter a new value : the scoping is gone.
#[test]
fn a_later_hook_which_throws_the_filter_away() {
    let scope = fix_templates::row_scope_hook_code(&fix_templates::RowScopeHook {
        level: "COLLECTION".to_owned(),
        owner_column: "customer_id".to_owned(),
        identity: "authAMDB".to_owned(),
        identity_field: "customer_id".to_owned(),
        deny_unscopable_apis: true,
        stamp_owner_on_writes: true,
        guard_internal_calls: true,
        generated_at: Some(0),
        ..fix_templates::RowScopeHook::default()
    });
    let later = "async function main(g) { g.req.query.find = { status: 'open' }; }\nmodule.exports = main;";
    let found = findings(&with(
        account(),
        "hooks",
        vec![hook("scope", "typescript", &scope, 0), hook("open only", "typescript", later, 1)],
    ));
    let undone = of_type(&found, "ROW_SCOPE_UNDONE_BY_LATER_HOOK");
    assert_eq!(undone.get_str("severity").ok(), Some("HIGH"));
    assert_eq!(
        undone.get_document("target").ok().and_then(|target| target.get_str("hookName").ok()),
        Some("open only")
    );
    assert_eq!(undone.get_str("key").ok(), Some("ROW_SCOPE_UNDONE_BY_LATER_HOOK|mongodb:shop:orders|open only"));
    // Before the scoping, or keeping the filter : nothing undone.
    for (first, second) in [
        (("open only", later, 0), ("scope", scope.as_str(), 1)),
        (
            ("scope", scope.as_str(), 0),
            (
                "keeps",
                "async function main(g) { g.req.query.find = { $and: [g.req.query.find || {}, { status: 'open' }] }; }",
                1,
            ),
        ),
    ] {
        let hooks =
            vec![hook(first.0, "typescript", first.1, first.2), hook(second.0, "typescript", second.1, second.2)];
        let found = findings(&with(account(), "hooks", hooks));
        assert!(
            !found.iter().any(|finding| finding.get_str("type").ok() == Some("ROW_SCOPE_UNDONE_BY_LATER_HOOK")),
            "{} then {}",
            first.0,
            second.0
        );
    }
}

/// The public APIs : a token required in one click.
#[test]
fn public_apis_require_a_token_in_one_click() {
    let mut open = account();
    open.insert("apiSettings", vec![doc! { "_id": "s1", "name": "orders_public", "instanceName": "mongodb", "databaseName": "shop", "collectionName": "orders", "apiId": "__COLLECTION_SETTINGS__", "apiAccessType": "IS_PUBLIC" }]);
    open.insert("customApis", vec![doc! { "_id": "c1", "name": "report", "path": "/report", "apiAccessType": "IS_PUBLIC", "usesSysDb": true, "codeLanguage": "typescript" }]);
    let found = findings(&open);
    let settings = action(of_type(&found, "INSTANCE_API_PUBLIC"), "REQUIRE_TOKEN_ACCESS");
    assert_eq!(
        (param(settings, "settingsId"), param(settings, "settingsName")),
        (Some(&Bson::from("s1")), Some(&Bson::from("orders_public")))
    );
    let custom = action(of_type(&found, "CUSTOM_API_PUBLIC"), "REQUIRE_TOKEN_ACCESS");
    assert_eq!(
        (param(custom, "customApiId"), custom.get_bool("isRecommended").ok()),
        (Some(&Bson::from("c1")), Some(true))
    );
}

/// The key of a finding names a piece of code and an API user by the guid, which a pull from git keeps : the ids of the rows are
/// others then. The actions of the page go by the row.
#[test]
fn a_key_names_an_item_by_its_guid() {
    let logs = "import * as T from 'types';\nasync function main(g: T.IAMGlobal) {\n    console.log(g.req.headers);\n}\nmodule.exports = main;";
    let unit = |kind: &str, role: &str, guid: Option<&str>, place: Document| {
        let mut unit = doc! {
            "kind": kind, "role": role, "collection": "am_custom_apis", "docId": "6b336a0b9ca74cbc342b72fe", "name": "Orders",
            "codeLanguage": "typescript", "code": logs, "place": place,
        };
        unit.extend(guid.map(|guid| ("guid".to_owned(), Bson::from(guid))));
        unit
    };
    let of_code = |unit: Document| {
        let found = findings(&with(account(), "codeUnits", vec![unit]));
        let logged = of_type(&found, "CODE_SENSITIVE_LOGGED");
        assert_eq!(
            logged.get_document("target").and_then(|target| target.get_str("codeDocId")).ok(),
            Some("6b336a0b9ca74cbc342b72fe")
        );
        let key = logged.get_str("key").expect("a key").to_owned();
        key.rsplit_once('|').expect("the line behind it").0.to_owned()
    };
    let place = || doc! { "field": "functionCode", "versioned": false };
    let of_a_hook = || doc! { "field": "hookCode", "list": "preHooks", "itemId": "h1" };
    let guid = Some("01M5RRJ7P2SVB20TX2QA4HE78R");
    for (kind, role, guid, place, key) in [
        ("CUSTOM_API", "CUSTOM_API", guid, place(), "01M5RRJ7P2SVB20TX2QA4HE78R"),
        ("CUSTOM_API_HOOK", "PRE_HOOK", guid, of_a_hook(), "01M5RRJ7P2SVB20TX2QA4HE78R|h1"),
        // One without a guid.
        ("CUSTOM_API", "CUSTOM_API", None, place(), "6b336a0b9ca74cbc342b72fe"),
        ("CUSTOM_API", "CUSTOM_API", Some(" "), place(), "6b336a0b9ca74cbc342b72fe"),
    ] {
        assert_eq!(of_code(unit(kind, role, guid, place)), format!("CODE_SENSITIVE_LOGGED|am_custom_apis|{key}"));
    }
    let user = |guid: &str| {
        doc! { "_id": "6b336a0b9ca74cbc342b7300", "guid": guid, "name": "Reports", "username": "reports", "groupNames": [], "active": true }
    };
    for (guid, item) in [("01M5S", "01M5S"), ("", "6b336a0b9ca74cbc342b7300")] {
        let found = findings(&with(account(), "apiUsers", vec![user(guid)]));
        let finding = of_type(&found, "API_USER_NO_GROUPS");
        assert_eq!(finding.get_str("key").ok(), Some(format!("API_USER_NO_GROUPS|{item}").as_str()));
        let target = finding.get_document("target").expect("a target");
        assert_eq!(target.get_str("apiUserId").ok(), Some("6b336a0b9ca74cbc342b7300"));
    }
}

/// The code of the account : each issue a finding of `CODE`, where it is, how bad, and the change of the code when
/// the fix is one small change.
#[test]
fn the_code_of_the_account_is_read_in_every_language() {
    let export = "// The customers, for the export.\n\nconst STRIPE_KEY = 'sk_live_51HABCDEFGHIJKLMNOPQRSTUV';\n\nasync function main(g) {\n    return await g.sys.db.getAll({ instance: 'mongodb', database: 'shop', collection: 'customers' });\n}\nmodule.exports = main;\n";
    let orders = "async function main(g) {\n    return await g.sys.db.getAll({ instance: 'mongodb', database: 'shop', collection: 'orders' });\n}\nmodule.exports = main;\n";
    let unit = |kind: &str, role: &str, name: &str, language: &str, code: &str, public: bool| {
        doc! {
            "kind": kind, "role": role, "collection": "am_custom_apis", "docId": format!("id-{name}"), "name": name,
            "codeLanguage": language, "public": public, "code": code,
            "place": { "field": "functionCode", "versioned": true },
            "pageRoute": "/api-info/custom-api", "pageQuery": { "custom_api": format!("id-{name}") },
        }
    };
    let found = findings(&with(
        account(),
        "codeUnits",
        vec![
            unit("CUSTOM_API", "CUSTOM_API", "customers_export", "typescript", export, false),
            unit("CUSTOM_API", "CUSTOM_API", "all_orders", "javascript", orders, true),
        ],
    ));
    let code: Vec<&Document> =
        found.iter().filter(|finding| finding.get_str("category").ok() == Some("CODE")).collect();
    let kinds: Vec<&str> = code.iter().map(|finding| finding.get_str("type").unwrap_or_default()).collect();
    assert_eq!(kinds, ["CODE_HARDCODED_SECRET", "CODE_USERS_TABLE_UNSELECTED", "CODE_OWNED_ROWS_UNSCOPED"]);
    let secret = code[0];
    assert_eq!(secret.get_str("severity").ok(), Some("CRITICAL"));
    assert_eq!(
        secret.get_str("title").ok(),
        Some("The code holds a live key of Stripe : Custom API \"customers_export\", line 3")
    );
    let target = secret.get_document("target").expect("a target");
    assert_eq!((target.get_i64("line").ok(), target.get_str("codeLanguage").ok()), (Some(3), Some("typescript")));
    assert_eq!(
        (target.get_str("customApiName").ok(), target.get_str("codeDocId").ok()),
        (Some("customers_export"), Some("id-customers_export"))
    );
    assert!(!target.get_str("snippet").unwrap_or_default().contains("sk_live_51HABCDEFGHIJKLMNOPQRSTUV"));
    assert_eq!(secret.get_str("suggestedCodeLanguage").ok(), Some("typescript"));
    assert!(
        secret
            .get_str("key")
            .is_ok_and(|key| key.starts_with("CODE_HARDCODED_SECRET|am_custom_apis|id-customers_export|"))
    );
    // The users table read with its passwords : the change which leaves the column out, checked against the code.
    let users = code[1];
    let fix = action(users, "APPLY_CODE_FIX");
    assert_eq!(fix.get_bool("isRecommended").ok(), Some(true));
    assert_eq!(param(fix, "replacement"), Some(&Bson::from(" queryParams: { select: '-password' },")));
    assert_eq!(param(fix, "original"), Some(&Bson::from("")));
    assert_eq!(param(fix, "codeHash"), Some(&Bson::from(am_crypto::hash::sha1_hex(export.as_bytes()))));
    assert_eq!(action(users, "OPEN_PAGE").get_str("description").ok(), Some("/api-info/custom-api"));
    // The rows of persons read by a custom API which answers without a token : critical.
    assert_eq!(code[2].get_str("severity").ok(), Some("CRITICAL"));
    // The summary counts the category.
    let summary = super::super::report::summary(&found);
    assert_eq!(summary.get_document("byCategory").ok().and_then(|counts| counts.get_i32("CODE").ok()), Some(3));
}

/// The request of an attacker names the custom API whose code it reaches : its path, not a placeholder.
#[test]
fn the_attack_on_the_code_of_a_custom_api_names_its_path() {
    let code = "async function main(g) {\n    const sql = \"SELECT email FROM subscribers WHERE created_at > '\" + g.req.query.since + \"'\";\n    return await g.sys.system.executeQuery({ instance: 'mariadb', query: sql });\n}\nmodule.exports = main;\n";
    let mut open = with(
        account(),
        "codeUnits",
        vec![doc! {
            "kind": "CUSTOM_API", "role": "CUSTOM_API", "collection": "am_custom_apis", "docId": "c1", "name": "Newsletter export",
            "codeLanguage": "typescript", "public": false, "code": code, "place": { "field": "functionCode", "versioned": true },
            "pageRoute": "/api-info/custom-api", "pageQuery": { "custom_api": "c1" },
        }],
    );
    open.insert("customApis", vec![doc! { "_id": "c1", "name": "Newsletter export", "path": "/newsletter-export", "apiAccessType": "TOKEN_ACCESS", "usesSysDb": true, "codeLanguage": "typescript" }]);
    let found = findings(&open);
    let injection = of_type(&found, "CODE_SQL_INJECTION");
    let attack = injection.get_str("attackExample").expect("an attack");
    // The parameter of the query the statement reads, as it is written.
    assert!(attack.contains("/api/custom-api/$ADMIN/newsletter-export?since=x%27"), "{attack}");
    assert!(!attack.contains("<path>"), "{attack}");
}
