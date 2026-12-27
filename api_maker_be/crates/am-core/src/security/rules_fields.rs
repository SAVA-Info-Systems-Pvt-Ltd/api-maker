//! Fields a group closes, which the generated APIs give all the same (`GROUP_CLOSED_FIELDS_OPEN`). What a group says of the
//! fields of a table holds on the schema APIs. The generated ones (`/api/gen`) follow no schema and know no such rules : a
//! caller changes one word of the URL, reads every field and writes it.

use super::writes::opens_every_column;
use super::*;

/// How many APIs, and how many fields of a table, a line of evidence names.
const NAMED: usize = 50;

/// What a group gives of the fields which are closed for its callers.
#[derive(Default)]
struct Given<'e> {
    /// The generated APIs which do, as the group grants them : `instance:database:collection:API`.
    apis: Vec<String>,
    /// The tables, each with its closed fields.
    tables: Vec<(&'e Collection, Vec<String>)>,
    /// Whether one of the fields is closed for reading.
    read: bool,
    /// The groups which close them.
    closed_by: Vec<&'e str>,
    /// The first table, for the example.
    first: Option<&'e Exposure>,
}

/// The fields of a table a group closes for its users : the ones it lists without the right, and the ones of the schema it
/// does not list. `right` : `allowRead` or `allowWrite`.
fn closed(group: &Group, table: &Collection, right: &str) -> Vec<String> {
    let rules = group
        .fields
        .get_document(&table.instance_name)
        .and_then(|fields| fields.get_document(&table.database_name))
        .and_then(|fields| fields.get_document(&table.collection_name));
    let Some(rules) = rules.ok().filter(|rules| !rules.is_empty() && !opens_every_column(group, table)) else {
        return Vec::new();
    };
    let is_open = |allowed: &Bson| allowed.as_document().is_some_and(|allowed| truthy_at(allowed, right));
    let is_listed = |column: &str| {
        rules.keys().any(|path| path.strip_prefix(column).is_some_and(|rest| rest.is_empty() || rest.starts_with('.')))
    };
    let not_listed = table.columns.iter().filter(|column| table.has_schema && !is_listed(column));
    rules
        .iter()
        .filter(|(_, allowed)| !is_open(allowed))
        .map(|(path, _)| path.clone())
        .chain(not_listed.cloned())
        .collect()
}

/// The groups whose generated APIs give fields which are closed for their callers : one finding for each group. An API user
/// can be in several groups, and what one of them closes is closed for it. `called` : what is called with tokens.
pub(super) fn open_in_generated_apis(snapshot: &Snapshot, called: &[(String, Exposure)]) -> Vec<Document> {
    if snapshot.groups.iter().all(|group| group.fields.is_empty()) {
        return Vec::new();
    }
    // The groups whose rules hold for the callers of each group.
    let mut holding: HashMap<&str, Vec<&Group>> = HashMap::new();
    for group in &snapshot.groups {
        let of_its_users = snapshot
            .api_users
            .iter()
            .filter(|user| user.active && user.group_names.contains(&group.name))
            .flat_map(|user| &user.group_names);
        let mut names: Vec<&str> = vec![&group.name];
        for name in of_its_users {
            if !names.contains(&name.as_str()) {
                names.push(name);
            }
        }
        let with_fields =
            |name: &&str| snapshot.groups.iter().find(|known| known.name == **name && !known.fields.is_empty());
        holding.insert(&group.name, names.iter().filter_map(with_fields).collect());
    }

    let mut given: HashMap<&str, Given<'_>> = HashMap::new();
    for (id, exposure) in called {
        let table = &exposure.collection;
        let mut of_groups: Vec<(&str, Vec<&str>)> = Vec::new();
        for (api, groups) in exposure.apis.iter().filter(|(api, _)| api.starts_with("GEN_")) {
            for group in groups {
                match of_groups.iter_mut().find(|(known, _)| known == group) {
                    Some((_, apis)) => apis.push(api),
                    None => of_groups.push((group, vec![api])),
                }
            }
        }
        for (group, apis) in of_groups {
            let closing = holding.get(group).map(Vec::as_slice).unwrap_or_default();
            let closed_by = |right: &str| -> Vec<(&str, Vec<String>)> {
                let of = closing.iter().map(|group| (group.name.as_str(), closed(group, table, right)));
                of.filter(|(_, fields)| !fields.is_empty()).collect()
            };
            let (mut by, mut apis) = (closed_by("allowRead"), apis);
            let read = !by.is_empty();
            if !read {
                // Fields which are only read : the APIs which write.
                by = closed_by("allowWrite");
                apis.retain(|api| writes_rows(api));
            }
            if by.is_empty() || apis.is_empty() {
                continue;
            }
            let of_group = given.entry(group).or_default();
            of_group.read |= read;
            of_group.apis.extend(apis.iter().map(|api| format!("{id}:{api}")));
            of_group.first.get_or_insert(exposure);
            let mut fields: Vec<String> = Vec::new();
            for (name, closed) in by {
                if !of_group.closed_by.contains(&name) {
                    of_group.closed_by.push(name);
                }
                closed.into_iter().for_each(|field| {
                    if !fields.contains(&field) {
                        fields.push(field);
                    }
                });
            }
            of_group.tables.push((table, fields));
        }
    }
    snapshot
        .groups
        .iter()
        .filter_map(|group| Some((group, given.remove(group.name.as_str())?)))
        .map(|(group, given)| of_a_group(snapshot, group, &given, called).into_document())
        .collect()
}

