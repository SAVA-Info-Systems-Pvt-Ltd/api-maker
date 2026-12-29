//! The rules of [`super`] about whose the rows of a table are : the two answers a table can give, the doubt between two
//! columns, the groups nobody uses, the columns only the system may write, tables everybody may read, the exceptions of
//! the hooks, and the causes many findings share.

use super::*;
use crate::security::hook_analyzer;

/// A table of the database `shop` of the instance `sql` (PostgreSQL) : its columns (a `!` after the ones which always
/// have a value), and the columns which refer to another table (`column -> table`).
fn table(name: &str, columns: &[&str], relations: &[&str]) -> Document {
    let related = |relation: &&str| {
        let (column, target) = relation.split_once(" -> ").expect("a relation");
        (column.to_owned(), target.to_owned())
    };
    doc! {
        "instanceName": "sql", "instanceType": "POSTGRESQL", "databaseName": "shop", "collectionName": name,
        "columns": columns.iter().map(|column| column.trim_end_matches('!')).collect::<Vec<_>>(),
        "requiredColumns": columns.iter().filter_map(|column| column.strip_suffix('!')).collect::<Vec<_>>(),
        "primaryKey": "id", "hasSchema": true,
        "relations": relations.iter().map(related).map(|(column, target)| doc! { "column": column, "targetCollection": target }).collect::<Vec<_>>(),
        "links": relations.iter().map(related).map(|(field, target)| doc! { "field": field, "isVirtual": false, "targetCollection": target }).collect::<Vec<_>>(),
        "hashedColumns": ["password"], "encryptedColumns": [], "fromLiveCatalog": false,
    }
}

/// A group which reaches `apis` of the tables.
fn group(name: &str, tables: &[&str], apis: &[&str]) -> Document {
    let named = |table: &&str| format!("sql:shop:{table}");
    doc! {
        "_id": format!("id-{name}"), "name": name, "active": true, "apisRegex": {},
        "queryParams": {
            "instanceNames": ["sql"], "databaseNames": ["sql:shop"],
            "collectionNames": tables.iter().map(named).collect::<Vec<_>>(),
            "supportedApiNames": tables.iter().flat_map(|table| apis.iter().map(move |api| format!("{}:{api}", named(table)))).collect::<Vec<_>>(),
        },
        "apiUserNames": ["app"],
    }
}

const READS_AND_SAVES: [&str; 4] =
    ["SCHEMA_GET_ALL", "SCHEMA_POST_QUERY", "SCHEMA_POST_BULK_INSERT", "SCHEMA_PUT_UPDATE_BY_ID"];

/// An account whose persons are the rows of `users`, with these tables, all of them reached by the group `app`.
fn account(tables: Vec<Document>) -> Document {
    let names: Vec<String> =
        tables.iter().map(|table| table.get_str("collectionName").expect("a name").to_owned()).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let app = group("app", &names, &READS_AND_SAVES);
    let users = table("users", &["id!", "email!", "password!", "groups", "user_type"], &[]);
    doc! {
        "now": bson::DateTime::from_millis(1_790_000_000_000),
        "instances": [{ "_id": "i1", "name": "sql", "type": "POSTGRESQL", "reachable": true, "databases": ["shop"] }],
        "collections": tables.into_iter().chain([users]).collect::<Vec<_>>(),
        "groups": [app],
        "apiUsers": [{ "_id": "u1", "name": "app", "username": "app", "groupNames": ["app"], "active": true }],
        "authProviders": [{
            "_id": "p1", "name": "users_token", "generatorType": "DB_TOKEN_GENERATOR", "active": true,
            "instance": "sql", "database": "shop", "collection": "users", "usernameColumn": "email",
            "passwordColumn": "password", "groupsColumn": "groups", "condition": { "active": true },
            "expiresInSeconds": 3600, "select": { "id": 1, "user_type": 1 },
        }],
        "defaultSecretAuthProviders": ["users_token"],
        "apiSettings": [], "hooks": [], "customApis": [], "codeUnits": [],
    }
}

fn findings(account: &Document) -> Vec<Document> {
    evaluate(&Snapshot::of(account))
}

/// The findings about a table, by their types.
fn about<'f>(found: &'f [Document], table: &str) -> Vec<&'f Document> {
    let is_about = |finding: &&Document| {
        finding.get_document("target").is_ok_and(|target| target.get_str("collectionName").ok() == Some(table))
    };
    found.iter().filter(is_about).collect()
}

fn kinds<'f>(found: &[&'f Document]) -> Vec<&'f str> {
    found.iter().filter_map(|finding| finding.get_str("type").ok()).collect()
}

fn actions_of<'f>(finding: &'f Document, kind: &str) -> Vec<&'f Document> {
    finding
        .get_array("actions")
        .expect("actions")
        .iter()
        .filter_map(Bson::as_document)
        .filter(|action| action.get_str("kind").ok() == Some(kind))
        .collect()
}

fn param<'a>(action: &'a Document, key: &str) -> Option<&'a str> {
    action.get_document("params").ok().and_then(|params| params.get_str(key).ok())
}

fn evidence_of<'f>(finding: &'f Document, label: &str) -> Option<&'f str> {
    finding
        .get_array("evidence")
        .ok()?
        .iter()
        .filter_map(Bson::as_document)
        .find(|line| line.get_str("label").ok() == Some(label))
        .and_then(|line| line.get_str("value").ok())
}

/// A pre-hook of a table, read as the scan reads it.
fn hook(table: &str, name: &str, code: &str) -> Document {
    let analysis = hook_analyzer::analyze_in_now(code, Some("typescript"));
    assert_eq!(analysis.parse_error, None, "{name}");
    doc! {
        "level": "COLLECTION", "docId": format!("doc-{table}"), "docName": table, "instanceName": "sql", "databaseName": "shop",
        "collectionName": table, "hookId": name, "name": name, "codeLanguage": "typescript", "isActive": true,
        "groupNames": [], "code": code, "analysis": analysis.to_document(), "order": 0,
    }
}

fn with(mut account: Document, key: &str, value: impl Into<Bson>) -> Document {
    account.insert(key, value);
    account
}

fn tickets(message_of_a_ticket: &str) -> Vec<Document> {
    vec![
        table("tickets", &["id!", "user_id!", "title"], &["user_id -> users"]),
        table(
            "ticket_messages",
            &["id!", message_of_a_ticket, "user_id!", "message"],
            &["ticket_id -> tickets", "user_id -> users"],
        ),
    ]
}

/// A message always hangs on a ticket, and names who wrote it : both ways to a person are offered, each in a sentence,
/// the one through the ticket first. Its hook stamps the author, and reads the answers the support wrote.
#[test]
fn a_row_with_an_author_belongs_to_the_owner_of_the_row_it_hangs_on() {
    let found = findings(&account(tickets("ticket_id!")));
    let messages = about(&found, "ticket_messages");
    assert_eq!(kinds(&messages), ["ROW_SCOPE_MISSING"]);
    let finding = messages[0];
    assert_eq!(finding.get_str("severity").ok(), Some("CRITICAL"));
    let hooks = actions_of(finding, "ADD_ROW_SCOPE_HOOK");
    let [through, own] = hooks.as_slice() else { panic!("two ways : {hooks:?}") };
    for (key, value) in [("ownerColumn", "ticket_id"), ("authorColumn", "user_id"), ("identityField", "id")] {
        assert_eq!(param(through, key), Some(value), "{key}");
    }
    assert_eq!((param(own, "ownerColumn"), param(own, "authorColumn")), (Some("user_id"), None));
    assert!(own.get_document("params").is_ok_and(|params| !params.contains_key("through")));
    let settings = actions_of(finding, "SET_ROW_ACCESS");
    assert_eq!(
        settings
            .iter()
            .map(|action| (action.get_bool("isRecommended").ok(), param(action, "ownerColumn")))
            .collect::<Vec<_>>(),
        [(Some(true), Some("ticket_id")), (Some(false), Some("user_id"))],
        "the way through the ticket is the one to take, by the settings of the table"
    );
    let says = |action: &Document| action.get_str("description").unwrap_or_default().to_owned();
    assert!(says(through).starts_with("A row belongs to the owner of its row in \"tickets\"."), "{}", says(through));
    assert!(says(own).starts_with("A row belongs to the person who wrote it."), "{}", says(own));
    assert_eq!(
        evidence_of(finding, "Its rows always hang on"),
        Some("ticket_messages.ticket_id → tickets, owned by \"user_id\" (100%)")
    );
    // The hook of the recommended way : the tickets of the person decide, the author is written and never asked for.
    let code = finding.get_str("suggestedCode").expect("the hook");
    assert!(
        code.contains("const LINK_COLUMN = 'ticket_id';") && code.contains("const AUTHOR_COLUMN = 'user_id';"),
        "{code}"
    );
    assert!(
        code.contains("{ instance: 'sql', database: 'shop', collection: 'tickets', by: 'user_id', key: 'id' },"),
        "{code}"
    );
    // Installed, nothing of the messages is open.
    let installed =
        with(account(tickets("ticket_id!")), "hooks", vec![Bson::Document(hook("ticket_messages", "scope", code))]);
    assert_eq!(kinds(&about(&findings(&installed), "ticket_messages")), Vec::<&str>::new());
}

