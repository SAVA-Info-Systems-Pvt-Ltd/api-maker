//! The aggregate API opened to callers (`GROUP_AGGREGATE_APIS`, and what is said of it where settings make it public). A
//! pipeline is the most a caller can be given of a database : it computes and renames, reads the tables next to its own,
//! writes, and keeps the database busy for as long as it runs. It belongs in a custom API, which takes the few values a
//! caller may choose, checks them and writes the pipeline itself.

use super::*;

/// The APIs which take a pipeline, with a schema and without.
pub(super) const AGGREGATE_API_IDS: [&str; 2] = ["SCHEMA_POST_AGGREGATE", "GEN_POST_AGGREGATE"];

/// How many APIs a line of evidence names.
const NAMED: usize = 50;

/// What a caller does with a pipeline, whoever the caller is.
const WITH_A_PIPELINE: &str = "An aggregate takes a whole pipeline from its caller. The caller decides what is computed and under which name it comes back, which tables next to this one are read with it ($lookup, $unionWith, $graphLookup), whether a table is written ($merge, $out), and how long the database works for it. What your application leaves out of a list, because a hook takes the column out of the answer or a screen does not ask for it, is one stage away";

const REMEDY: &str = "Write a custom API for each thing a screen shows : it takes the few values its caller may choose, checks them, writes the pipeline itself and runs it with g.sys.db.aggregate.";

/// Whether an API takes a pipeline.
fn is_aggregate(api: &str) -> bool {
    AGGREGATE_API_IDS.contains(&api)
}

/// The aggregate APIs one group opens.
#[derive(Default)]
struct Opened<'e> {
    /// As the group grants them : `instance:database:collection:API`.
    apis: Vec<String>,
    /// How many tables they are of.
    tables: usize,
    /// The first of the tables, for the examples.
    first: Option<&'e Exposure>,
}

/// The groups which let their callers send a pipeline to MongoDB, by name or through a broad flag : one finding for each
/// group. An API which answers nobody (`NO_ACCESS`), or whose hook refuses it, is not open ; one which is public is told
/// where its settings say so ([`where_public`]). `called` : what is called with tokens.
pub(super) fn opened_by_groups(snapshot: &Snapshot, called: &[(String, Exposure)]) -> Vec<Document> {
    let refusing: Vec<&Hook> =
        snapshot.hooks.iter().filter(|hook| hook.is_active && hook.analysis.denies_unscopable).collect();
    let mut opened: HashMap<&str, Opened<'_>> = HashMap::new();
    for (id, exposure) in called.iter().filter(|(_, exposure)| exposure.collection.instance_type == "MONGO_DB") {
        let mut hooks: Option<Vec<&Hook>> = None;
        for (api, groups) in exposure.apis.iter().filter(|(api, _)| is_aggregate(api)) {
            let hooks = hooks.get_or_insert_with(|| {
                refusing.iter().copied().filter(|hook| hook_applies(hook, &exposure.collection, snapshot)).collect()
            });
            for group in groups {
                if hooks.iter().any(|hook| hook.runs_for(group) && hook.runs_on(api) && hook.analysis.reaches(api)) {
                    continue;
                }
                let of_group = opened.entry(group.as_str()).or_default();
                let prefix = format!("{id}:");
                if !of_group.apis.last().is_some_and(|last| last.starts_with(&prefix)) {
                    of_group.tables += 1;
                }
                of_group.apis.push(format!("{prefix}{api}"));
                of_group.first.get_or_insert(exposure);
            }
        }
    }
    let family = hook_language(snapshot, &[]).family;
    snapshot
        .groups
        .iter()
        .filter_map(|group| Some((group, opened.remove(group.name.as_str())?)))
        .map(|(group, opened)| {
            of_a_group(snapshot, group, &opened, family)
                .into_document_with_remediation(format!("Take the aggregate APIs out of the group. {REMEDY}"))
        })
        .collect()
}

