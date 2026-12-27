//! What the groups of an API user allow it of the single columns of a table (`CheckFieldAccess`).
//!
//! A group can list the columns of a table with what its users may do with each : read it, write it. A table a
//! group lists columns for is closed beyond them : what the group does not list is not read and not written. A
//! group which opens the whole table, database or instance (`apisRegex`) says nothing about its columns.
//!
//! On the way to the caller, what it may not read is taken out of the rows. On the way to the table, what it may not write is
//! refused. The conditions of a query are looked at apart ([`super::asked`]) : they take the columns which may be read.

use am_value::js::object;
use am_value::js::value::{is_truthy, strict_equals, to_text};
use bson::{Bson, Document, doc};

use crate::consts::{AccessType, status};
use crate::error::{Outcome, Thrown};
use crate::request::{AmData, ApiUser};

/// Where the data is on its way to (`ESendingTo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sending {
    /// To the caller : rows which were read.
    User,
    /// To the table : rows which are saved or changed. (What a request asks by is held to what it may read : [`super::asked`].)
    Save,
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
        let listed = Listed { columns, tree: &tree, properties: schema.get("properties") };
        match &mut *data {
            Bson::Array(rows) => {
                for row in rows.iter_mut() {
                    one(&who, sending, &listed, row)?;
                }
            }
            row => one(&who, sending, &listed, row)?,
        }
    }
    Ok(())
}

/// What the groups of an API user list of the columns of a table : nothing for a group which says nothing of them, or opens
/// the table whole.
pub(super) fn rules_of<'u>(api_user: Option<&'u ApiUser>, instance: &str, schema: &Document) -> Vec<&'u Document> {
    let database = schema.get_str("databaseName").unwrap_or_default();
    let collection = schema.get_str("collectionName").unwrap_or_default();
    groups_with_columns(api_user)
        .filter_map(|group| {
            let tables = group.get_document("fields").ok()?.get_document(instance).ok()?.get_document(database).ok()?;
            Some((group, tables.get_document(collection).ok()?))
        })
        .filter(|(group, _)| !opens_all(group, instance, database, collection))
        .map(|(_, columns)| columns)
        .collect()
}

/// Whether the rules of a table let a column be read : the column as a whole, with everything below it. What they do not
/// list is not there for the users of the group.
pub(super) fn may_read(rules: &Document, path: &str) -> bool {
    may(rules, path, "allowRead")
}

/// Whether the rules of a table let a column be written.
pub(super) fn may_write(rules: &Document, path: &str) -> bool {
    may(rules, path, "allowWrite")
}

/// Applies what the groups let a caller write to the changes of an update : columns as a row has them, or the operators of
/// MongoDB, each with the columns it writes (`{ $set: { "address.city": … } }`).
///
/// # Errors
///
/// An error for the caller (403) : a column it may not write.
pub(super) fn check_changes(am: &AmData, changes: &mut Bson) -> Outcome<()> {
    let written: Vec<String> = match changes {
        Bson::Document(operators) if operators.keys().any(|key| key.starts_with('$')) => operators
            .iter()
            .flat_map(|(operator, fields)| match (operator.starts_with('$'), fields) {
                // `$rename` writes the column it takes, and the one it gives the value to.
                (true, Bson::Document(fields)) => {
                    let renamed =
                        fields.values().filter_map(Bson::as_str).filter(|_| operator == "$rename").map(str::to_owned);
                    fields.keys().cloned().chain(renamed).collect::<Vec<_>>()
                }
                (true, _) => Vec::new(),
                (false, _) => vec![operator.clone()],
            })
            .collect(),
        _ => return check(am, Sending::Save, changes),
    };
    check_written(am, written.iter().map(String::as_str))
}

/// Applies what the groups let a caller write to the columns an operation writes, by their paths.
///
/// # Errors
///
/// An error for the caller (403) : a column it may not write.
pub(super) fn check_written<'p>(am: &AmData, paths: impl Iterator<Item = &'p str>) -> Outcome<()> {
    check_each(am, paths, may_write)
}

/// Applies what the groups let a caller write to an operation on a list. What it sets, and what it adds to the list, are
/// columns the caller may write. Items are taken out of a list it may write something of : an item goes as a whole, with
/// the columns nobody shows the caller.
///
/// # Errors
///
/// An error for the caller (403) : a column it may not write.
pub(super) fn check_operation(am: &AmData, operation: &Document) -> Outcome<()> {
    let set = operation.get_document("dataToSet").into_iter().flat_map(Document::keys).map(String::as_str);
    check_written(am, set)?;
    let Some(path) = operation.get_str("path").ok().filter(|path| !path.trim().is_empty()) else { return Ok(()) };
    let Some(added) = operation.get("dataToPush").filter(|added| is_truthy(added)) else {
        return check_each(am, std::iter::once(path), may_write_some);
    };
    let mut written = Vec::new();
    columns_of(added, path, &mut written);
    check_written(am, written.iter().map(String::as_str))
}