/// A message which may hang on no ticket belongs to who wrote it : nothing else says whose it is.
#[test]
fn a_link_which_may_be_empty_is_no_way_to_a_person() {
    let found = findings(&account(tickets("ticket_id")));
    let messages = about(&found, "ticket_messages");
    let hooks = actions_of(messages[0], "ADD_ROW_SCOPE_HOOK");
    assert_eq!(hooks.iter().map(|hook| param(hook, "ownerColumn")).collect::<Vec<_>>(), [Some("user_id")]);
    assert_eq!(evidence_of(messages[0], "Its rows always hang on"), None);
}

/// Who changed a row owns nothing of it, whatever the order of the columns.
#[test]
fn who_changed_the_status_of_a_row_does_not_own_it() {
    for columns in [["status_changed_by", "user_id!"], ["user_id!", "status_changed_by"]] {
        let withdraw =
            table("withdraw", &["id!", columns[0], columns[1]], &["user_id -> users", "status_changed_by -> users"]);
        let found = findings(&account(vec![withdraw]));
        let finding = about(&found, "withdraw")[0];
        let hooks = actions_of(finding, "ADD_ROW_SCOPE_HOOK");
        assert_eq!(hooks.iter().map(|hook| param(hook, "ownerColumn")).collect::<Vec<_>>(), [Some("user_id")]);
        assert_eq!(evidence_of(finding, "Owner column").map(|line| &line[..14]), Some("user_id (100%,"));
    }
    // Settings of the staff, with nothing but who changed them : no owner, no critical finding.
    let settings = table("root_user_settings", &["id!", "updated_by", "theme"], &["updated_by -> users"]);
    let found = findings(&account(vec![settings]));
    assert_eq!(about(&found, "root_user_settings")[0].get_str("severity").ok(), Some("MEDIUM"));
}

/// Two columns which may each say who owns a row : the report names both and writes no hook before it is told.
#[test]
fn between_two_owners_the_report_asks() {
    let trades = || table("trades", &["id!", "buyer_id!", "seller_id!"], &["buyer_id -> users", "seller_id -> users"]);
    let found = findings(&account(vec![trades()]));
    let finding = about(&found, "trades")[0];
    assert_eq!(finding.get_str("type").ok(), Some("ROW_SCOPE_MISSING"));
    assert!(
        finding.get_str("description").is_ok_and(
            |text| text.starts_with("The columns \"buyer_id\" and \"seller_id\" may each say who owns a row")
        )
    );
    assert!(
        evidence_of(finding, "Columns which may say whose a row is")
            .is_some_and(|line| line.contains("buyer_id (100%") && line.contains("seller_id (100%"))
    );
    assert_eq!(evidence_of(finding, "Owner column"), None);
    assert_eq!(finding.get_str("suggestedCode").ok(), None, "no hook which may be the wrong one");
    let [hook] = actions_of(finding, "ADD_ROW_SCOPE_HOOK")[..] else { panic!("one action") };
    assert_eq!(param(hook, "ownerColumn"), None);
    let choices = hook.get_document("choices").and_then(|choices| choices.get_array("ownerColumns")).expect("choices");
    let names: Vec<&str> = choices.iter().filter_map(|choice| choice.as_document()?.get_str("name").ok()).collect();
    assert_eq!(names[..2], ["buyer_id", "seller_id"]);
    // Who works in the repository is told that the column has to be chosen.
    let note = hook.get_document("repository").and_then(|repository| repository.get_str("note")).expect("a note");
    assert!(note.starts_with("Please choose the column which says who owns a row."), "{note}");
}

/// An account where customers and drivers sign in, each kind of persons from a table of its own : a row belongs to the
/// persons whose token its table asks for, whichever other persons it names.
#[test]
fn a_row_belongs_to_the_persons_who_reach_its_table() {
    let rides =
        table("rides", &["id!", "customer_id!", "driver_id!"], &["customer_id -> customers", "driver_id -> drivers"]);
    // A note hangs on its ride, and names the driver.
    let notes =
        table("notes", &["id!", "ride_id!", "driver_id", "text"], &["ride_id -> rides", "driver_id -> drivers"]);
    let persons = |name: &str| table(name, &["id!", "email!", "password!"], &[]);
    let mut account = account(vec![rides, notes, persons("customers"), persons("drivers")]);
    let of_users =
        account.get_array("authProviders").expect("a provider")[0].as_document().cloned().expect("a provider");
    let provider = |name: &str, table: &str| {
        let mut provider = of_users.clone();
        provider.extend(doc! { "_id": name, "name": name, "collection": table });
        provider
    };
    account
        .insert("authProviders", vec![provider("customers_token", "customers"), provider("drivers_token", "drivers")]);
    let owner = |asked: &[&str]| {
        let mut account = account.clone();
        account.insert("defaultSecretAuthProviders", asked.iter().map(|name| Bson::from(*name)).collect::<Vec<_>>());
        let found = findings(&account);
        let missing = about(&found, "rides");
        let missing = missing.iter().find(|finding| finding.get_str("type").ok() == Some("ROW_SCOPE_MISSING"));
        let missing = missing.unwrap_or_else(|| panic!("{asked:?} : {:?}", kinds(&about(&found, "rides"))));
        let column = param(actions_of(missing, "ADD_ROW_SCOPE_HOOK")[0], "ownerColumn").map(str::to_owned);
        (column, kinds(&about(&found, "notes")).contains(&"ROW_SCOPE_THROUGH_PARENT"))
    };
    assert_eq!(
        owner(&["customers_token"]),
        (Some("customer_id".to_owned()), true),
        "a note is of the customer of its ride"
    );
    assert_eq!(owner(&["drivers_token"]), (Some("driver_id".to_owned()), false), "a note names the driver itself");
    // Both sign in : either may be meant, so the report asks.
    assert_eq!(owner(&["customers_token", "drivers_token"]).0, None);
}

/// A table which only shares a value with the persons (the e-mail address of a coupon) is no way to whose a row is, where
/// the row says it itself.
#[test]
fn a_shared_value_of_another_table_is_no_better_owner() {
    let carts = table("carts", &["id!", "user_id!", "coupon_id!"], &["user_id -> users", "coupon_id -> coupons"]);
    let coupons = table("coupons", &["id!", "email!", "percent"], &[]);
    let found = findings(&account(vec![carts, coupons]));
    let missing = about(&found, "carts")[0];
    let hooks: Vec<Option<&str>> =
        actions_of(missing, "ADD_ROW_SCOPE_HOOK").into_iter().map(|hook| param(hook, "ownerColumn")).collect();
    assert_eq!(hooks, [Some("user_id")]);
}

/// An account with a group which opens everything beside the one of the application, and four tables of persons.
fn with_an_open_group(persons: Option<Vec<&str>>) -> Document {
    let owned = |name: &str| table(name, &["id!", "user_id!"], &["user_id -> users"]);
    let mut account = account(vec![owned("orders"), owned("invoices"), owned("tickets"), owned("carts")]);
    let mut all = group("full_permission_group", &[], &[]);
    all.insert("apisRegex", doc! { "allInstances": true });
    // The application reaches `orders` only.
    let app = group("app", &["orders"], &READS_AND_SAVES);
    account.insert("groups", vec![app, all]);
    if let Some(persons) = persons {
        account.insert("personGroups", persons);
    }
    account
}

