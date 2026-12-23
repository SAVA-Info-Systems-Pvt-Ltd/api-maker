//! What the groups of an API user allow it of the single columns of a table (`CheckFieldAccess`).
//!
//! A group can list the columns of a table with what its users may do with each : read it, write it. A table a
//! group lists columns for is closed beyond them : what the group does not list is not read and not written. A
//! group which opens the whole table, database or instance (`apisRegex`) says nothing about its columns.
//!
//! On the way to the caller, what it may not read is taken out of the rows. On the way to the table, and in the
//! conditions of a query, what it may not write (or use) is refused.

use am_value::js::object;
use am_value::js::value::{is_truthy, strict_equals, to_text, type_of};
use bson::{Bson, Document, doc};

use crate::consts::{AccessType, status};
use crate::error::{Outcome, Thrown};
use crate::request::{AmData, ApiUser};

/// Where the data is on its way to (`ESendingTo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sending {
    /// To the caller : rows which were read.
    User,
    /// To the table : rows which are saved or changed.
    Save,
    /// To the table, as the conditions of a query.
    Query,
}

/// Applies what the groups of the API user of a request allow of the columns of its table, unless the API is
/// open to everybody.
///
/// # Errors
///
/// An error for the caller (403) : a column it may not write, or use in a query.
pub(super) fn check(am: &AmData, sending: Sending, data: &mut Bson) -> Outcome<()> {
    if am.common.api_access_type == AccessType::Public {
        return Ok(());
    }
    check_always(am, sending, data)
}

/// [`check`], whoever the API is open to.
pub(super) fn check_always(am: &AmData, sending: Sending, data: &mut Bson) -> Outcome<()> {
    let Some(schema) = am.schema.as_deref() else { return Ok(()) };
    let instance = am.instance.get_str("name").unwrap_or_default();
    of_table(am.common.api_user.as_ref(), instance, schema, sending, data)
}

/// Whether a group of the API user says something about single columns : only then is there anything to do.
pub(super) fn are_set(api_user: Option<&ApiUser>) -> bool {
    groups_with_columns(api_user).next().is_some()
}

/// The groups of an API user which say something about single columns.
pub(crate) fn groups_with_columns(api_user: Option<&ApiUser>) -> impl Iterator<Item = &Document> {
    let groups = api_user.into_iter().flat_map(|api_user| api_user.groups.iter().map(|group| &**group));
    groups.filter(|group| group.get_document("fields").is_ok_and(|fields| !fields.is_empty()))
}

/// Applies what the groups of an API user allow of the columns of a table to data of that table
/// (`CheckFieldAccess.main`) : a row, or a list of rows.
///
/// # Errors
///
/// See [`check`].
pub(crate) fn of_table(
    api_user: Option<&ApiUser>,
    instance: &str,
    schema: &Document,
    sending: Sending,
    data: &mut Bson,
) -> Outcome<()> {
    let Some(api_user) = api_user else { return Ok(()) };
    if !is_truthy(data) {
        return Ok(());
    }
    let database = schema.get_str("databaseName").unwrap_or_default();
    let collection = schema.get_str("collectionName").unwrap_or_default();
    let username = api_user.document.get("username").map(to_text).unwrap_or_default();
    for group in api_user.groups.iter() {
        let columns = group
            .get_document("fields")
            .ok()
            .and_then(|fields| fields.get_document(instance).ok())
            .and_then(|fields| fields.get_document(database).ok())
            .and_then(|fields| fields.get_document(collection).ok());
        let Some(columns) = columns else { continue };
        if opens_all(group, instance, database, collection) {
            continue;
        }
        // The columns as a tree : `address.city` is `city` below `address`.
        let mut tree = Document::new();
        for (path, allowed) in columns {
            let path: Vec<&str> = path.split('.').collect();
            put(&mut tree, &path, allowed);
        }
        let who = Who { username: &username, group: group.get("name").map(to_text).unwrap_or_default() };
        match &mut *data {
            Bson::Array(rows) => {
                for row in rows.iter_mut() {
                    one(&who, sending, columns, &tree, row)?;
                }
            }
            row => one(&who, sending, columns, &tree, row)?,
        }
    }
    Ok(())
}