/// The columns a value fills which goes to a path : the paths of what is in it, or the path itself for a plain value.
fn columns_of(value: &Bson, path: &str, columns: &mut Vec<String>) {
    match value {
        Bson::Array(items) if !items.is_empty() => items.iter().for_each(|item| columns_of(item, path, columns)),
        Bson::Document(fields) if !fields.is_empty() => {
            fields.iter().for_each(|(key, value)| columns_of(value, &format!("{path}.{key}"), columns));
        }
        _ if columns.iter().any(|known| known == path) => {}
        _ => columns.push(path.to_owned()),
    }
}

/// Holds the columns at these paths to what every group with rules for the table says.
fn check_each<'p>(
    am: &AmData,
    paths: impl Iterator<Item = &'p str>,
    is_allowed: fn(&Document, &str) -> bool,
) -> Outcome<()> {
    let Some(schema) = am.schema.as_deref().filter(|_| am.common.api_access_type != AccessType::Public) else {
        return Ok(());
    };
    let rules = rules_of(am.common.api_user.as_ref(), am.instance.get_str("name").unwrap_or_default(), schema);
    if rules.is_empty() {
        return Ok(());
    }
    for path in paths {
        // `items.$[item].price`, `items.0.price` : a place in a list is no column.
        let steps: Vec<&str> = path
            .split('.')
            .filter(|step| !step.starts_with('$') && !step.bytes().all(|byte| byte.is_ascii_digit()))
            .collect();
        let column = steps.join(".");
        if let Some(rules) = rules.iter().find(|rules| !is_allowed(rules, &column)) {
            let is_known = may_read(rules, &column);
            let what = if is_known { format!("\"{column}\"") } else { "a column of this request".to_owned() };
            return Err(Thrown::Errors(vec![doc! {
                "message": format!("Your groups do not let you write {what}."),
                "field": if is_known { Bson::String(column) } else { Bson::Null },
                "code": status::FORBIDDEN,
                "action": "Leave it out of the request, or let the group write it.",
            }]));
        }
    }
    Ok(())
}

/// Whether the rules of a table let a column be written, or a part of it.
fn may_write_some(rules: &Document, path: &str) -> bool {
    rules.iter().any(|(listed, allowed)| {
        let is_it_or_below = listed.strip_prefix(path).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'));
        is_it_or_below && allowed.as_document().and_then(|allowed| allowed.get("allowWrite")).is_some_and(is_truthy)
    })
}

fn may(rules: &Document, path: &str, what: &str) -> bool {
    let is_it_or_below =
        |listed: &str| listed.strip_prefix(path).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'));
    let mut listed = rules.iter().filter(|(name, _)| is_it_or_below(name)).peekable();
    listed.peek().is_some()
        && listed.all(|(_, allowed)| allowed.as_document().and_then(|allowed| allowed.get(what)).is_some_and(is_truthy))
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

/// What a group lists of a table : the columns by their paths, the same as a tree, and what the schema says of them.
struct Listed<'a> {
    columns: &'a Document,
    tree: &'a Document,
    properties: Option<&'a Bson>,
}