/// The findings a group is the reason of : its own, and the ones of tables which name it.
fn because_of<'f>(found: &'f [Document], group: &str) -> Vec<&'f str> {
    let names = |finding: &&Document| {
        let of_target =
            finding.get_document("target").is_ok_and(|target| target.get_str("groupName").ok() == Some(group));
        of_target || evidence_of(finding, "Granted through groups").is_some_and(|line| line.contains(group))
    };
    found.iter().filter(names).filter_map(|finding| finding.get_str("type").ok()).collect()
}

/// A group nobody has is one finding : what it would open is told with it, and deleting it is the fix. Whoever gets the
/// group brings the findings of the tables back.
#[test]
fn a_group_nobody_has_is_one_finding() {
    let found = findings(&with_an_open_group(Some(vec!["admin"])));
    assert_eq!(because_of(&found, "full_permission_group"), ["GROUP_UNUSED"]);
    let unused = found.iter().find(|finding| finding.get_str("type").ok() == Some("GROUP_UNUSED")).expect("the group");
    assert_eq!(
        unused.get_str("title").ok(),
        Some("Nobody uses the group \"full_permission_group\", which would open 5 tables")
    );
    assert_eq!(unused.get_str("severity").ok(), Some("LOW"));
    assert!(
        evidence_of(unused, "Tables it would open")
            .is_some_and(|line| line.contains("sql:shop:invoices") && line.contains("sql:shop:users"))
    );
    let [delete] = actions_of(unused, "DELETE_GROUP")[..] else { panic!("one way to delete it") };
    assert_eq!(param(delete, "groupId"), Some("id-full_permission_group"));
    let changes =
        delete.get_document("repository").and_then(|repository| repository.get_array("changes")).expect("a change");
    assert_eq!(
        changes[0].as_document(),
        Some(&doc! { "change": "DELETE", "file": "src/groups/full_permission_group/full_permission_group.yaml" })
    );
    // Only the table the application reaches is looked at.
    assert_eq!(kinds(&about(&found, "invoices")), Vec::<&str>::new());
    assert_eq!(kinds(&about(&found, "orders")), ["ROW_SCOPE_MISSING"]);

    // An API user which is in it, a person who has it, and persons nobody could ask.
    let mut with_user = with_an_open_group(Some(vec![]));
    with_user.insert(
        "apiUsers",
        vec![doc! { "_id": "u2", "name": "tool", "username": "tool", "groupNames": ["app", "full_permission_group"], "active": true }],
    );
    let of_a_person = with_an_open_group(Some(vec!["admin", "full_permission_group"]));
    let unknown = with_an_open_group(None);
    for (account, name) in [(&with_user, "an API user"), (&of_a_person, "a person"), (&unknown, "not known")] {
        let found = findings(account);
        assert_eq!(kinds(&about(&found, "invoices")), ["ROW_SCOPE_MISSING"], "{name}");
        assert!(because_of(&found, "full_permission_group").contains(&"GROUP_ALL_INSTANCES"), "{name}");
    }
    // An API user which is switched off has nothing, and is named.
    let mut asleep = with_an_open_group(Some(vec![]));
    asleep.insert(
        "apiUsers",
        vec![
            doc! { "_id": "u1", "name": "app", "username": "app", "groupNames": ["app"], "active": true },
            doc! { "_id": "u2", "name": "old", "username": "old", "groupNames": ["full_permission_group"], "active": false },
        ],
    );
    let found = findings(&asleep);
    let unused = found.iter().find(|finding| finding.get_str("type").ok() == Some("GROUP_UNUSED")).expect("the group");
    assert_eq!(evidence_of(unused, "API users in it which are switched off"), Some("old"));
}

/// The tables only a flag of a group opens go with the finding of the flag, the ones another group reaches do not.
#[test]
fn the_tables_a_flag_opens_have_one_cause() {
    let found = findings(&with_an_open_group(Some(vec!["full_permission_group"])));
    let flag =
        found.iter().find(|finding| finding.get_str("type").ok() == Some("GROUP_ALL_INSTANCES")).expect("the flag");
    let key = flag.get_str("key").expect("a key");
    let cause = |table: &str| {
        about(&found, table)[0]
            .get_document("cause")
            .ok()
            .and_then(|cause| cause.get_str("key").ok().map(str::to_owned))
    };
    for table in ["invoices", "tickets", "carts", "users"] {
        assert_eq!(cause(table).as_deref(), Some(key), "{table}");
    }
    assert_eq!(cause("orders"), None, "the application reaches the orders by name");
    // The four tables, and the `user_type` of the users which persons could write.
    assert_eq!(flag.get_i64("closes").ok(), Some(5));
    assert!(
        evidence_of(flag, "Findings with this cause")
            .is_some_and(|line| line.starts_with("5 : ") && line.contains("shop.invoices"))
    );
    // Nothing asks for the token of a person : the tables of persons have that one cause.
    let mut open = account(vec![
        table("orders", &["id!", "user_id!"], &["user_id -> users"]),
        table("invoices", &["id!", "user_id!"], &["user_id -> users"]),
    ]);
    open.insert("defaultSecretAuthProviders", Bson::Null);
    let found = findings(&open);
    let anywhere = found
        .iter()
        .find(|finding| finding.get_str("type").ok() == Some("NO_PERSON_TOKEN_ANYWHERE"))
        .expect("nothing asks");
    assert_eq!(anywhere.get_i64("closes").ok(), Some(2));
    for table in ["orders", "invoices"] {
        let finding = about(&found, table)[0];
        assert_eq!(finding.get_str("type").ok(), Some("ROW_SCOPE_NO_PERSON_TOKEN"));
        assert!(finding.contains_key("cause"), "{table}");
    }
}

/// A table the database alone knows is understood as one with a schema : its foreign key says whose its rows are.
#[test]
fn a_table_without_a_schema_is_owned_by_its_foreign_key() {
    let mut orders = table("orders", &["id!", "customer_id!", "total"], &["customer_id -> customers"]);
    orders.insert("hasSchema", false);
    orders.insert("fromLiveCatalog", true);
    let mut account = account(vec![orders]);
    // The persons are the rows of `customers`.
    let customers = table("customers", &["id!", "email!", "password!"], &[]);
    account.get_array_mut("collections").expect("collections").push(Bson::Document(customers));
    if let Some(Bson::Document(provider)) = account.get_array_mut("authProviders").expect("providers").first_mut() {
        provider.insert("collection", "customers");
    }
    let found = findings(&account);
    assert_eq!(kinds(&about(&found, "orders")), ["ROW_WRITE_TRUSTED_COLUMN", "ROW_SCOPE_MISSING"]);
    let finding = about(&found, "orders")[1];
    assert_eq!(finding.get_str("severity").ok(), Some("CRITICAL"));
    assert_eq!(param(actions_of(finding, "ADD_ROW_SCOPE_HOOK")[0], "ownerColumn"), Some("customer_id"));
}

/// The settings of a table, as the scan reads them.
fn settings_of(table: &str, said: Document) -> Document {
    let mut settings = doc! {
        "_id": format!("settings-{table}"), "name": table, "instanceName": "sql", "databaseName": "shop",
        "collectionName": table, "apiId": COLLECTION_SETTINGS, "code": "",
    };
    settings.extend(said);
    settings
}

fn severity_of(finding: &Document) -> &str {
    finding.get_str("severity").unwrap_or_default()
}

/// The actions of a finding, by their kinds, the recommended ones with a `*`.
fn offered(finding: &Document) -> Vec<String> {
    let star = |action: &Document| if action.get_bool("isRecommended").unwrap_or(false) { "*" } else { "" };
    let actions = finding.get_array("actions").expect("actions");
    actions
        .iter()
        .filter_map(Bson::as_document)
        .map(|action| format!("{}{}", action.get_str("kind").unwrap_or_default(), star(action)))
        .collect()
}

fn wallet() -> Vec<Document> {
    vec![table("wallet", &["id!", "user_id!", "amount!", "status", "note"], &["user_id -> users"])]
}

