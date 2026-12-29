//! What somebody accepted, and since when a finding is there, on a real database (`AM_TEST_MONGODB`, `AM_TEST_REDIS`), for every place
//! an account can have code in : over a pull from git, which makes every row anew, over the first scan after 4.8.1, whose keys named
//! the rows, and over both at once.

use std::collections::BTreeMap;
use std::sync::Arc;

use bson::oid::ObjectId;
use bson::{Bson, Document, doc};

use super::super::{actions, scan};
use crate::app::{App, collection};

/// Code with one mistake which is one wherever it runs.
const CODE: &str = "const https = require('https');\nconst agent = new https.Agent({ rejectUnauthorized: false });\nasync function main(g) {\n    return agent;\n}\nmodule.exports = main;";

/// Where the test account has code : each with the item which holds it. All of them have the guid of their collection.
fn items() -> Vec<(&'static str, Document)> {
    let hook = |id: &str, name: &str| doc! { "_id": id, "name": name, "isActive": true, "hookCode": CODE };
    let version = |number: &str, active: bool, hook: Document| doc! { "version": number, "isActive": active, "apiCodeStr": CODE, "postHooks": [hook] };
    vec![
        (
            collection::CUSTOM_APIS,
            // Two versions, whose hooks have one name and the same code.
            doc! {
                "name": "Orders", "path": "/orders", "apiAccessType": "TOKEN_ACCESS", "functionCode": CODE,
                "versions": [version("1", false, hook("65a000000000000000000001", "audit")), version("2", true, hook("65a000000000000000000002", "audit"))],
            },
        ),
        (
            collection::INSTANCE_HOOKS,
            doc! { "instanceName": "m", "preHooks": [hook("65a000000000000000000006", "of all")] },
        ),
        (
            collection::DATABASE_HOOKS,
            doc! { "instanceName": "m", "databaseName": "shop", "preHooks": [hook("65a000000000000000000007", "of the shop")] },
        ),
        (
            collection::INSTANCE_API_HOOKS,
            doc! {
                "instanceName": "m", "databaseName": "shop", "collectionName": "orders", "apiId": "SCHEMA_GET_ALL",
                "postHooks": [hook("65a000000000000000000008", "after")],
            },
        ),
        (
            collection::COLLECTION_HOOKS,
            doc! { "instanceName": "m", "databaseName": "shop", "collectionName": "orders", "preHooks": [hook("65a000000000000000000003", "mine")] },
        ),
        (
            collection::SYSTEM_API_HOOKS,
            doc! { "apiId": "SEND_EMAIL", "preHooks": [hook("65a000000000000000000004", "guard")] },
        ),
        (collection::SCHEDULERS, doc! { "name": "Nightly", "schedulerCode": CODE }),
        (collection::WEB_SOCKET_EVENTS, doc! { "name": "order_changed", "canUserConnectViaWSCode": CODE }),
        (collection::UTILITY_CLASSES, doc! { "name": "Mails", "folderPath": "/", "utilityClassCode": CODE }),
        (
            collection::EVENTS,
            doc! { "name": "paid", "eventListeners": [{ "_id": "65a000000000000000000005", "name": "tell", "apiCodeStr": CODE }] },
        ),
        (collection::PROCESS_INITIALIZERS, doc! { "name": "warm up", "processInitializerCode": CODE }),
        (collection::DATABASE_MIGRATIONS, doc! { "name": "first tables", "dbMigrationScriptCode": CODE }),
        (collection::AUTH_PROVIDERS, doc! { "name": "customers", "fieldsGeneratorFunCode": CODE }),
        (collection::API_USERS, doc! { "name": "Reports", "username": "reports", "groupNames": [] }),
    ]
}

struct Account {
    app: Arc<App>,
    user: Arc<Document>,
    user_id: ObjectId,
}

/// What is known of a finding : its key, its status, the reason, and since when it is there.
type Known = (String, String, String, Bson);

impl Account {
    fn kept(&self, name: &str) -> am_internal_db::Collection<Document> {
        self.app.meta.database().collection::<Document>(name)
    }

    /// The rows of the account as a pull leaves them : the same items, each in a row of another id.
    async fn is_pulled(&self) {
        for (name, _) in items() {
            let row = self.kept(name).find_one(doc! { "user": self.user_id }).await.expect("read").expect("a row");
            self.kept(name).delete_many(doc! { "user": self.user_id }).await.expect("deleted");
            let mut anew = row;
            anew.insert("_id", ObjectId::new());
            self.kept(name).insert_one(anew).await.expect("made anew");
        }
    }

    /// The word 4.8.1 had for each item in the keys : the id of its row.
    async fn ids(&self) -> Vec<(String, String)> {
        let mut ids = Vec::new();
        for (name, _) in items() {
            let row = self.kept(name).find_one(doc! { "user": self.user_id }).await.expect("read").expect("a row");
            ids.push((guid_of(name), row.get_object_id("_id").expect("an id").to_hex()));
        }
        ids
    }