fn one(who: &Who<'_>, sending: Sending, listed: &Listed<'_>, row: &mut Bson) -> Outcome<()> {
    for (path, allowed) in listed.columns {
        let path: Vec<&str> = path.split('.').collect();
        column(who, sending, allowed, row, &path)?;
    }
    not_listed(sending, row, listed.tree, listed.properties)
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

/// What a group does not list is not there for its users (`removeDataPropertyNotInFieldObj`). A text in a list is a value of
/// its column, and has no columns of its own. (The Node.js backend read it letter by letter, and a row with such a list was
/// an error for these users.) Nor has a column of free data (`EType.json`) : who may read it reads what is in it, and nobody
/// can list that.
fn not_listed(sending: Sending, data: &mut Bson, tree: &Document, properties: Option<&Bson>) -> Outcome<()> {
    let object = match data {
        Bson::Document(object) => object,
        Bson::Array(items) => {
            return items.iter_mut().try_for_each(|item| not_listed(sending, item, tree, properties));
        }
        _ => return Ok(()),
    };
    // (What the schema says of the items of a list is in a list too.)
    let of_items = |property: &'_ Bson| property.as_array().and_then(|items| items.first()).cloned();
    let described = properties.map(|properties| of_items(properties).unwrap_or_else(|| properties.clone()));
    let keys: Vec<String> = object.keys().cloned().collect();
    for key in keys {
        let Some(value) = object.get_mut(&key).filter(|value| !matches!(value, Bson::Undefined)) else { continue };
        if let Some(listed) = tree.get(&key).filter(|listed| is_truthy(listed)) {
            let property = described.as_ref().and_then(Bson::as_document).and_then(|of| of.get(&key));
            let is_free = |property: &Bson| {
                super::schema::is_json(property)
                    || property.as_array().and_then(|items| items.first()).is_some_and(super::schema::is_json)
            };
            if property.is_some_and(is_free) {
                continue;
            }
            let none = Document::new();
            not_listed(sending, value, listed.as_document().unwrap_or(&none), property)?;
        } else if sending == Sending::User {
            object.remove(&key);
        } else {
            return Err(Thrown::Errors(vec![doc! {
                "message": format!("Field '{key}' is not provided in schema."),
                "field": key.clone(),
                "code": status::FORBIDDEN,
                "action": format!("You can declare '{key}' field in schema or you can remove it from your query/save/update operation."),
            }]));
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
    fn what_is_in_a_column_of_free_data_belongs_to_the_column() {
        let schema = doc! {
            "databaseName": "inventory", "collectionName": "customers",
            "properties": { "name": "string", "meta": { "__type": "json" }, "box": { "inside": "json", "size": "number" }, "notes": [{ "__type": "json" }] },
        };
        let yes = || doc! { "allowRead": true, "allowWrite": true };
        let columns = doc! { "name": yes(), "meta": yes(), "box.inside": yes(), "notes": yes() };
        let row = bson!({ "name": "a", "meta": { "color": "blue", "parts": [{ "deep": 1 }] }, "box": { "inside": { "x": 5 } }, "notes": [{ "by": "b" }] });
        for sending in [Sending::User, Sending::Save] {
            let user = user(vec![group(columns.clone(), doc! { "allFields": false })]);
            let mut data = row.clone();
            of_table(Some(&user), "mongodb", &schema, sending, &mut data).expect("the caller may");
            assert_eq!(data, row);
        }
        // What is beside it is what it was.
        let user = user(vec![group(columns, doc! { "allFields": false })]);
        let mut data = bson!({ "name": { "first": "a" }, "box": { "inside": { "x": 5 }, "size": 7 }, "secret": 1 });
        of_table(Some(&user), "mongodb", &schema, Sending::User, &mut data).expect("read");
        assert_eq!(data, bson!({ "name": {}, "box": { "inside": { "x": 5 } } }));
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
    fn a_column_is_read_with_all_there_is_below_it() {
        let columns = doc! {
            "name": { "allowRead": true, "allowWrite": false },
            "secret": { "allowRead": false, "allowWrite": true },
            "address.city": { "allowRead": true, "allowWrite": true },
            "address.street": { "allowRead": false, "allowWrite": true },
            "ages.age": { "allowRead": true, "allowWrite": true },
        };
        for (path, reads, writes) in [
            ("name", true, false),
            ("secret", false, true),
            ("address", false, true),
            ("address.city", true, true),
            ("ages", true, true),
            ("nam", false, false),
            ("other", false, false),
        ] {
            assert_eq!((may_read(&columns, path), may_write(&columns, path)), (reads, writes), "{path}");
        }
        for (path, writes) in [("ages", true), ("ages.age", true), ("address", true), ("name", false), ("nam", false)] {
            assert_eq!(may_write_some(&columns, path), writes, "{path}");
        }
        // What an operation adds to a list are the columns of its items.
        let written = |value: Bson| {
            let mut columns = Vec::new();
            columns_of(&value, "ages", &mut columns);
            columns
        };
        assert_eq!(
            written(bson!([{ "age": 5, "of": { "who": "Ada", "when": [] } }, { "age": 6 }])),
            ["ages.age", "ages.of.who", "ages.of.when"]
        );
        assert_eq!(written(bson!(["a", "b"])), ["ages"]);
        assert_eq!(written(bson!({})), ["ages"]);
        let schema = doc! { "databaseName": "inventory", "collectionName": "customers" };
        let of = |opens: Document| user(vec![group(columns.clone(), opens)]);
        assert_eq!(rules_of(Some(&of(doc! {})), "mongodb", &schema), [&columns]);
        assert!(rules_of(Some(&of(doc! {})), "other", &schema).is_empty());
        assert!(rules_of(Some(&of(doc! { "allFields": true })), "mongodb", &schema).is_empty());
        assert!(rules_of(None, "mongodb", &schema).is_empty());
    }

    #[test]
    fn what_may_not_be_written_is_refused() {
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
        // A column which is not read may still be written.
        assert_eq!(applied(columns, Sending::Save, bson!({ "hidden": 1 })).ok(), Some(bson!({ "hidden": 1 })));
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
    fn a_list_of_values_stays_whole() {
        let columns = doc! { "tags": { "allowRead": true, "allowWrite": true } };
        for row in [bson!({ "tags": ["a", "b"] }), bson!({ "tags": [1, null] }), bson!({ "tags": [["a"], []] })] {
            assert_eq!(applied(columns.clone(), Sending::User, row.clone()).ok(), Some(row.clone()));
            assert_eq!(applied(columns.clone(), Sending::Save, row.clone()).ok(), Some(row));
        }
    }
}