/// A perfect row scoping hook of a table : the code the report offers.
fn scope_hook(table: &str, column: &str) -> Document {
    let code = crate::security::fix_templates::row_scope_hook_code(&crate::security::fix_templates::RowScopeHook {
        level: "COLLECTION".to_owned(),
        owner_column: column.to_owned(),
        identity: "authAMDB".to_owned(),
        identity_field: "id".to_owned(),
        deny_unscopable_apis: true,
        stamp_owner_on_writes: true,
        guard_internal_calls: true,
        ..Default::default()
    });
    hook(table, "scope", &code)
}

/// A credit of any amount on their own wallet is a row of their own : the hook which scopes the rows says nothing of it.
#[test]
fn persons_do_not_decide_what_the_system_should() {
    let scoped = |account: Document| with(account, "hooks", vec![Bson::Document(scope_hook("wallet", "user_id"))]);
    let found = findings(&scoped(account(wallet())));
    let of_the_wallet = about(&found, "wallet");
    assert_eq!(kinds(&of_the_wallet), ["ROW_WRITE_TRUSTED_COLUMN"]);
    let finding = of_the_wallet[0];
    assert_eq!(severity_of(finding), "HIGH");
    assert_eq!(
        finding.get_str("title").ok(),
        Some("Persons decide \"amount\", \"status\" of their rows of \"wallet\"")
    );
    assert_eq!(
        evidence_of(finding, "Columns with money or a quantity somebody is charged or paid for"),
        Some("amount")
    );
    assert_eq!(evidence_of(finding, "Columns with a state somebody else decides"), Some("status"));
    // A wallet needs its amount : read-only for the group, nobody could save one any more (with it 403, without it 400).
    assert_eq!(
        offered(finding),
        ["SET_SERVER_WRITES*", "SET_COLUMN_RULES", "REVOKE_GRANT", "MARK_WRITABLE_COLUMNS", "OPEN_PAGE"]
    );
    let [rules] = actions_of(finding, "SET_COLUMN_RULES")[..] else { panic!("one group") };
    assert!(
        rules
            .get_str("description")
            .expect("a description")
            .contains("A row needs amount : who leaves it out gets 400")
    );
    let [writes] = actions_of(finding, "SET_SERVER_WRITES")[..] else { panic!("one table") };
    assert_eq!(
        writes.get_document("choices").expect("choices"),
        &doc! { "columns": ["amount", "status"], "values": { "amount": "0" } }
    );
    let [revoke] = actions_of(finding, "REVOKE_GRANT")[..] else { panic!("one group") };
    let values = revoke.get_document("params").and_then(|params| params.get_array("grantValues")).expect("grants");
    let values: Vec<&str> = values.iter().filter_map(Bson::as_str).collect();
    assert_eq!(values, ["sql:shop:wallet:SCHEMA_POST_BULK_INSERT", "sql:shop:wallet:SCHEMA_PUT_UPDATE_BY_ID"]);
    // Without the hook the finding is there beside the one of the rows.
    assert_eq!(
        kinds(&about(&findings(&account(wallet())), "wallet")),
        ["ROW_WRITE_TRUSTED_COLUMN", "ROW_SCOPE_MISSING"]
    );

    // Closed by the rules of the columns of the group : the columns which stay writable are the ones asked about.
    let mut rules = Document::new();
    for column in ["id", "user_id", "amount", "status", "note"] {
        rules.insert(column, doc! { "allowRead": true, "allowWrite": !matches!(column, "amount" | "status") });
    }
    let with_rules = |rules: Document| {
        let mut account = scoped(account(wallet()));
        if let Some(Bson::Document(group)) = account.get_array_mut("groups").expect("groups").first_mut() {
            group.insert("fields", doc! { "sql": { "shop": { "wallet": rules } } });
        }
        findings(&account)
    };
    assert_eq!(kinds(&about(&with_rules(rules.clone()), "wallet")), Vec::<&str>::new());
    rules.insert("status", doc! { "allowRead": true, "allowWrite": true });
    let found = with_rules(rules);
    let of_the_status = about(&found, "wallet")[0];
    assert_eq!((severity_of(of_the_status), evidence_of(of_the_status, "Groups which may")), ("MEDIUM", Some("app")));

    // Only reads are granted.
    let mut reads = scoped(account(wallet()));
    reads.insert("groups", vec![group("app", &["wallet"], &["SCHEMA_GET_ALL", "SCHEMA_POST_QUERY"])]);
    assert_eq!(kinds(&about(&findings(&reads), "wallet")), Vec::<&str>::new());

    // Somebody said that persons may write the state : asked once, and the money is still told.
    let settings = settings_of("wallet", doc! { "personsMayWrite": ["status"] });
    let found = findings(&with(scoped(account(wallet())), "apiSettings", vec![settings]));
    assert_eq!(
        found.iter().filter(|finding| finding.get_str("type").ok() == Some("ROW_WRITE_TRUSTED_COLUMN")).count(),
        1
    );
    assert_eq!(evidence_of(about(&found, "wallet")[0], "Columns with a state somebody else decides"), None);
    let settings = settings_of("wallet", doc! { "personsMayWrite": ["status", "amount"] });
    let found = findings(&with(scoped(account(wallet())), "apiSettings", vec![settings]));
    assert_eq!(kinds(&about(&found, "wallet")), Vec::<&str>::new());
}

/// Which of the fixes fits a column is told by the schema and by the code : a column a row can go without may be read-only for
/// the group, unless a custom API of the same persons writes it. What the server writes is asked about no more.
#[test]
fn a_column_is_closed_the_way_which_breaks_nothing() {
    let wallet = |amount: &str| vec![table("wallet", &["id!", "user_id!", amount, "note"], &["user_id -> users"])];
    let scoped =
        |tables: Vec<Document>| with(account(tables), "hooks", vec![Bson::Document(scope_hook("wallet", "user_id"))]);
    let trusted = |account: &Document| {
        let found = findings(account);
        let mut found = about(&found, "wallet").into_iter().cloned();
        found.find(|finding| finding.get_str("type").ok() == Some("ROW_WRITE_TRUSTED_COLUMN"))
    };
    let finding = trusted(&scoped(wallet("amount"))).expect("the finding");
    assert_eq!(
        offered(&finding),
        ["SET_SERVER_WRITES", "SET_COLUMN_RULES*", "REVOKE_GRANT", "MARK_WRITABLE_COLUMNS", "OPEN_PAGE"]
    );
    assert_eq!(evidence_of(&finding, "Custom APIs which write the table"), None);

    // A custom API of the same persons writes the column, itself or through a class : the rules of the group would bind it.
    let unit = |kind: &str, name: &str, code: &str| {
        let is_api = kind == "CUSTOM_API";
        Bson::Document(doc! {
            "kind": kind, "role": if is_api { "CUSTOM_API" } else { "PLAIN" }, "docId": format!("id-{name}"), "name": name,
            "collection": if is_api { "am_custom_apis" } else { "am_utility_classes" }, "codeLanguage": "typescript",
            "public": false, "code": code, "place": { "field": "functionCode", "versioned": true },
            "pageRoute": "/api-info/custom-api", "gitPath": if is_api { Bson::Null } else { Bson::from(format!("src/utility_classes/{name}/{name}.ts")) },
        })
    };
    let saves = "async function main(g) {\n  const row = { user_id: g.req.auth.users_token.id, amount: 5 };\n  return g.sys.db.saveSingleOrMultiple({ instance: 'sql', database: 'shop', collection: 'wallet', saveData: row });\n}\nmodule.exports = main;";
    let with_code = |units: Vec<Bson>| with(scoped(wallet("amount")), "codeUnits", units);
    let finding = trusted(&with_code(vec![unit("CUSTOM_API", "Top up", saves)])).expect("the finding");
    assert_eq!(offered(&finding)[..2], ["SET_SERVER_WRITES*", "SET_COLUMN_RULES"]);
    let named = evidence_of(&finding, "Custom APIs which write the table").expect("the API");
    assert!(named.starts_with("Top up (line 3) : "), "{named}");
    // One which writes another column of the table breaks nothing.
    let other = saves.replace("amount: 5", "note: 'hello'");
    let finding = trusted(&with_code(vec![unit("CUSTOM_API", "Add note", &other)])).expect("the finding");
    assert_eq!(offered(&finding)[..2], ["SET_SERVER_WRITES", "SET_COLUMN_RULES*"]);
    assert!(evidence_of(&finding, "Custom APIs which write the table").is_some());

    // The server writes the column : closed, for every person and every API of the table.
    for amount in ["amount", "amount!"] {
        let settings = settings_of("wallet", doc! { "serverWrites": { "amount": 0 } });
        assert_eq!(trusted(&with(scoped(wallet(amount)), "apiSettings", vec![settings])), None, "{amount}");
    }
    let settings = settings_of("wallet", doc! { "serverWrites": { "note": "" } });
    assert!(trusted(&with(scoped(wallet("amount")), "apiSettings", vec![settings])).is_some(), "another column");
}