/// Puts what a group says about a column at its place in the tree of the columns (`makeFieldObjGen`).
fn put(tree: &mut Document, path: &[&str], allowed: &Bson) {
    let Some((first, rest)) = path.split_first() else {
        if let Bson::Document(allowed) = allowed {
            tree.extend(allowed.clone());
        }
        return;
    };
    if !tree.get(*first).is_some_and(is_truthy) {
        tree.insert(*first, Document::new());
    }
    if let Some(Bson::Document(below)) = tree.get_mut(*first) {
        put(below, rest, allowed);
    }
}

/// Who is told what it may not do.
struct Who<'a> {
    username: &'a str,
    group: String,
}

/// Whether a group opens everything of the table : it says nothing about single columns then.
fn opens_all(group: &Document, instance: &str, database: &str, collection: &str) -> bool {
    let Some(Bson::Document(opens)) = group.get("apisRegex").filter(|opens| is_truthy(opens)) else { return false };
    let all = |name: &str| opens.get(name).is_some_and(is_truthy);
    let lists = |list: &str, id: &str| {
        let listed = group.get_document("queryParams").ok().and_then(|lists| lists.get_array(list).ok());
        listed.is_some_and(|listed| listed.iter().any(|item| strict_equals(item, &Bson::String(id.to_owned()))))
    };
    let of_instance = lists("instanceNames", instance);
    let of_database = of_instance && lists("databaseNames", &format!("{instance}:{database}"));
    let of_table = of_database && lists("collectionNames", &format!("{instance}:{database}:{collection}"));
    all("allInstances")
        || (of_instance && all("allDatabases"))
        || (of_database && all("allCollections"))
        || (of_table && all("allFields"))
}

fn one(who: &Who<'_>, sending: Sending, columns: &Document, tree: &Document, row: &mut Bson) -> Outcome<()> {
    for (path, allowed) in columns {
        let path: Vec<&str> = path.split('.').collect();
        column(who, sending, allowed, row, &path)?;
    }
    not_listed(sending, row, tree)
}

/// What a group says about one column, applied to one row (`deleteProperty`).
fn column(who: &Who<'_>, sending: Sending, allowed: &Bson, row: &mut Bson, path: &[&str]) -> Outcome<()> {
    let Some((first, rest)) = path.split_first() else { return Ok(()) };
    if !rest.is_empty() {
        // A column below another one : a list on the way stands for its items. (Below what is no list the
        // Node.js backend goes on in the same object, with the rest of the path.)
        let below = object::get(row, first).is_some_and(|below| is_truthy(&below));
        if !below {
            return Ok(());
        }
        return match row {
            Bson::Document(object) => match object.get_mut(*first) {
                Some(Bson::Array(items)) => {
                    items.iter_mut().try_for_each(|item| column(who, sending, allowed, item, rest))
                }
                _ => column(who, sending, allowed, row, rest),
            },
            _ => Ok(()),
        };
    }
    let Bson::Document(object) = row else { return Ok(()) };
    if !object.get(*first).is_some_and(|value| !matches!(value, Bson::Undefined)) {
        return Ok(());
    }
    let allows = |what: &str| allowed.as_document().and_then(|allowed| allowed.get(what)).is_some_and(is_truthy);
    let (username, group) = (who.username, &who.group);
    match sending {
        Sending::Query if !allows("allowRead") || !allows("allowWrite") => Err(Thrown::Errors(vec![doc! {
            "message": format!("API User [{username}] does not have access to field [{first}] in group [{group}]."),
            "field": *first,
            "code": status::FORBIDDEN,
            "action": format!("You can give permission to this user [{username}] or you can remove it from find/query."),
        }])),
        Sending::Save if !allows("allowWrite") => Err(Thrown::Errors(vec![doc! {
            "message": format!("API User [{username}] does not have write access to field [{first}] in group [{group}]."),
            "field": *first,
            "code": status::FORBIDDEN,
            "action": format!("You can give write access to this user [{username}] or you can remove it from body of save/update operation."),
        }])),
        Sending::User if !allows("allowRead") => {
            object.remove(*first);
            Ok(())
        }
        _ => Ok(()),
    }
}