    /// The report as 4.8.1 wrote it, with the ids of the rows in its keys. After a pull, what was accepted comes from `actions.yaml`,
    /// which says less of it.
    async fn has_the_report_of_before(&self, ids: &[(String, String)], accepted_with: &[(String, String)]) {
        let name = |key: &str, ids: &[(String, String)]| {
            ids.iter().fold(key.to_owned(), |key, (guid, id)| key.replace(guid.as_str(), id))
        };
        let mut report = self.report().await;
        for finding in report.get_array_mut("findings").expect("findings").iter_mut().filter_map(Bson::as_document_mut)
        {
            let key = name(finding.get_str("key").expect("a key"), ids);
            finding.insert("key", key);
        }
        let mut skipped = Document::new();
        for (key, skip) in report.get_document("skipped").expect("what was accepted") {
            let mut skip = skip.as_document().cloned().expect("a skip");
            let key = name(key, accepted_with);
            skip.insert("key", &key);
            let compact = super::super::render::compact_target(skip.get("target")).expect("a target");
            skip.insert("target", compact);
            skipped.insert(key, skip);
        }
        report.insert("skipped", skipped);
        let id = report.get("_id").cloned().expect("an id");
        self.kept(scan::MODEL).replace_one(doc! { "_id": id }, report).await.expect("kept");
    }

    async fn report(&self) -> Document {
        scan::get_report(&self.app, self.user_id).await.expect("read").expect("a report")
    }

    async fn scans(&self) -> Document {
        let settings = doc! { "includeLiveCatalog": false };
        let scanned = scan::scan(&self.app, &self.user, "tester", Some(&settings), Vec::new(), &doc! {}).await;
        scanned.expect("a scan").report
    }
}

fn guid_of(name: &str) -> String {
    format!("01M5GUIDOF{}", name.to_ascii_uppercase())
}

/// What a report knows of the mistakes of [`items`], by their types and names.
fn known(report: &Document) -> BTreeMap<String, Vec<Known>> {
    let mut known: BTreeMap<String, Vec<Known>> = BTreeMap::new();
    for finding in report.get_array("findings").expect("findings").iter().filter_map(Bson::as_document) {
        let text = |name: &str| finding.get_str(name).unwrap_or_default().to_owned();
        let target = finding.get_document("target").expect("a target");
        let Some(name) = ["codeName", "apiUserName"].into_iter().find_map(|name| target.get_str(name).ok()) else {
            continue;
        };
        if !["CODE_TLS_VERIFY_DISABLED", "API_USER_NO_GROUPS"].contains(&text("type").as_str()) {
            continue;
        }
        let what = format!("{} {} {name}", text("type"), target.get_str("codeKind").unwrap_or_default());
        let first_seen = finding.get("firstSeenAt").cloned().unwrap_or(Bson::Null);
        known.entry(what).or_default().push((text("key"), text("status"), text("statusNote"), first_seen));
    }
    known.values_mut().for_each(|of_one| of_one.sort_by(|a, b| a.0.cmp(&b.0)));
    known
}

fn files(report: &Document) -> Vec<String> {
    let mut files: Vec<String> = scan::git_files(report).expect("files").into_iter().map(|(name, _)| name).collect();
    files.sort();
    files
}