/// An address out of a table is one of the account while only the system writes it. One persons write is as good as an
/// address of the request.
#[test]
fn an_address_out_of_a_table_is_asked_about_when_persons_write_it() {
    let tables = || vec![table("webhooks", &["id!", "user_id!", "url"], &["user_id -> users"])];
    let unit = |name: &str, code: &str| {
        Bson::Document(doc! {
            "kind": "CUSTOM_API", "role": "CUSTOM_API", "collection": "am_custom_apis", "docId": format!("id-{name}"),
            "name": name, "codeLanguage": "typescript", "public": false, "code": code,
            "place": { "field": "functionCode", "versioned": true }, "pageRoute": "/api-info/custom-api",
        })
    };
    let calls = "async function main(g) {\n  const hooks = await g.sys.db.query({ instance: 'sql', database: 'shop', collection: 'webhooks', find: { user_id: g.req.auth.users_token.id } });\n  for (const hook of hooks) await g.sys.system.callExternalApi({ url: hook.url, method: 'POST', body: {} });\n}\nmodule.exports = main;";
    let told = |account: Document| {
        let found = findings(&account);
        let mut found = found.into_iter().filter(|finding| finding.get_str("type").ok() == Some("CODE_SSRF"));
        let first = found.next();
        assert!(found.next().is_none(), "one finding for one call");
        first
    };
    let account_with = |apis: &[&str], units: Vec<Bson>| {
        let account = with(account(tables()), "codeUnits", units);
        with(account, "groups", vec![group("app", &["webhooks"], apis)])
    };
    let finding = told(account_with(&READS_AND_SAVES, vec![unit("Notify", calls)])).expect("persons write the address");
    assert_eq!(
        evidence_of(&finding, "Who writes the address"),
        Some("\"url\" of \"webhooks\" : the group \"app\" lets a person write it through the APIs of the table")
    );
    // Nobody but the system writes it.
    let reads = ["SCHEMA_GET_ALL", "SCHEMA_POST_QUERY"];
    assert_eq!(told(account_with(&reads, vec![unit("Notify", calls)])), None);
    let settings = settings_of("webhooks", doc! { "serverWrites": { "url": "" } });
    let kept = with(account_with(&READS_AND_SAVES, vec![unit("Notify", calls)]), "apiSettings", vec![settings]);
    assert_eq!(told(kept), None);
    // A custom API which saves what the caller sends is one more way in.
    let saves = "async function main(g) {\n  const row = { user_id: g.req.auth.users_token.id, url: g.req.body.url };\n  return g.sys.db.saveSingleOrMultiple({ instance: 'sql', database: 'shop', collection: 'webhooks', saveData: row });\n}\nmodule.exports = main;";
    let finding =
        told(account_with(&reads, vec![unit("Notify", calls), unit("Save hook", saves)])).expect("through the API");
    assert_eq!(
        evidence_of(&finding, "Who writes the address"),
        Some("\"url\" of \"webhooks\" : the custom API \"Save hook\" (line 3) saves what the caller sends")
    );
}

/// A line of a utility class is one thing to mend, however many codes lead to it : told once, with the change of the class. Of
/// two tables with a column of one name only the one persons write leads anywhere.
#[test]
fn an_address_a_class_calls_is_told_once_where_it_is_called() {
    let tables = || {
        vec![
            table("webhooks", &["id!", "user_id!", "url"], &["user_id -> users"]),
            table("partners", &["id!", "name!", "url!"], &[]),
        ]
    };
    let unit = |kind: &str, name: &str, code: &str| {
        let is_api = kind == "CUSTOM_API";
        Bson::Document(doc! {
            "kind": kind, "role": if is_api { "CUSTOM_API" } else { "PLAIN" }, "docId": format!("id-{name}"), "name": name,
            "collection": if is_api { "am_custom_apis" } else { "am_utility_classes" }, "codeLanguage": "typescript",
            "public": false, "code": code, "place": { "field": "functionCode", "versioned": true },
            "pageRoute": if is_api { "/api-info/custom-api" } else { "/utility-classes" },
            "gitPath": if is_api { Bson::Null } else { Bson::from(format!("src/utility_classes/{name}/{name}.ts")) },
        })
    };
    let class_of = |name: &str, table: &str| {
        format!(
            "class {name} {{\n    place = {{ instance: 'sql', database: 'shop', collection: '{table}' }};\n    async find(g: any, find: any) {{ return g.sys.db.query({{ ...this.place, find }}); }}\n    async add(g: any, saveData: any) {{ return g.sys.db.saveSingleOrMultiple({{ ...this.place, saveData }}); }}\n    async each(g: any, work: (row: any) => Promise<void>) {{ for (const row of await this.find(g, {{ is_open: true }})) await work(row); }}\n}}\nexport = new {name}();"
        )
    };
    let (hooks, partners) = (class_of("Webhooks", "webhooks"), class_of("Partners", "partners"));
    let sender = "class Sender {\n    async send(g: any, row: any, body: any) {\n        return g.sys.system.callExternalApi({ url: row.url, method: 'POST', body });\n    }\n    async post(g: any, url: string) {\n        return g.sys.system.callExternalApi({ url, method: 'POST' });\n    }\n}\nexport = new Sender();";
    let imports = "import * as Webhooks from 'Webhooks';\nimport * as Partners from 'Partners';\nimport * as Sender from 'Sender';\nimport * as Access from 'Access';\n";
    let api = |body: &str| format!("{imports}async function main(g: any) {{\n{body}\n}}\nmodule.exports = main;");
    let access = "class Access {\n    assertRoot(g: any) { if (g.req.auth.users_token.role !== 'ROOT') throw new Error('No'); }\n}\nexport = new Access();";
    let told = |apis: &[(&str, &str)]| {
        let mut units: Vec<Bson> = apis.iter().map(|(name, body)| unit("CUSTOM_API", name, &api(body))).collect();
        for (name, code) in
            [("Webhooks", hooks.as_str()), ("Partners", &partners), ("Sender", sender), ("Access", access)]
        {
            units.push(unit("UTILITY_CLASS", name, code));
        }
        // (The group may read both tables, and write none.)
        let readers = vec![group("app", &["webhooks", "partners"], &["SCHEMA_GET_ALL"])];
        let found = findings(&with(with(account(tables()), "codeUnits", units), "groups", readers));
        found.into_iter().filter(|finding| finding.get_str("type").ok() == Some("CODE_SSRF")).collect::<Vec<_>>()
    };
    let saves = ("Save hook", "return Webhooks.add(g, { user_id: g.req.auth.users_token.id, url: g.req.body.url });");
    let notify = (
        "Notify",
        "for (const hook of await Webhooks.find(g, { is_open: true })) await Sender.send(g, hook, { at: 1 });\nawait Webhooks.each(g, async (hook) => { await Sender.send(g, hook, { at: 2 }); });",
    );
    let test = (
        "Test hook",
        "const [hook] = await Webhooks.find(g, { user_id: g.req.auth.users_token.id });\nreturn Sender.send(g, hook, {});",
    );
    let ask = ("Ask partners", "await Partners.each(g, async (partner) => { await Sender.send(g, partner, {}); });");

    let found = told(&[saves, notify, test, ask]);
    let [finding] = found.as_slice() else { panic!("one line, one finding : {found:#?}") };
    let text = |key: &str| finding.get_str(key).unwrap_or_default().to_owned();
    assert_eq!(text("title"), "The code calls an address which stands in a table : Utility class \"Sender\", line 3");
    assert_eq!(text("severity"), "HIGH");
    let target = finding.get_document("target").expect("a target");
    assert_eq!((target.get_str("codeDocId").ok(), target.get_i64("line").ok()), (Some("id-Sender"), Some(3)));
    assert_eq!(
        evidence_of(finding, "Comes from"),
        Some("Custom API \"Notify\" (lines 6, 7), Custom API \"Test hook\" (line 7)")
    );
    assert_eq!(
        evidence_of(finding, "Who writes the address"),
        Some("\"url\" of \"webhooks\" : the custom API \"Save hook\" (line 6) saves what the caller sends")
    );
    assert!(evidence_of(finding, "Way").is_some_and(|way| way.starts_with("Notify, line 6 → Sender.send, line 3")));
    // One click mends the class.
    assert_eq!(offered(finding), ["APPLY_CODE_FIX*", "OPEN_PAGE"]);
    let fix = finding.get_array("actions").expect("actions")[0].as_document().expect("an action");
    let params = fix.get_document("params").expect("params");
    assert_eq!(params.get_str("codeDocId").ok(), Some("id-Sender"));
    assert_eq!(params.get_str("codeHash").ok(), Some(am_crypto::hash::sha1_hex(sender.as_bytes()).as_str()));
    let start = usize::try_from(params.get_i64("start").expect("a place")).expect("a place");
    assert!(sender[..start].ends_with("callExternalApi({") && sender[start..].starts_with(" url: row.url"), "{start}");
    // Its key is the one of the class : a code more which leads there is no new finding.
    assert_eq!(told(&[saves, test, ask])[0].get_str("key").ok(), finding.get_str("key").ok());

    // Nobody but the system writes the addresses of partners, and only root the ones of webhooks here.
    assert_eq!(told(&[notify, test, ask]), Vec::<Document>::new());
    let by_root = (
        "Save hook",
        "Access.assertRoot(g);\nreturn Webhooks.add(g, { user_id: g.req.body.user_id, url: g.req.body.url });",
    );
    assert_eq!(told(&[by_root, notify, test, ask]), Vec::<Document>::new());

    // An address of the request itself is told where it is handed over, and mended in the class all the same.
    let found = told(&[("Try", "return Sender.post(g, g.req.body.url);")]);
    let [finding] = found.as_slice() else { panic!("{found:#?}") };
    assert_eq!(
        finding.get_str("title").ok(),
        Some("The code calls an address the caller chooses (Sender.post) : Custom API \"Try\", line 6")
    );
    assert_eq!(offered(finding), ["APPLY_CODE_FIX*", "OPEN_PAGE", "OPEN_PAGE"]);
    let fix = finding.get_array("actions").expect("actions")[0].as_document().expect("an action");
    assert!(fix.get_str("label").is_ok_and(|label| label.ends_with(" in \"Sender\"")), "{fix}");
    assert_eq!(fix.get_document("params").and_then(|params| params.get_str("codeDocId")).ok(), Some("id-Sender"));
    // The change of the file in git is the one of the class too.
    let file = fix.to_string();
    assert!(file.contains("src/utility_classes/Sender/Sender.ts") && !file.contains("Custom API"), "{file}");
}