/// What a group does not list is not there for its users (`removeDataPropertyNotInFieldObj`).
fn not_listed(sending: Sending, data: &mut Bson, tree: &Document) -> Outcome<()> {
    for key in object::keys(data) {
        let listed = tree.get(&key).filter(|listed| is_truthy(listed));
        let has = object::get(data, &key).is_some_and(|value| !matches!(*value, Bson::Undefined));
        let Some(listed) = listed else {
            if !has {
                continue;
            }
            if sending != Sending::User {
                return Err(Thrown::Errors(vec![doc! {
                    "message": format!("Field '{key}' is not provided in schema."),
                    "field": key.clone(),
                    "code": status::FORBIDDEN,
                    "action": format!("You can declare '{key}' field in schema or you can remove it from your query/save/update operation."),
                }]));
            }
            match data {
                Bson::Document(object) => {
                    object.remove(&key);
                }
                // A letter of a text can not be taken out : JavaScript throws there.
                Bson::String(_) => {
                    return Err(Thrown::exception(format!("Cannot delete property '{key}' of [object String]")));
                }
                Bson::Array(items) => {
                    if let Some(item) = key.parse::<usize>().ok().and_then(|index| items.get_mut(index)) {
                        *item = Bson::Undefined;
                    }
                }
                _ => {}
            }
            continue;
        };
        let below = match listed {
            Bson::Document(below) => below.clone(),
            _ => Document::new(),
        };
        let value = match data {
            Bson::Document(object) => object.get_mut(&key),
            Bson::Array(items) => key.parse::<usize>().ok().and_then(|index| items.get_mut(index)),
            _ => None,
        };
        match value {
            Some(Bson::ObjectId(_)) | None => {}
            Some(Bson::Array(items)) => items.iter_mut().try_for_each(|item| not_listed(sending, item, &below))?,
            Some(value) if type_of(value) == "object" => not_listed(sending, value, &below)?,
            Some(_) => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bson::bson;

    use super::*;

    fn user(groups: Vec<Document>) -> ApiUser {
        ApiUser {
            document: Arc::new(doc! { "username": "reader" }),
            groups: groups.into_iter().map(Arc::new).collect(),
        }
    }

    fn group(columns: Document, opens: Document) -> Document {
        doc! {
            "name": "some columns",
            "fields": { "mongodb": { "inventory": { "customers": columns } } },
            "apisRegex": opens,
            "queryParams": {
                "instanceNames": ["mongodb"], "databaseNames": ["mongodb:inventory"],
                "collectionNames": ["mongodb:inventory:customers"],
            },
        }
    }

    fn applied(columns: Document, sending: Sending, data: Bson) -> Outcome<Bson> {
        let schema = doc! { "databaseName": "inventory", "collectionName": "customers" };
        let user = user(vec![group(columns, doc! { "allFields": false })]);
        let mut data = data;
        of_table(Some(&user), "mongodb", &schema, sending, &mut data).map(|()| data)
    }

    fn said(outcome: Outcome<Bson>) -> String {
        match outcome {
            Err(Thrown::Errors(errors)) => {
                assert_eq!(errors[0].get_i32("code").ok(), Some(403));
                errors[0].get_str("message").unwrap_or_default().to_owned()
            }
            other => panic!("an error for the caller, not {other:?}"),
        }
    }

    #[test]
    fn rows_reach_the_caller_with_the_columns_it_may_read() {
        let columns = doc! {
            "name": { "allowRead": true, "allowWrite": true },
            "phone": { "allowRead": false, "allowWrite": true },
            "ages.age": { "allowRead": true, "allowWrite": true },
            "ages.country": { "allowRead": false, "allowWrite": false },
        };
        let rows = bson!([
            { "_id": bson::oid::ObjectId::new(), "name": "Ada", "phone": 5, "secret": "x", "ages": [{ "age": 1, "country": "IN", "other": 2 }] },
            { "name": "Bob", "ages": [] },
        ]);
        assert_eq!(
            applied(columns.clone(), Sending::User, rows).ok(),
            Some(bson!([{ "name": "Ada", "ages": [{ "age": 1 }] }, { "name": "Bob", "ages": [] }]))
        );
        // One row, and nothing at all.
        assert_eq!(
            applied(columns.clone(), Sending::User, bson!({ "name": "Ada", "phone": 1 })).ok(),
            Some(bson!({ "name": "Ada" }))
        );
        assert_eq!(applied(columns, Sending::User, Bson::Null).ok(), Some(Bson::Null));
    }

    #[test]
    fn what_may_not_be_written_or_asked_for_is_refused() {
        let columns = doc! {
            "name": { "allowRead": true, "allowWrite": true },
            "phone": { "allowRead": true, "allowWrite": false },
            "hidden": { "allowRead": false, "allowWrite": true },
        };
        assert_eq!(
            applied(columns.clone(), Sending::Save, bson!({ "name": "Ada" })).ok(),
            Some(bson!({ "name": "Ada" }))
        );
        assert_eq!(
            said(applied(columns.clone(), Sending::Save, bson!({ "name": "Ada", "phone": 1 }))),
            "API User [reader] does not have write access to field [phone] in group [some columns]."
        );
        assert_eq!(
            said(applied(columns.clone(), Sending::Save, bson!([{ "name": "Ada" }, { "other": 1 }]))),
            "Field 'other' is not provided in schema."
        );
        // A query uses a column only when its users may read and write it.
        assert_eq!(
            said(applied(columns.clone(), Sending::Query, bson!({ "hidden": 1 }))),
            "API User [reader] does not have access to field [hidden] in group [some columns]."
        );
        assert_eq!(applied(columns, Sending::Query, bson!({ "name": "Ada" })).ok(), Some(bson!({ "name": "Ada" })));
    }

    #[test]
    fn a_group_which_opens_the_table_says_nothing_about_its_columns() {
        let schema = doc! { "databaseName": "inventory", "collectionName": "customers" };
        let columns = doc! { "name": { "allowRead": true } };
        let row = bson!({ "name": "Ada", "phone": 1 });
        for opens in [
            doc! { "allInstances": true },
            doc! { "allDatabases": true },
            doc! { "allCollections": true },
            doc! { "allFields": true },
        ] {
            let user = user(vec![group(columns.clone(), opens)]);
            let mut data = row.clone();
            of_table(Some(&user), "mongodb", &schema, Sending::User, &mut data).expect("applied");
            assert_eq!(data, row);
        }
        // Another table, a caller without an API user, a group without columns.
        let user = user(vec![group(columns, doc! {})]);
        assert!(are_set(Some(&user)));
        let other = doc! { "databaseName": "inventory", "collectionName": "orders" };
        let mut data = row.clone();
        of_table(Some(&user), "mongodb", &other, Sending::User, &mut data).expect("applied");
        of_table(None, "mongodb", &schema, Sending::User, &mut data).expect("applied");
        assert_eq!(data, row);
        assert!(!are_set(None));
    }

    #[test]
    fn texts_in_a_list_are_what_the_node_backend_stumbles_over() {
        let columns = doc! { "tags": { "allowRead": true, "allowWrite": true } };
        let Err(Thrown::Exception(thrown)) = applied(columns.clone(), Sending::User, bson!({ "tags": ["a"] })) else {
            panic!("an exception")
        };
        assert_eq!(thrown.message, "Cannot delete property '0' of [object String]");
        assert_eq!(
            applied(columns, Sending::User, bson!({ "tags": [1, null] })).ok(),
            Some(bson!({ "tags": [1, null] }))
        );
    }
}