#[tokio::test]
async fn what_somebody_accepted_outlives_the_rows() {
    let Some((app, _root)) = crate::testing::installation("security_known").await else { return };
    let person = crate::testing::person(&app, "ADMIN", "owner@shop.io", "secret-1").await;
    let user_id = ObjectId::parse_str(person.get_str("_id").expect("an id")).expect("an id");
    let users = app.meta.database().collection::<Document>(collection::USERS);
    let user = Arc::new(users.find_one(doc! { "_id": user_id }).await.expect("read").expect("the person"));
    let account = Account { app, user, user_id };
    for (name, mut item) in items() {
        account.kept(name).delete_many(doc! { "user": user_id }).await.expect("nothing of a new account");
        item.extend(doc! { "_id": ObjectId::new(), "guid": guid_of(name), "user": user_id, "active": true });
        account.kept(name).insert_one(item).await.expect("kept");
    }

    // Each mistake once : the hooks of both versions of the custom API have one name.
    let first = account.scans().await;
    let open = known(&first);
    let names: Vec<(&str, usize)> = open.iter().map(|(name, of_one)| (name.as_str(), of_one.len())).collect();
    let expected = [
        ("API_USER_NO_GROUPS  reports", 1),
        ("CODE_TLS_VERIFY_DISABLED API_HOOK  › after", 1),
        ("CODE_TLS_VERIFY_DISABLED AUTH_PROVIDER customers (Fields Generator)", 1),
        ("CODE_TLS_VERIFY_DISABLED COLLECTION_HOOK  › mine", 1),
        ("CODE_TLS_VERIFY_DISABLED CUSTOM_API Orders", 1),
        ("CODE_TLS_VERIFY_DISABLED CUSTOM_API_HOOK Orders › audit", 2),
        ("CODE_TLS_VERIFY_DISABLED DATABASE_HOOK  › of the shop", 1),
        ("CODE_TLS_VERIFY_DISABLED DATABASE_MIGRATION first tables", 1),
        ("CODE_TLS_VERIFY_DISABLED EVENT_LISTENER paid › tell", 1),
        ("CODE_TLS_VERIFY_DISABLED INSTANCE_HOOK  › of all", 1),
        ("CODE_TLS_VERIFY_DISABLED PROCESS_INITIALIZER warm up", 1),
        ("CODE_TLS_VERIFY_DISABLED SCHEDULER Nightly", 1),
        ("CODE_TLS_VERIFY_DISABLED SYSTEM_API_HOOK  › guard", 1),
        ("CODE_TLS_VERIFY_DISABLED UTILITY_CLASS Mails", 1),
        ("CODE_TLS_VERIFY_DISABLED WEB_SOCKET_EVENT order_changed", 1),
    ];
    assert_eq!(names, expected);
    let ids = account.ids().await;
    for (key, status, ..) in open.values().flatten() {
        assert!(key.contains("|01M5GUIDOF") && ids.iter().all(|(_, id)| !key.contains(id.as_str())), "{key}");
        assert_eq!(status, "OPEN");
    }

    // Every other one is accepted, each with a reason of its own.
    let keys: Vec<String> = open.values().flatten().map(|(key, ..)| key.clone()).collect();
    for key in keys.iter().step_by(2) {
        let asked = doc! { "findingKey": key, "kind": "SKIP", "params": { "reason": format!("fine : {key}") } };
        actions::apply(&account.app, &account.user, "Diya", &asked).await.expect("accepted");
    }
    let decided = known(&account.report().await);
    for (key, status, reason, _) in decided.values().flatten() {
        let is_accepted = keys.iter().step_by(2).any(|accepted| accepted == key);
        let expected = if is_accepted { ("SKIPPED", format!("fine : {key}")) } else { ("OPEN", String::new()) };
        assert_eq!((status.as_str(), reason.as_str()), (expected.0, expected.1.as_str()), "{key}");
    }
    let named = files(&account.scans().await);

    // A pull : everything is what it was, nothing is told as fixed or as new, and each file has its name.
    account.is_pulled().await;
    let report = account.scans().await;
    assert_eq!(known(&report), decided, "after a pull");
    assert_eq!(files(&report), named, "after a pull");
    let of_now = account.ids().await;
    assert!(ids.iter().zip(&of_now).all(|((guid, before), (same, now))| guid == same && before != now), "other rows");
    // The actions of the page go by the rows of now.
    for finding in report.get_array("findings").expect("findings").iter().filter_map(Bson::as_document) {
        let target = finding.get_document("target").expect("a target");
        if let Ok(id) = target.get_str("codeDocId") {
            assert!(of_now.iter().any(|(_, now)| now == id), "{target}");
        }
    }

    // The first scan after 4.8.1, with the rows its report names.
    account.has_the_report_of_before(&of_now, &of_now).await;
    let before = known(&account.report().await);
    assert!(before.values().flatten().all(|(key, ..)| !key.contains("01M5GUIDOF")), "{before:?}");
    assert_eq!(known(&account.scans().await), decided, "after 4.8.1");
    // A pull came between.
    account.has_the_report_of_before(&of_now, &of_now).await;
    account.is_pulled().await;
    assert_eq!(known(&account.scans().await), decided, "after 4.8.1 and a pull");
    // Several did : what was accepted names the rows of another time than the report.
    account.has_the_report_of_before(&account.ids().await, &ids).await;
    account.is_pulled().await;
    let report = account.scans().await;
    assert_eq!(known(&report), decided, "after 4.8.1 and several pulls");
    assert_eq!(files(&report), named);
    let skipped = report.get_document("skipped").expect("what was accepted");
    assert_eq!(skipped.len(), keys.len().div_ceil(2), "each once : {:?}", skipped.keys().collect::<Vec<_>>());

    // One which is not accepted any more stays open, whatever comes.
    let key = keys.first().expect("a key");
    let asked = doc! { "findingKey": key, "kind": "UNSKIP", "params": {} };
    actions::apply(&account.app, &account.user, "Diya", &asked).await.expect("open again");
    account.is_pulled().await;
    let status =
        known(&account.scans().await).into_values().flatten().find(|(of, ..)| of == key).map(|(_, status, ..)| status);
    assert_eq!(status.as_deref(), Some("OPEN"));

    // The mistake is mended in one of them : that one alone is told as fixed, once.
    let mended = CODE.replace("rejectUnauthorized: false", "rejectUnauthorized: true");
    let class = account.kept(collection::UTILITY_CLASSES);
    let change = doc! { "$set": { "utilityClassCode": mended } };
    class.update_one(doc! { "user": account.user_id }, change).await.expect("mended");
    account.is_pulled().await;
    let fixed: Vec<String> = known(&account.scans().await)
        .into_iter()
        .flat_map(|(name, of_one)| {
            of_one.into_iter().filter(|(_, status, ..)| status == "FIXED").map(move |_| name.clone())
        })
        .collect();
    assert_eq!(fixed, ["CODE_TLS_VERIFY_DISABLED UTILITY_CLASS Mails"]);
}