/// A pre-hook which writes the column, or takes it out of what is sent, decides it. One which only reads it may check it.
#[test]
fn a_hook_which_decides_a_column_closes_it() {
    let hooked = |statements: &str| {
        let code = format!(
            "import * as T from 'types';\nasync function main(g: T.IAMGlobal) {{\n    const rows = [].concat(g.req.body as any);\n    {statements}\n}}\nmodule.exports = main;"
        );
        let hooks =
            vec![Bson::Document(scope_hook("wallet", "user_id")), Bson::Document(hook("wallet", "amounts", &code))];
        let found = findings(&with(account(wallet()), "hooks", hooks));
        let trusted: Vec<(String, String)> = about(&found, "wallet")
            .iter()
            .filter(|finding| finding.get_str("type").ok() == Some("ROW_WRITE_TRUSTED_COLUMN"))
            .map(|finding| {
                let columns =
                    finding.get_document("target").and_then(|target| target.get_array("columns")).expect("columns");
                let columns: Vec<&str> = columns.iter().filter_map(Bson::as_str).collect();
                (severity_of(finding).to_owned(), columns.join(","))
            })
            .collect();
        trusted
    };
    let told = |severity: &str, columns: &str| vec![(severity.to_owned(), columns.to_owned())];
    assert_eq!(hooked("for (const row of rows) { row.amount = 0; row.status = 'new'; }"), []);
    assert_eq!(hooked("for (const row of rows) { delete row.amount; delete row['status']; }"), []);
    assert_eq!(hooked("for (const row of rows) { row.amount = 0; }"), told("MEDIUM", "status"));
    assert_eq!(
        hooked("for (const row of rows) { if (row.amount > 0) throw new Error('No'); }"),
        told("MEDIUM", "amount,status")
    );
    assert_eq!(hooked("console.log(rows.length);"), told("HIGH", "amount,status"));
}

/// Countries and states : a setting in git says that everybody may read them, and the report offers it where nothing of a
/// table leads to a person.
#[test]
fn a_list_everybody_reads_is_said_so() {
    let countries = || {
        vec![
            table("countries", &["id!", "name!", "iso2!"], &[]),
            table("states", &["id!", "name!", "country_id!"], &["country_id -> countries"]),
        ]
    };
    let reads = |account: Document| {
        with(account, "groups", vec![group("app", &["countries", "states"], &["SCHEMA_GET_ALL", "SCHEMA_POST_QUERY"])])
    };
    let found = findings(&reads(account(countries())));
    for name in ["countries", "states"] {
        let finding = about(&found, name)[0];
        assert_eq!((kinds(&[finding]), severity_of(finding)), (vec!["ROW_SCOPE_MISSING"], "MEDIUM"));
        let first = finding.get_array("actions").expect("actions")[0].as_document().expect("an action");
        assert_eq!(
            (param(first, "rowAccess"), first.get_bool("isRecommended").ok()),
            (Some("shared"), Some(true)),
            "{name}"
        );
        assert_eq!(offered(finding).iter().filter(|action| action.ends_with('*')).count(), 1, "{:?}", offered(finding));
    }
    // A table with something personal in it is no such list, and may still be one : offered last, never recommended.
    let people = vec![table("contacts", &["id!", "full_name", "phone"], &[])];
    let found = findings(&with(account(people), "groups", vec![group("app", &["contacts"], &["SCHEMA_GET_ALL"])]));
    let finding = about(&found, "contacts")[0];
    let shared: Vec<Option<bool>> = actions_of(finding, "SET_ROW_ACCESS")
        .iter()
        .filter(|action| param(action, "rowAccess") == Some("shared"))
        .map(|action| action.get_bool("isRecommended").ok())
        .collect();
    assert_eq!(shared, [Some(false)]);

    // Said : nothing is found, until persons may write it.
    let settings = || vec![settings_of("countries", doc! { "rowAccess": "shared" })];
    let found = findings(&with(reads(account(countries())), "apiSettings", settings()));
    assert_eq!(kinds(&about(&found, "countries")), Vec::<&str>::new());
    assert_eq!(kinds(&about(&found, "states")), ["ROW_SCOPE_MISSING"]);
    let writes = with(account(countries()), "apiSettings", settings());
    let writes = with(
        writes,
        "groups",
        vec![group("app", &["countries"], &["SCHEMA_GET_ALL", "SCHEMA_POST_BULK_INSERT", "SCHEMA_DELETE_BY_ID"])],
    );
    let found = findings(&writes);
    let finding = about(&found, "countries")[0];
    assert_eq!((kinds(&about(&found, "countries")), severity_of(finding)), (vec!["SHARED_TABLE_WRITABLE"], "HIGH"));
    assert_eq!(offered(finding), ["REVOKE_GRANT*", "OPEN_PAGE"]);
    let revoked = actions_of(finding, "REVOKE_GRANT")[0]
        .get_document("params")
        .and_then(|params| params.get_array("grantValues"))
        .expect("grants");
    let revoked: Vec<&str> = revoked.iter().filter_map(Bson::as_str).collect();
    assert_eq!(revoked, ["sql:shop:countries:SCHEMA_POST_BULK_INSERT", "sql:shop:countries:SCHEMA_DELETE_BY_ID"]);
    // The table of the logins is never a list for everybody.
    let users = with(account(vec![]), "apiSettings", vec![settings_of("users", doc! { "rowAccess": "shared" })]);
    let users = with(users, "groups", vec![group("app", &["users"], &["SCHEMA_GET_ALL"])]);
    assert_eq!(severity_of(about(&findings(&users), "users")[0]), "CRITICAL");
}