/// The finding about a group and the aggregate APIs it opens.
fn of_a_group(snapshot: &Snapshot, group: &Group, opened: &Opened<'_>, family: Family) -> Finding<'static> {
    let users: Vec<&str> = snapshot
        .api_users
        .iter()
        .filter(|user| user.active && user.group_names.contains(&group.name))
        .map(ApiUser::shown_name)
        .collect();
    let granting = Granting::of(group, &users);
    // The widest flag of the group is the one which opens them : by name, none of them would be needed.
    let flag =
        ["allInstances", "allDatabases", "allCollections", "allInstanceApis"].into_iter().find(|flag| group.flag(flag));
    let mut proof = vec![evidence("APIs", opened.apis.iter().take(NAMED).cloned().collect::<Vec<_>>().join(", "))];
    if opened.apis.len() > NAMED {
        proof.push(evidence("And more", format!("{} APIs", opened.apis.len() - NAMED)));
    }
    proof.push(evidence(
        "Granted",
        flag.map_or_else(
            || "by name (queryParams.supportedApiNames)".to_owned(),
            |flag| format!("through apisRegex.{flag} = true"),
        ),
    ));
    proof.push(granting.users.clone());
    proof.extend(state_of(group));
    let close = match flag {
        Some(flag) => doc! {
            "kind": "NARROW_GROUP",
            "label": "Freeze to an allow-list without aggregate",
            "description": "Turns the flag off and writes what the group reaches today as explicit grants, all but the aggregate APIs. Nothing added later is reachable through this group.",
            "isRecommended": true,
            "params": { "groupId": &group.id, "flag": flag, "mode": "freeze", "without": AGGREGATE_API_IDS.to_vec() },
        },
        None => doc! {
            "kind": "REVOKE_GRANT",
            "label": "Take the aggregate APIs out of the group",
            "description": "The group keeps every other API. Custom APIs, schedulers and events go on calling g.sys.db.aggregate : they need no grant.",
            "isRecommended": true,
            "params": { "groupId": &group.id, "grantField": "supportedApiNames", "grantValues": opened.apis.clone() },
        },
    };
    let table = opened.first.map(|exposure| &exposure.collection);
    let of_what = match (opened.tables, table) {
        (1, Some(table)) => format!("\"{}\"", table.collection_name),
        (tables, _) => format!("{tables} tables"),
    };
    Finding {
        title: format!("Group \"{}\" opens the aggregate API of {of_what}", group.name),
        description: format!(
            "{WITH_A_PIPELINE}. The rules of the columns of the group and the rows of each person hold for a pipeline ; the hooks of the tables it joins do not run."
        ),
        evidence: proof,
        actions: vec![close, open_page("Open the group", PAGE_GROUPS)],
        docs: Some(DOCS_AGGREGATE),
        attack: opened.first.map(|exposure| attack_of(exposure, opened.apis.first().map(String::as_str))),
        code: table.map(|table| (code_for(table, family), family.language().1)),
        ..granting.finding("GROUP_AGGREGATE_APIS", "API_GATE", "HIGH")
    }
}

/// A request which has whole rows come back under another name : what takes a column out of the answer by its name does
/// not find it there.
fn attack_of(exposure: &Exposure, api: Option<&str>) -> String {
    let api = api.and_then(|api| api.rsplit(':').next());
    format!(
        "# whole rows under a name of the caller, with the token of any API user of the group :\ncurl -X POST \"{}/aggregate\" -H \"x-am-authorization: $APP_TOKEN\" -H \"content-type: application/json\" -d '[{{\"$group\":{{\"_id\":null,\"x\":{{\"$push\":\"$$ROOT\"}}}}}}]'",
        api_url(exposure, api)
    )
}

/// A custom API which shows how the pipeline is written in the code, for a table.
fn code_for(table: &Collection, family: Family) -> String {
    // Columns whose few values rows are counted by, and which a caller may choose one of.
    const USUAL: [&str; 9] = ["status", "state", "category", "type", "kind", "country", "city", "currency", "stage"];
    let mut there = USUAL
        .iter()
        .filter_map(|usual| table.columns.iter().find(|column| column.eq_ignore_ascii_case(usual)))
        .map(String::as_str);
    let asked = there.next().unwrap_or("status");
    let grouped = there.next().unwrap_or(if asked == "category" { "status" } else { "category" });
    fix_templates::aggregate_api_code(
        family,
        [&table.instance_name, &table.database_name, &table.collection_name],
        asked,
        grouped,
    )
}

/// What the finding of public settings (`INSTANCE_API_PUBLIC`) says when they open the aggregate API of MongoDB too :
/// anyone on the internet sends pipelines. `None` when they do not.
pub(super) struct Public {
    /// What comes after the description,
    pub(super) description: String,
    /// the proof,
    pub(super) proof: Bson,
    /// what comes after the remediation,
    pub(super) remediation: &'static str,
    /// and the code which does it, with the language of its editor.
    pub(super) code: Option<(String, &'static str)>,
}

/// [`Public`] of some settings.
pub(super) fn where_public(snapshot: &Snapshot, setting: &ApiSetting) -> Option<Public> {
    let kind = &snapshot.instances.iter().find(|instance| instance.name == setting.instance_name)?.kind;
    if kind != "MONGO_DB" {
        return None;
    }
    let is_open = |table: &Collection| AGGREGATE_API_IDS.iter().any(|api| access_of(snapshot, table, api) == IS_PUBLIC);
    let tables: Vec<&Collection> = snapshot
        .collections
        .iter()
        .filter(|table| table.instance_name == setting.instance_name && table.database_name == setting.database_name)
        .collect();
    // The table the settings name, also when the report does not know it.
    let named = || {
        let name = setting.collection_name.as_str();
        tables.iter().find(|table| same_collection(&table.collection_name, name)).map_or_else(
            || Collection::named_by_grants(&setting.instance_name, kind, &setting.database_name, name),
            |table| (*table).clone(),
        )
    };
    let table = match setting.api_id.as_str() {
        DATABASE_SETTINGS => tables.iter().find(|table| is_open(table)).map(|table| (*table).clone())?,
        COLLECTION_SETTINGS => Some(named()).filter(is_open)?,
        api if is_aggregate(api) => named(),
        _ => return None,
    };
    let family = hook_language(snapshot, &[]).family;
    Some(Public {
        description: format!(" The aggregate API is open too. {WITH_A_PIPELINE}."),
        proof: evidence("Aggregate", "whoever finds the URL sends pipelines of their own"),
        remediation: REMEDY,
        code: Some((code_for(&table, family), family.language().1)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An account : a MongoDB with `orders` and `customers`, a MySQL with `invoices`, an API user in the group `shop_app`,
    /// which reaches these APIs of the tables by name.
    fn account(flags: Document, apis: &[&str]) -> Document {
        let table = |instance: &str, kind: &str, name: &str, columns: &[&str]| {
            doc! {
                "instanceName": instance, "instanceType": kind, "databaseName": "shop", "collectionName": name,
                "columns": columns.to_vec(), "primaryKey": "_id", "hasSchema": true,
            }
        };
        doc! {
            "now": bson::DateTime::from_millis(1_790_000_000_000),
            "instances": [
                { "_id": "i1", "name": "mongodb", "type": "MONGO_DB", "reachable": true, "databases": ["shop"] },
                { "_id": "i2", "name": "mysql", "type": "MYSQL", "reachable": true, "databases": ["shop"] },
            ],
            "collections": [
                table("mongodb", "MONGO_DB", "orders", &["_id", "Status", "country", "total"]),
                table("mongodb", "MONGO_DB", "customers", &["_id", "email"]),
                table("mysql", "MYSQL", "invoices", &["_id", "total"]),
            ],
            "groups": [{
                "_id": "id-shop_app", "name": "shop_app", "active": true, "apisRegex": flags,
                "queryParams": {
                    "instanceNames": ["mongodb", "mysql"], "databaseNames": ["mongodb:shop", "mysql:shop"],
                    "collectionNames": ["mongodb:shop:orders", "mongodb:shop:customers", "mysql:shop:invoices"],
                    "supportedApiNames": apis.to_vec(),
                },
                "apiUserNames": ["app"],
            }],
            "apiUsers": [{ "_id": "u1", "name": "app", "username": "app", "groupNames": ["shop_app"], "active": true }],
        }
    }

    const BY_NAME: [&str; 4] = [
        "mongodb:shop:orders:SCHEMA_GET_ALL",
        "mongodb:shop:orders:SCHEMA_POST_AGGREGATE",
        "mongodb:shop:orders:GEN_POST_AGGREGATE",
        // No pipeline runs on MySQL : its API answers with an error.
        "mysql:shop:invoices:SCHEMA_POST_AGGREGATE",
    ];

    fn found(account: &Document, kind: &str) -> Vec<Document> {
        let findings = evaluate(&Snapshot::of(account));
        findings.into_iter().filter(|finding| text_at(finding, "type") == kind).collect()
    }

    fn opened(account: &Document) -> Vec<Document> {
        found(account, "GROUP_AGGREGATE_APIS")
    }

    fn proof(finding: &Document, label: &str) -> Option<String> {
        let lines = finding.get_array("evidence").expect("evidence");
        lines
            .iter()
            .filter_map(Bson::as_document)
            .find(|line| text_at(line, "label") == label)
            .map(|line| text_at(line, "value"))
    }

    /// The first action of a finding : the one which fixes it.
    fn fix(finding: &Document) -> &Document {
        finding.get_array("actions").expect("actions")[0].as_document().expect("an action")
    }

    /// What the fix changes in the files of the repository.
    fn changes(finding: &Document) -> Vec<Document> {
        let repository = fix(finding).get_document("repository").expect("the change of the repository");
        repository.get_array("changes").expect("changes").iter().filter_map(Bson::as_document).cloned().collect()
    }

    #[test]
    fn an_aggregate_api_granted_by_name_is_found_and_taken_out_of_the_group() {
        let found = opened(&account(doc! {}, &BY_NAME));
        let [finding] = &found[..] else { panic!("one finding : {found:?}") };
        assert_eq!(text_at(finding, "key"), "GROUP_AGGREGATE_APIS|shop_app");
        assert_eq!(
            (text_at(finding, "category").as_str(), text_at(finding, "severity").as_str()),
            ("API_GATE", "HIGH")
        );
        assert_eq!(text_at(finding, "title"), "Group \"shop_app\" opens the aggregate API of \"orders\"");
        let apis = "mongodb:shop:orders:SCHEMA_POST_AGGREGATE, mongodb:shop:orders:GEN_POST_AGGREGATE";
        assert_eq!(proof(finding, "APIs").as_deref(), Some(apis));
        assert_eq!(proof(finding, "Granted").as_deref(), Some("by name (queryParams.supportedApiNames)"));
        assert_eq!(proof(finding, "Active API users in this group").as_deref(), Some("app"));
        assert_eq!((proof(finding, "State"), proof(finding, "And more")), (None, None));
        assert!(text_at(finding, "remediation").starts_with("Take the aggregate APIs out of the group."));
        assert!(text_at(finding, "attackExample").contains("$BASE/api/schema/$ADMIN/mongodb/shop/orders/aggregate"));

        let fix = fix(finding);
        assert_eq!((text_at(fix, "kind").as_str(), fix.get_bool("isRecommended").ok()), ("REVOKE_GRANT", Some(true)));
        let params = fix.get_document("params").expect("params");
        assert_eq!(texts_at(params, "grantValues").join(", "), apis);
        let changes = changes(finding);
        let [change] = &changes[..] else { panic!("one change : {changes:?}") };
        assert_eq!(
            (
                text_at(change, "change").as_str(),
                text_at(change, "key").as_str(),
                texts_at(change, "values").join(", ").as_str()
            ),
            ("REMOVE", "queryParams.supportedApiNames", apis)
        );

        // The code which takes its place : of the first table, with its columns, as the account writes its code.
        let code = text_at(finding, "suggestedCode");
        assert!(code.contains("collection: 'orders'") && code.contains("g.req.body['Status']"), "{code}");
        assert!(code.contains("_id: '$country'"), "{code}");
        assert_eq!(text_at(finding, "suggestedCodeLanguage"), "typescript");
    }

    #[test]
    fn a_flag_which_opens_the_aggregate_api_is_frozen_without_it() {
        for flag in ["allInstances", "allDatabases", "allCollections", "allInstanceApis"] {
            // One the group grants by name as well is taken away with the flag, else it would stay open.
            let found = opened(&account(doc! { flag: true }, &["mongodb:shop:orders:GEN_POST_AGGREGATE"]));
            let [finding] = &found[..] else { panic!("one finding : {found:?}") };
            assert_eq!(text_at(finding, "title"), "Group \"shop_app\" opens the aggregate API of 2 tables", "{flag}");
            assert_eq!(proof(finding, "Granted"), Some(format!("through apisRegex.{flag} = true")));
            let fix = fix(finding);
            let params = fix.get_document("params").expect("params");
            assert_eq!(
                (text_at(fix, "kind").as_str(), text_at(params, "flag").as_str(), text_at(params, "mode").as_str()),
                ("NARROW_GROUP", flag, "freeze")
            );
            assert_eq!(texts_at(params, "without"), AGGREGATE_API_IDS);
            let changes = changes(finding);
            let of = |change: &str, key: &str| {
                changes.iter().find(|each| text_at(each, "change") == change && text_at(each, "key") == key)
            };
            assert!(of("SET", &format!("apisRegex.{flag}")).is_some(), "{flag} : {changes:?}");
            let removed = of("REMOVE", "queryParams.supportedApiNames").expect("the one granted by name");
            assert_eq!(texts_at(removed, "values"), ["mongodb:shop:orders:GEN_POST_AGGREGATE"]);
            let kept = texts_at(of("ADD", "queryParams.supportedApiNames").expect("what stays"), "values");
            assert!(kept.contains(&"mongodb:shop:orders:SCHEMA_POST_QUERY".to_owned()), "{kept:?}");
            assert!(!kept.iter().any(|api| api.ends_with("_AGGREGATE")), "{kept:?}");
        }
    }

    #[test]
    fn what_answers_nobody_is_not_open() {
        // An API whose settings close it.
        let mut closed = account(doc! {}, &BY_NAME);
        closed.insert(
            "apiSettings",
            vec![doc! {
                "_id": "s1", "instanceName": "mongodb", "databaseName": "shop", "collectionName": "orders",
                "apiId": "GEN_POST_AGGREGATE", "apiAccessType": "NO_ACCESS",
            }],
        );
        let apis = opened(&closed).first().and_then(|finding| proof(finding, "APIs"));
        assert_eq!(apis.as_deref(), Some("mongodb:shop:orders:SCHEMA_POST_AGGREGATE"));

        // A hook which refuses it, for the groups it runs for.
        let hook = |of_groups: &[&str], is_active: bool| {
            doc! {
                "level": "COLLECTION", "docId": "doc1", "docName": "orders", "instanceName": "mongodb", "databaseName": "shop",
                "collectionName": "orders", "hookId": "h", "name": "h", "isActive": is_active, "code": "",
                "groupNames": of_groups.to_vec(), "groupsLimited": !of_groups.is_empty(),
                "analysis": { "identities": ["authAMDB"], "deniesUnscopable": true, "scopesQueryFind": true, "scopesBodyFind": true, "mergeStyle": "AND" },
            }
        };
        let with = |hook: Document| {
            let mut account = account(doc! {}, &BY_NAME);
            account.insert("hooks", vec![hook]);
            opened(&account).len()
        };
        assert_eq!((with(hook(&[], true)), with(hook(&["shop_app"], true))), (0, 0));
        assert_eq!((with(hook(&["others"], true)), with(hook(&[], false))), (1, 1));

        // Neither a list, nor the pipeline of a database which runs none, is one.
        for apis in [&BY_NAME[..1], &BY_NAME[3..]] {
            assert!(opened(&account(doc! {}, apis)).is_empty(), "{apis:?}");
        }
        // A group nobody has is told once, as a whole.
        let mut nobody = account(doc! {}, &BY_NAME);
        nobody.insert("apiUsers", Vec::<Document>::new());
        nobody.insert("personGroups", Vec::<String>::new());
        assert!(opened(&nobody).is_empty());
        assert_eq!(found(&nobody, "GROUP_UNUSED").len(), 1);
    }

    #[test]
    fn a_group_with_many_tables_is_one_finding_and_one_which_is_off_says_so() {
        let mut account = account(doc! { "allInstanceApis": true }, &[]);
        let names: Vec<String> = (0..60).map(|at| format!("mongodb:shop:t{at}")).collect();
        let group = account.get_array_mut("groups").expect("groups")[0].as_document_mut().expect("the group");
        group.insert("active", false);
        group.get_document_mut("queryParams").expect("grants").insert("collectionNames", names);
        let found = opened(&account);
        let [finding] = &found[..] else { panic!("one finding : {}", found.len()) };
        assert_eq!(text_at(finding, "title"), "Group \"shop_app\" opens the aggregate API of 60 tables");
        assert_eq!(proof(finding, "APIs").expect("APIs").split(", ").count(), 50);
        assert_eq!(proof(finding, "And more").as_deref(), Some("70 APIs"));
        assert!(proof(finding, "State").expect("its state").starts_with("switched off"));
    }

    #[test]
    fn public_settings_which_open_the_aggregate_api_say_so() {
        let public = |instance: &str, table: &str, api: &str| {
            let mut account = account(doc! {}, &[]);
            account.insert(
                "apiSettings",
                vec![doc! {
                    "_id": "s1", "name": "open", "instanceName": instance, "databaseName": "shop", "collectionName": table,
                    "apiId": api, "apiAccessType": "IS_PUBLIC",
                }],
            );
            found(&account, "INSTANCE_API_PUBLIC").remove(0)
        };
        for (table, api) in [
            ("orders", COLLECTION_SETTINGS),
            ("not_known", COLLECTION_SETTINGS),
            ("orders", "GEN_POST_AGGREGATE"),
            (DATABASE_SETTINGS, DATABASE_SETTINGS),
        ] {
            let finding = public("mongodb", table, api);
            assert!(text_at(&finding, "description").contains("The aggregate API is open too."), "{table} {api}");
            assert!(proof(&finding, "Aggregate").is_some(), "{table} {api}");
            assert!(text_at(&finding, "remediation").ends_with(REMEDY), "{table} {api}");
            assert!(text_at(&finding, "suggestedCode").contains("g.sys.db.aggregate"), "{table} {api}");
        }
        // Another API, and a database which runs no pipeline.
        for (instance, table, api) in
            [("mongodb", "orders", "SCHEMA_GET_ALL"), ("mysql", "invoices", COLLECTION_SETTINGS)]
        {
            let finding = public(instance, table, api);
            assert!(!text_at(&finding, "description").contains("aggregate"), "{instance} {api}");
            assert!(proof(&finding, "Aggregate").is_none(), "{instance} {api}");
            assert_eq!(finding.get("suggestedCode"), Some(&Bson::Undefined));
        }
    }

    /// The code the report shows has nothing the report would find in it, in every language.
    #[test]
    fn the_code_which_takes_its_place_is_a_good_example() {
        use crate::security::code::library::Library;
        use crate::security::code::scanner::{Context, Follow, Role, Unit};
        for family in Family::ALL {
            let code = fix_templates::aggregate_api_code(family, ["mongodb", "shop", "orders"], "status", "city");
            let (library, context) = (Library::of(Vec::new()), Context::default());
            let unit = Unit {
                name: "x",
                code: &code,
                family,
                role: Role::CustomApi,
                public: false,
                tests_only: false,
                checked: false,
            };
            let scanned = Follow::new(&library, &context).scan(&unit);
            assert!(scanned.issues.is_empty(), "{family:?} : {:?}\n{code}", scanned.issues);
        }
    }
}