/// The finding about a group and the closed fields its generated APIs give.
fn of_a_group(
    snapshot: &Snapshot,
    group: &Group,
    given: &Given<'_>,
    called: &[(String, Exposure)],
) -> Finding<'static> {
    let users: Vec<&str> = snapshot
        .api_users
        .iter()
        .filter(|user| user.active && user.group_names.contains(&group.name))
        .map(ApiUser::shown_name)
        .collect();
    let granting = Granting::of(group, &users);
    let listed = |names: &[String]| {
        let more = names.len().saturating_sub(NAMED);
        let shown = names.iter().take(NAMED).cloned().collect::<Vec<_>>().join(", ");
        if more > 0 { format!("{shown} and {more} more") } else { shown }
    };
    let fields: Vec<String> = given
        .tables
        .iter()
        .take(NAMED)
        .map(|(table, fields)| format!("{} : {}", table.collection_name, listed(fields)))
        .collect();
    // (A flag wider than the one of the APIs opens the fields too : nothing is closed then.)
    let through_flag = group.flag("allInstanceApis");
    let mut proof = vec![
        evidence(if given.read { "Closed fields" } else { "Fields which are only read" }, fields.join(" ; ")),
        evidence("APIs", given.apis.iter().take(NAMED).cloned().collect::<Vec<_>>().join(", ")),
    ];
    if given.apis.len() > NAMED {
        proof.push(evidence("And more", format!("{} APIs", given.apis.len() - NAMED)));
    }
    if given.closed_by != [group.name.as_str()] {
        proof.push(evidence("Closed by the groups", given.closed_by.join(", ")));
    }
    proof.push(evidence(
        "Granted",
        if through_flag {
            "through apisRegex.allInstanceApis = true"
        } else {
            "by name (queryParams.supportedApiNames)"
        },
    ));
    proof.push(granting.users.clone());
    proof.extend(state_of(group));
    let close = if through_flag {
        // Only the generated APIs answer for a table without a schema.
        let mut of_group = called.iter().filter(|(_, exposure)| exposure.groups().contains(&group.name));
        let have_schemas = of_group.all(|(_, exposure)| exposure.collection.has_schema);
        let generated: Vec<&str> =
            super::super::all_instance_api_ids().into_iter().filter(|api| api.starts_with("GEN_")).collect();
        doc! {
            "kind": "NARROW_GROUP",
            "label": "Freeze to an allow-list without the generated APIs",
            "description": "Turns the flag off and writes what the group reaches today as explicit grants, the schema APIs only. An application which calls /api/gen calls /api/schema instead : the requests are the same.",
            "isRecommended": have_schemas,
            "params": { "groupId": &group.id, "flag": "allInstanceApis", "mode": "freeze", "without": generated },
        }
    } else {
        doc! {
            "kind": "REVOKE_GRANT",
            "label": "Take these generated APIs out of the group",
            "description": "The group keeps every other API. An application which calls them under /api/gen calls /api/schema instead : the requests are the same.",
            "isRecommended": true,
            "params": { "groupId": &group.id, "grantField": "supportedApiNames", "grantValues": given.apis.clone() },
        }
    };
    let of_what = match &given.tables[..] {
        [(table, _)] => format!("\"{}\"", table.collection_name),
        tables => format!("{} tables", tables.len()),
    };
    let (what, does) = if given.read { ("closed fields", "gives") } else { ("read-only fields", "writes") };
    Finding {
        title: format!("Group \"{}\" {does} the {what} of {of_what} through the generated APIs", group.name),
        description: format!(
            "What a group says of the fields of a table holds on the schema APIs (/api/schema). The generated APIs (/api/gen) follow no schema and know no such rules : a caller of this group changes one word of the URL, {}.",
            if given.read { "reads every field and writes it" } else { "and writes the fields it may only read" }
        ),
        evidence: proof,
        remediation: "Take the generated APIs of these tables out of the group, and call the schema APIs : they take the same requests, and keep to the fields of the group.",
        actions: vec![close, open_page("Open the group", PAGE_GROUPS)],
        attack: given.first.map(|exposure| {
            format!(
                "# every field, with the token of any API user of the group :\ncurl \"{}?limit=10\" -H \"x-am-authorization: $APP_TOKEN\"",
                api_url(exposure, Some("GEN_GET_ALL"))
            )
        }),
        ..granting.finding("GROUP_CLOSED_FIELDS_OPEN", "API_GATE", if given.read { "HIGH" } else { "MEDIUM" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An account : `orders` of MongoDB and `invoices` of MySQL with schemas, an API user in the group `shop_app`, whose fields
    /// are these, and which reaches these APIs by name.
    fn account(fields: Document, flags: Document, apis: &[&str]) -> Document {
        let table = |instance: &str, kind: &str, name: &str, columns: &[&str]| {
            doc! {
                "instanceName": instance, "instanceType": kind, "databaseName": "shop", "collectionName": name,
                "columns": columns.to_vec(), "primaryKey": "id", "hasSchema": true,
            }
        };
        doc! {
            "now": bson::DateTime::from_millis(1_790_000_000_000),
            "instances": [
                { "_id": "i1", "name": "mongodb", "type": "MONGO_DB", "reachable": true, "databases": ["shop"] },
                { "_id": "i2", "name": "mysql", "type": "MYSQL", "reachable": true, "databases": ["shop"] },
            ],
            "collections": [
                table("mongodb", "MONGO_DB", "orders", &["_id", "total", "margin", "address"]),
                table("mysql", "MYSQL", "invoices", &["id", "amount", "cost"]),
            ],
            "groups": [{
                "_id": "id-shop_app", "name": "shop_app", "active": true, "apisRegex": flags, "fields": fields,
                "queryParams": {
                    "instanceNames": ["mongodb", "mysql"], "databaseNames": ["mongodb:shop", "mysql:shop"],
                    "collectionNames": ["mongodb:shop:orders", "mysql:shop:invoices"], "supportedApiNames": apis.to_vec(),
                },
                "apiUserNames": ["app"],
            }],
            "apiUsers": [{ "_id": "u1", "name": "app", "username": "app", "groupNames": ["shop_app"], "active": true }],
        }
    }

    /// The rules of a list of fields : `margin` alone is read and written, `margin:r` only read, `margin:` neither.
    fn rules(fields: &[&str]) -> Document {
        let of = |field: &&str| {
            let (name, rights) = field.split_once(':').unwrap_or((field, "rw"));
            (
                name.to_owned(),
                Bson::from(doc! { "allowRead": rights.contains('r'), "allowWrite": rights.contains('w') }),
            )
        };
        fields.iter().map(of).collect()
    }

    fn opened(account: &Document) -> Vec<Document> {
        let findings = evaluate(&Snapshot::of(account));
        findings.into_iter().filter(|finding| text_at(finding, "type") == "GROUP_CLOSED_FIELDS_OPEN").collect()
    }

    fn proof(finding: &Document, label: &str) -> Option<String> {
        let lines = finding.get_array("evidence").expect("evidence").iter().filter_map(Bson::as_document);
        lines.into_iter().find(|line| text_at(line, "label") == label).map(|line| text_at(line, "value"))
    }

    const APIS: [&str; 5] = [
        "mongodb:shop:orders:SCHEMA_GET_ALL",
        "mongodb:shop:orders:GEN_GET_ALL",
        "mongodb:shop:orders:GEN_UPDATE_MANY",
        "mysql:shop:invoices:GEN_POST_QUERY",
        "mysql:shop:invoices:SCHEMA_POST_QUERY",
    ];

    #[test]
    fn a_closed_field_which_a_generated_api_gives_is_found() {
        // `margin` is closed, `address` is not listed : closed as well. A field of an object says so for the object.
        let fields = doc! { "mongodb": { "shop": { "orders": rules(&["_id", "total", "margin:"]) } } };
        let found = opened(&account(fields, doc! {}, &APIS));
        let [finding] = &found[..] else { panic!("one finding : {found:?}") };
        assert_eq!(text_at(finding, "key"), "GROUP_CLOSED_FIELDS_OPEN|shop_app");
        assert_eq!(
            (text_at(finding, "category").as_str(), text_at(finding, "severity").as_str()),
            ("API_GATE", "HIGH")
        );
        let title = "Group \"shop_app\" gives the closed fields of \"orders\" through the generated APIs";
        assert_eq!(text_at(finding, "title"), title);
        assert_eq!(proof(finding, "Closed fields").as_deref(), Some("orders : margin, address"));
        let apis = "mongodb:shop:orders:GEN_GET_ALL, mongodb:shop:orders:GEN_UPDATE_MANY";
        assert_eq!(proof(finding, "APIs").as_deref(), Some(apis));
        assert_eq!(proof(finding, "Granted").as_deref(), Some("by name (queryParams.supportedApiNames)"));
        assert_eq!(proof(finding, "Closed by the groups"), None);
        assert!(text_at(finding, "attackExample").contains("$BASE/api/gen/$ADMIN/mongodb/shop/orders?limit=10"));
        let fix = finding.get_array("actions").expect("actions")[0].as_document().expect("an action");
        assert_eq!((text_at(fix, "kind").as_str(), fix.get_bool("isRecommended").ok()), ("REVOKE_GRANT", Some(true)));
        assert_eq!(texts_at(fix.get_document("params").expect("params"), "grantValues").join(", "), apis);

        let nested = doc! { "mongodb": { "shop": { "orders": rules(&["_id", "total", "margin", "address.city", "address.pin:w"]) } } };
        let found = opened(&account(nested, doc! {}, &APIS));
        assert_eq!(proof(&found[0], "Closed fields").as_deref(), Some("orders : address.pin"));
    }

    #[test]
    fn the_tables_of_an_sql_database_have_generated_apis_too() {
        let fields = doc! {
            "mongodb": { "shop": { "orders": rules(&["_id", "total", "margin:", "address"]) } },
            "mysql": { "shop": { "invoices": rules(&["id", "amount", "cost:"]) } },
        };
        let found = opened(&account(fields.clone(), doc! {}, &APIS));
        let title = "Group \"shop_app\" gives the closed fields of 2 tables through the generated APIs";
        assert_eq!(text_at(&found[0], "title"), title);
        assert_eq!(proof(&found[0], "Closed fields").as_deref(), Some("orders : margin ; invoices : cost"));

        // Through the flag of the APIs : they are frozen without the generated ones, which leaves the schema APIs of each table.
        let found = opened(&account(fields, doc! { "allInstanceApis": true }, &[]));
        let fix = found[0].get_array("actions").expect("actions")[0].as_document().expect("an action");
        assert_eq!((text_at(fix, "kind").as_str(), fix.get_bool("isRecommended").ok()), ("NARROW_GROUP", Some(true)));
        let changes = fix.get_document("repository").and_then(|of| of.get_array("changes")).expect("changes");
        let added = changes.iter().filter_map(Bson::as_document).find(|change| text_at(change, "change") == "ADD");
        let kept = texts_at(added.expect("what stays"), "values");
        assert!(kept.contains(&"mysql:shop:invoices:SCHEMA_POST_QUERY".to_owned()), "{kept:?}");
        assert!(kept.iter().all(|api| !api.contains(":GEN_")), "{kept:?}");
        // (An SQL database has no aggregate, no replace and no operations on lists.)
        assert_eq!(kept.iter().filter(|api| api.starts_with("mysql:")).count(), 14);
    }

    #[test]
    fn a_field_which_is_only_read_is_written_by_a_generated_api() {
        let fields = doc! { "mongodb": { "shop": { "orders": rules(&["_id", "total", "margin:r", "address"]) } } };
        let found = opened(&account(fields.clone(), doc! {}, &APIS));
        let title = "Group \"shop_app\" writes the read-only fields of \"orders\" through the generated APIs";
        assert_eq!((text_at(&found[0], "title").as_str(), text_at(&found[0], "severity").as_str()), (title, "MEDIUM"));
        assert_eq!(proof(&found[0], "Fields which are only read").as_deref(), Some("orders : margin"));
        assert_eq!(proof(&found[0], "APIs").as_deref(), Some("mongodb:shop:orders:GEN_UPDATE_MANY"));
        // Without an API which writes there is nothing to tell.
        assert!(opened(&account(fields, doc! {}, &APIS[..2])).is_empty());
    }

    #[test]
    fn what_another_group_of_the_api_user_closes_is_closed_for_it() {
        let fields = doc! { "mongodb": { "shop": { "orders": rules(&["_id", "total", "margin:", "address"]) } } };
        let mut account = account(doc! {}, doc! {}, &APIS);
        account.get_array_mut("groups").expect("groups").push(Bson::Document(doc! {
            "_id": "id-closing", "name": "closing", "active": true, "apisRegex": {}, "fields": fields,
            "queryParams": { "instanceNames": ["mongodb"], "databaseNames": ["mongodb:shop"], "collectionNames": ["mongodb:shop:orders"] },
        }));
        assert!(opened(&account).is_empty(), "nobody has both");
        let user = account.get_array_mut("apiUsers").expect("users")[0].as_document_mut().expect("a user");
        user.insert("groupNames", vec!["shop_app", "closing"]);
        let found = opened(&account);
        assert_eq!(found.len(), 1);
        assert_eq!(proof(&found[0], "Closed by the groups").as_deref(), Some("closing"));
    }

    #[test]
    fn a_group_which_closes_nothing_or_opens_no_generated_api_is_fine() {
        let closing = || doc! { "mongodb": { "shop": { "orders": rules(&["_id", "total", "margin:", "address"]) } } };
        // Every field is open.
        let open = doc! { "mongodb": { "shop": { "orders": rules(&["_id", "total", "margin", "address"]) } } };
        assert!(opened(&account(open, doc! {}, &APIS)).is_empty());
        // The rules do not hold : the group opens the fields, or everything.
        for flag in ["allFields", "allCollections", "allDatabases", "allInstances"] {
            assert!(opened(&account(closing(), doc! { flag: true }, &APIS)).is_empty(), "{flag}");
        }
        // Only the schema APIs of the table, or generated ones which answer nobody.
        assert!(opened(&account(closing(), doc! {}, &["mongodb:shop:orders:SCHEMA_GET_ALL", APIS[3]])).is_empty());
        let mut shut = account(closing(), doc! {}, &APIS);
        shut.insert(
            "apiSettings",
            vec![doc! {
                "_id": "s1", "instanceName": "mongodb", "databaseName": "shop", "collectionName": "orders",
                "apiId": COLLECTION_SETTINGS, "apiAccessType": "NO_ACCESS",
            }],
        );
        assert!(opened(&shut).is_empty());
    }
}