/// The setting is the fix which is recommended : the same owner and the same way as the hook, which stays the second one.
#[test]
fn the_settings_of_a_table_are_the_first_fix() {
    let orders = || vec![table("orders", &["id!", "user_id!", "note"], &["user_id -> users"])];
    let found = findings(&account(orders()));
    let finding = about(&found, "orders")[0];
    assert_eq!(offered(finding), ["SET_ROW_ACCESS*", "ADD_ROW_SCOPE_HOOK", "OPEN_PAGE"]);
    let owner = actions_of(finding, "SET_ROW_ACCESS")[0];
    for (key, value) in
        [("rowAccess", "owner"), ("ownerColumn", "user_id"), ("identity", "authAMDB"), ("identityField", "id")]
    {
        assert_eq!(param(owner, key), Some(value), "{key}");
    }
    let settings = crate::security::fix_templates::row_access_of_action(owner.get_document("params").expect("params"))
        .expect("settings");
    assert_eq!(settings[1].1.as_document(), Some(&doc! { "column": "user_id", "identity": "authAMDB.id" }));
    // Two ways to a person : each as a setting and as a hook, the settings first, one of the four recommended.
    let found = findings(&account(tickets("ticket_id!")));
    let messages = about(&found, "ticket_messages")[0];
    assert_eq!(
        offered(messages),
        ["SET_ROW_ACCESS*", "SET_ROW_ACCESS", "ADD_ROW_SCOPE_HOOK", "ADD_ROW_SCOPE_HOOK", "OPEN_PAGE"]
    );
    let labels: Vec<&str> = messages.get_array("actions").expect("actions")[..4]
        .iter()
        .filter_map(|action| action.as_document()?.get_str("label").ok())
        .collect();
    assert!(labels[..2].iter().all(|label| label.ends_with(", in the settings")), "{labels:?}");
    assert!(labels[2..].iter().all(|label| label.ends_with(", with a hook")), "{labels:?}");

    // Said : nothing is open, and the columns only the system decides are still looked at.
    let said = |rows: Vec<Document>, name: &str, said: Document| {
        findings(&with(account(rows), "apiSettings", vec![settings_of(name, said)]))
    };
    let own = |column: &str| doc! { "rowAccess": "owner", "rowOwner": { "column": column, "identity": "authAMDB.id" } };
    assert_eq!(kinds(&about(&said(orders(), "orders", own("user_id")), "orders")), Vec::<&str>::new());
    assert_eq!(kinds(&about(&said(wallet(), "wallet", own("user_id")), "wallet")), ["ROW_WRITE_TRUSTED_COLUMN"]);

    // An owner which is not there, a token the APIs do not ask for, a field the token does not carry, settings nobody can
    // read : told, because the APIs answer nobody then.
    let wrong = |given: Document, problem: &str| {
        let found = said(orders(), "orders", given);
        let finding = about(&found, "orders")[0];
        assert_eq!(
            (kinds(&about(&found, "orders")), severity_of(finding)),
            (vec!["ROW_OWNER_NOT_READY"], "MEDIUM"),
            "{problem}"
        );
        let told = evidence_of(finding, "What is wrong").unwrap_or_default();
        assert!(told.contains(problem), "{told}");
    };
    wrong(own("customer"), "\"orders\" has no column \"customer\"");
    wrong(
        doc! { "rowAccess": "owner", "rowOwner": { "column": "user_id", "identity": "authAMDB.tenant" } },
        "the token does not carry \"tenant\"",
    );
    wrong(
        doc! { "rowAccess": "owner", "rowOwner": { "column": "user_id", "identity": "authSupabase.sub" } },
        "do not ask for a token of authSupabase",
    );
    wrong(doc! { "rowAccess": "owner" }, "can not be read");
    wrong(
        doc! { "rowAccess": "owner", "rowOwner": { "through": { "column": "id", "table": "users", "ownerColumn": "tenant" }, "identity": "authAMDB.id" } },
        "\"users\" has no column \"tenant\"",
    );
}

/// Who sees every row of a limited table is told, from hooks and from settings, and a field of the token which persons can
/// write themselves is the whole table open to them.
#[test]
fn who_sees_all_rows_is_told() {
    let orders = || vec![table("orders", &["id!", "user_id!"], &["user_id -> users"])];
    let code = "import * as T from 'types';\nasync function main(g: T.IAMGlobal) {\n    const person: any = g.req.auth?.authAMDB;\n    if (!person) throw new Error('Please log in.');\n    if (person.user_type === 'ROOT') return;\n    const own = { user_id: person.id };\n    g.req.query.find = { $and: [g.req.query.find || {}, own] } as any;\n    if (g.req.body && typeof g.req.body === 'object') { (g.req.body as any).find = { $and: [(g.req.body as any).find || {}, own] }; for (const row of [].concat(g.req.body as any)) { (row as any).user_id = person.id; } }\n}\nmodule.exports = main;";
    let hooked = || with(account(orders()), "hooks", vec![Bson::Document(hook("orders", "scope", code))]);
    let sees = |account: &Document| -> Vec<String> {
        evaluated(&Snapshot::of(account))
            .sees_all_rows
            .iter()
            .map(|row| {
                format!(
                    "{} : {} : {}",
                    row.get_str("table").unwrap_or_default(),
                    row.get_str("who").unwrap_or_default(),
                    row.get_str("by").unwrap_or_default()
                )
            })
            .collect()
    };
    assert_eq!(
        sees(&hooked()),
        ["shop.orders : persons whose user_type is ROOT (from the token) : the hook \"scope\""]
    );
    // Nobody but the back office writes the users table : no finding.
    assert!(
        findings(&hooked()).iter().all(|finding| finding.get_str("type").ok() != Some("ROW_SCOPE_EXCEPTION_WRITABLE"))
    );

    // The group lets persons write `user_type` : they make themselves ROOT.
    let writable = |account: Document| {
        let apis = ["SCHEMA_GET_BY_ID", "SCHEMA_PUT_UPDATE_BY_ID"];
        let groups = vec![group("app", &["orders"], &READS_AND_SAVES), group("profile", &["users"], &apis)];
        with(account, "groups", groups)
    };
    let found = findings(&writable(hooked()));
    let of_the_exception: Vec<&Document> =
        found.iter().filter(|finding| finding.get_str("type").ok() == Some("ROW_SCOPE_EXCEPTION_WRITABLE")).collect();
    let [finding] = of_the_exception[..] else {
        panic!("one finding : {:?}", kinds(&found.iter().collect::<Vec<_>>()))
    };
    assert_eq!(severity_of(finding), "CRITICAL");
    assert_eq!(evidence_of(finding, "In the tables"), Some("shop.orders (the hook \"scope\")"));
    assert_eq!(evidence_of(finding, "Groups which may"), Some("profile"));
    assert_eq!(finding.get_document("target").and_then(|target| target.get_str("collectionName")).ok(), Some("users"));

    // The same said by the settings of the table.
    let everybody = doc! { "field": "authAMDB.user_type", "values": ["ROOT", "SUPPORT"] };
    let owner = doc! { "rowAccess": "owner", "rowOwner": { "column": "user_id", "identity": "authAMDB.id", "everybody": everybody } };
    let set = || with(account(orders()), "apiSettings", vec![settings_of("orders", owner.clone())]);
    assert_eq!(
        sees(&set()),
        ["shop.orders : persons whose user_type is ROOT or SUPPORT (from the token) : the settings of the table"]
    );
    let found = findings(&writable(set()));
    assert_eq!(
        found.iter().filter(|finding| finding.get_str("type").ok() == Some("ROW_SCOPE_EXCEPTION_WRITABLE")).count(),
        1
    );

    // Two groups which scope nothing for themselves : named with the table.
    let mut of_one_group = hook("orders", "scope", code);
    of_one_group.insert("groupNames", vec!["app"]);
    let groups =
        vec![group("app", &["orders"], &READS_AND_SAVES), group("back_office", &["orders"], &["SCHEMA_GET_ALL"])];
    let partial = with(with(account(orders()), "hooks", vec![Bson::Document(of_one_group)]), "groups", groups);
    assert!(
        sees(&partial)
            .contains(&"shop.orders : whoever has the group back_office : no scoping hook runs for them".to_owned()),
        "{:?}",
        sees(&partial)
    );
}

/// The account of a shop with a second database of the same tables, reached by the same group.
fn two_databases() -> Document {
    let mut account = account(vec![
        table("orders", &["id!", "customer_id!", "total"], &["customer_id -> users"]),
        table("invoices", &["id!", "customer_id!", "amount"], &["customer_id -> users"]),
    ]);
    let again = |value: &Bson| -> Bson {
        let said = am_value::json::to_string(value)
            .replace("sql:shop", "sql:shop_dev")
            .replace("\"databaseName\":\"shop\"", "\"databaseName\":\"shop_dev\"");
        am_value::json::parse(&said).expect("JSON")
    };
    let tables: Vec<Bson> = account.get_array("collections").expect("tables").iter().map(again).collect();
    account.get_array_mut("collections").expect("tables").extend(tables);
    let group = account.get_array("groups").expect("groups")[0].clone();
    let both = again(&group);
    let lists =
        |of: &Bson| of.as_document().and_then(|of| of.get_document("queryParams").ok()).cloned().expect("lists");
    let mut merged = lists(&group);
    for (name, values) in lists(&both) {
        let list = merged.get_array_mut(&name).expect("a list");
        for value in values.as_array().expect("a list") {
            if !list.contains(value) {
                list.push(value.clone());
            }
        }
    }
    let group = account.get_array_mut("groups").expect("groups")[0].as_document_mut().expect("a group");
    group.insert("queryParams", merged);
    account
}

fn with_purpose(mut account: Document, database: &str, purpose: &str) -> Document {
    let settings = doc! {
        "_id": "s1", "name": database, "instanceName": "sql", "databaseName": database, "collectionName": "__DATABASE_SETTINGS__",
        "apiId": "__DATABASE_SETTINGS__", "active": true, "databasePurpose": purpose, "instanceApiSettingCode": "",
    };
    account.insert("apiSettings", vec![settings]);
    account
}

/// The findings as the report lists them : the ones of equal databases combined.
fn combined(account: &Document) -> Vec<Document> {
    let evaluated = evaluated(&Snapshot::of(account));
    let mut found = evaluated.findings;
    crate::security::combine::databases(&mut found, &std::collections::HashSet::new(), &evaluated.purposes);
    found
}

/// Item 20 of the notes : two databases with equal schemas and grants give one list of findings which names both, and each
/// fix is made in both.
#[test]
fn two_equal_databases_give_one_list_of_findings() {
    let account = two_databases();
    let all = findings(&account);
    let of = |database: &str| {
        let is_of = |finding: &&Document| {
            finding.get_document("target").is_ok_and(|target| target.get_str("databaseName").ok() == Some(database))
        };
        all.iter().filter(is_of).count()
    };
    assert!(of("shop") > 0 && of("shop") == of("shop_dev"), "{} and {}", of("shop"), of("shop_dev"));
    let found = combined(&account);
    let tables: Vec<&Document> = found
        .iter()
        .filter(|finding| finding.get_document("target").is_ok_and(|target| target.contains_key("collectionName")))
        .collect();
    assert_eq!(tables.len(), of("shop"), "{:?}", kinds(&tables));
    for finding in &tables {
        let target = finding.get_document("target").expect("a target");
        assert_eq!(target.get_str("databaseName").ok(), Some("shop"), "{target}");
        assert_eq!(target.get_array("alsoIn").ok(), Some(&vec![Bson::from("shop_dev")]), "{target}");
    }
    let orders = about(&found, "orders")
        .into_iter()
        .find(|finding| finding.get_str("type").ok() == Some("ROW_SCOPE_MISSING"))
        .expect("orders");
    let action = actions_of(orders, "SET_ROW_ACCESS")[0];
    let also = action.get_array("also").expect("the other database")[0].as_document().expect("a place");
    assert_eq!(also.get_document("target").and_then(|target| target.get_str("databaseName")).ok(), Some("shop_dev"));
    let files: Vec<&str> = action
        .get_document("repository")
        .and_then(|repository| repository.get_array("changes"))
        .expect("changes")
        .iter()
        .filter_map(|change| change.as_document()?.get_str("file").ok())
        .collect();
    assert_eq!(files.len(), 4, "the settings of both : {files:?}");

    // A table which differs is told apart.
    let mut other = two_databases();
    let tables = other.get_array_mut("collections").expect("tables");
    for table in tables.iter_mut().filter_map(Bson::as_document_mut) {
        if table.get_str("databaseName").ok() == Some("shop_dev")
            && table.get_str("collectionName").ok() == Some("orders")
        {
            table.insert("relations", Vec::<Bson>::new());
            table.insert("links", Vec::<Bson>::new());
            table.insert("columns", vec!["id", "buyer_id", "total"]);
        }
    }
    let found = combined(&other);
    assert!(about(&found, "orders").len() > about(&found, "invoices").len(), "{:?}", kinds(&about(&found, "orders")));
}

/// What a database is for : one for tests weighs a step less, one nobody needs is one finding which closes the others, and one
/// no group reaches gives none.
#[test]
fn a_database_is_reported_as_what_it_is_for() {
    let severity = |found: &[Document], database: &str| -> Vec<String> {
        let of = |finding: &&Document| {
            finding.get_document("target").is_ok_and(|target| {
                target.get_str("databaseName").ok() == Some(database)
                    && target.get_str("collectionName").ok() == Some("orders")
            }) && finding.get_str("type").ok() == Some("ROW_SCOPE_MISSING")
        };
        found.iter().filter(of).map(|finding| finding.get_str("severity").unwrap_or_default().to_owned()).collect()
    };
    let tested = combined(&with_purpose(two_databases(), "shop_dev", "test"));
    assert_eq!(
        (severity(&tested, "shop"), severity(&tested, "shop_dev")),
        (vec!["CRITICAL".to_owned()], vec!["HIGH".to_owned()])
    );

    let unused = with_purpose(two_databases(), "shop_dev", "unused");
    let evaluated = evaluated(&Snapshot::of(&unused));
    let one = evaluated
        .findings
        .iter()
        .find(|finding| finding.get_str("type").ok() == Some("DATABASE_UNUSED_REACHABLE"))
        .expect("one finding");
    assert_eq!(one.get_str("severity").ok(), Some("MEDIUM"));
    let revoke = actions_of(one, "REVOKE_GRANT")[0];
    assert_eq!(
        revoke.get_document("params").and_then(|params| params.get_array("grantValues")).ok(),
        Some(&vec![Bson::from("sql:shop_dev")])
    );
    let cause = |finding: &Document| {
        finding.get_document("cause").ok().and_then(|cause| cause.get_str("key").ok()).map(str::to_owned)
    };
    for finding in evaluated.findings.iter().filter(|finding| {
        finding.get_document("target").is_ok_and(|target| {
            target.get_str("databaseName").ok() == Some("shop_dev") && target.contains_key("collectionName")
        })
    }) {
        assert_eq!(cause(finding).as_deref(), one.get_str("key").ok(), "{finding}");
    }
    let list = evaluated.databases;
    let line = |database: &str| {
        list.iter()
            .filter_map(Bson::as_document)
            .find(|line| line.get_str("databaseName").ok() == Some(database))
            .cloned()
            .expect("a line")
    };
    assert_eq!(line("shop_dev").get_str("purpose").ok(), Some("unused"));

    // Taken from the group, as the fix does it : nothing is left to report of it but its line.
    let mut taken = unused;
    let group = taken.get_array_mut("groups").expect("groups")[0].as_document_mut().expect("a group");
    let lists = group.get_document_mut("queryParams").expect("lists");
    lists.get_array_mut("databaseNames").expect("names").retain(|name| name.as_str() != Some("sql:shop_dev"));
    let after = super::evaluated(&Snapshot::of(&taken));
    assert!(!after.findings.iter().any(|finding| {
        finding.get_document("target").is_ok_and(|target| target.get_str("databaseName").ok() == Some("shop_dev"))
    }));
    let line = after
        .databases
        .iter()
        .filter_map(Bson::as_document)
        .find(|line| line.get_str("databaseName").ok() == Some("shop_dev"))
        .expect("a line");
    assert_eq!(line.get_i64("reached").ok(), Some(0), "{line}");
}
