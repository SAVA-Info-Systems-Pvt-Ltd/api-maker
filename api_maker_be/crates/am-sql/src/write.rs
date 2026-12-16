//! `DELETE`, `INSERT` and `UPDATE` : the `$delete`, `$insert` and `$update` operators, in the forms the backend
//! writes rows with.

use am_value::js::value::{as_number, is_truthy, to_text};
use bson::{Bson, Document};

use super::select::push_part;
use super::{Builder, Built, CATALOG, Dialect, Error, Options, Result, is_operator, is_primitive, message};

/// The `DELETE` statement for a query (`sql.$delete(query)`) : `$from`, `$where` and, for MySQL and MariaDB,
/// `$limit`.
///
/// # Errors
///
/// The message json-sql-builder2 throws for a query it refuses, or [`Error::Unsupported`].
pub fn delete(dialect: Dialect, query: &Document, options: Options) -> Result<Built> {
    let mut builder = Builder::new(dialect, options);
    let sql = builder.delete(query)?;
    Ok(builder.built(sql))
}

/// The `INSERT` statement for a query (`sql.$insert(query)`) : `$table`, and the rows as `$documents`, one object
/// or a list of them. The columns are the ones of the first row.
///
/// # Errors
///
/// The message json-sql-builder2 throws for a query it refuses, or [`Error::Unsupported`].
pub fn insert(dialect: Dialect, query: &Document, options: Options) -> Result<Built> {
    let mut builder = Builder::new(dialect, options);
    let sql = builder.insert(query)?;
    Ok(builder.built(sql))
}

/// The `UPDATE` statement for a query (`sql.$update(query)`) : `$table`, `$set` and `$where`.
///
/// # Errors
///
/// The message json-sql-builder2 throws for a query it refuses, or [`Error::Unsupported`].
pub fn update(dialect: Dialect, query: &Document, options: Options) -> Result<Built> {
    let mut builder = Builder::new(dialect, options);
    let sql = builder.update(query)?;
    Ok(builder.built(sql))
}

/// What a value of a row is, for the statement which writes it.
enum Written {
    /// Its place in the text. Empty for a text which stands for no SQL at all (`__:`).
    Place(String),
    /// A value no statement takes : the name of its type, and how it is printed.
    Refused(&'static str, String),
}

impl Builder {
    fn delete(&mut self, query: &Document) -> Result<String> {
        let given = |name: &str| query.get(name).filter(|value| !matches!(value, Bson::Undefined));
        for key in query.keys() {
            // Only MySQL and MariaDB limit what a `DELETE` removes : elsewhere the helper is refused, also
            // without a value.
            let known = match key.as_str() {
                "$from" | "$where" => true,
                "$limit" => self.dialect.limit_in_delete,
                _ => false,
            };
            if !known {
                return Err(Error::Unsupported);
            }
        }
        let mut sql = String::from("DELETE");
        match given("$from") {
            Some(Bson::String(table)) => push_part(&mut sql, "FROM ", &self.quote(table)?),
            _ => return Err(Error::Unsupported),
        }
        self.where_part(&mut sql, given("$where"))?;
        if let Some(rows) = given("$limit") {
            if as_number(rows).is_none() {
                return Err(Error::Unsupported);
            }
            let place = self.add_value(rows)?;
            push_part(&mut sql, "LIMIT ", &place);
        }
        Ok(sql)
    }

    fn insert(&mut self, query: &Document) -> Result<String> {
        if query.keys().any(|key| key != "$documents" && key != "$table") {
            return Err(Error::Unsupported);
        }
        let not_linked = || {
            message(format!(
                "Try to link query. Helper '$documents' must be an Object or an Array of Objects. Query is: '{}'",
                am_value::json::to_string(&Bson::Document(query.clone()))
            ))
        };
        let (first, rows): (&Document, Option<&Vec<Bson>>) = match query.get("$documents") {
            Some(Bson::Document(row)) => (row, None),
            Some(Bson::Array(rows)) => match rows.first() {
                Some(Bson::Document(first)) => (first, Some(rows)),
                _ => return not_linked(),
            },
            // `link` leaves what is falsy alone, and the type of the helper is checked then : `null` is taken (and
            // printed), a falsy value of another type is refused.
            Some(Bson::Null) if matches!(query.get("$table"), Some(Bson::String(_))) => {
                let Some(Bson::String(table)) = query.get("$table") else { return Err(Error::Unsupported) };
                let mut sql = String::from("INSERT INTO");
                push_part(&mut sql, "", &self.quote(table)?);
                sql.push_str("null");
                return Ok(sql);
            }
            // A query without a table is refused before its helpers are checked.
            Some(_) if !matches!(query.get("$table"), Some(Bson::String(_))) => return Err(Error::Unsupported),
            Some(value @ (Bson::String(_) | Bson::Boolean(_) | Bson::Int32(_) | Bson::Int64(_) | Bson::Double(_)))
                if !is_truthy(value) =>
            {
                let kind = match value {
                    Bson::String(_) => "String",
                    Bson::Boolean(_) => "Boolean",
                    _ => "Number",
                };
                return message(format!(
                    "Using Helper '$documents' must be type of 'Object, Array', but got Type '{kind}' with value '{}'",
                    am_value::json::to_string(value)
                ));
            }
            Some(Bson::String(_) | Bson::Boolean(_) | Bson::Int32(_) | Bson::Int64(_) | Bson::Double(_)) => {
                return not_linked();
            }
            _ => return Err(Error::Unsupported),
        };
        let Some(Bson::String(table)) = query.get("$table") else { return Err(Error::Unsupported) };
        // Every row is read (`link`) before anything is checked or quoted : the columns of `null` can not be read.
        if let (Some(rows), Some(name)) = (rows, first.keys().next())
            && rows.iter().any(|row| matches!(row, Bson::Null))
        {
            return Err(Error::TypeError(format!("Cannot read properties of null (reading '{name}')")));
        }

        let mut sql = String::from("INSERT INTO");
        push_part(&mut sql, "", &self.quote(table)?);
        let mut columns = Vec::with_capacity(first.len());
        for name in first.keys() {
            columns.push(self.quote(name)?);
        }
        if !columns.is_empty() {
            sql.push_str(" (");
            sql.push_str(&columns.join(", "));
            sql.push(')');
        }
        match rows {
            None => {
                let places = self.row_values(first.values().map(Some))?;
                if !places.is_empty() {
                    sql.push_str(" VALUES (");
                    sql.push_str(&places);
                    sql.push(')');
                }
            }
            Some(rows) => {
                let mut records = Vec::with_capacity(rows.len());
                for row in rows {
                    // A row which is no other object has none of the columns.
                    let row = row.as_document();
                    let places = self.row_values(first.keys().map(|name| row.and_then(|row| row.get(name))))?;
                    records.push(format!("({places})"));
                }
                sql.push_str(" VALUES ");
                sql.push_str(&records.join(", "));
            }
        }
        Ok(sql)
    }

    /// The places of the values of one row, in the order of the columns. A value which writes nothing is left
    /// out.
    fn row_values<'a>(&mut self, values: impl Iterator<Item = Option<&'a Bson>>) -> Result<String> {
        let mut places: Vec<String> = Vec::new();
        for value in values {
            match self.written(value.unwrap_or(&Bson::Undefined))? {
                Written::Place(place) => {
                    if !place.is_empty() {
                        places.push(place);
                    }
                }
                Written::Refused(kind, shown) => {
                    return message(format!(
                        "Using Helper '$values' must be type of 'Array->Primitive, Object, Function', but got '{kind}' with value '{shown}'"
                    ));
                }
            }
        }
        Ok(places.join(", "))
    }

    fn update(&mut self, query: &Document) -> Result<String> {
        if query.keys().any(|key| key != "$set" && key != "$where" && key != "$table") {
            return Err(Error::Unsupported);
        }
        let Some(Bson::String(table)) = query.get("$table") else { return Err(Error::Unsupported) };
        let mut sql = String::from("UPDATE");
        push_part(&mut sql, "", &self.quote(table)?);

        match query.get("$set") {
            None | Some(Bson::Undefined) => {}
            Some(Bson::Document(columns)) => {
                let mut parts: Vec<String> = Vec::with_capacity(columns.len());
                for (name, value) in columns {
                    // `column->key` writes into a JSON column of PostgreSQL : not built here.
                    if self.dialect.json_arrow && name.contains("->") {
                        return Err(Error::Unsupported);
                    }
                    // An object which is no JSON value is an expression (`<identifier> = <value>`).
                    if let Bson::Document(object) = value
                        && !is_json_value(object)
                    {
                        let expression = self.set_expression(name, object)?;
                        if !expression.is_empty() {
                            parts.push(expression);
                        }
                        continue;
                    }
                    match self.written(value)? {
                        // A name which starts with `$` (an update written for MongoDB) is no column : the builder
                        // leaves it out (`<key-ident>` of an operator), and the database refuses what is left. A
                        // JSON value names it (`<identifier>`).
                        Written::Place(place) if name.starts_with('$') && !matches!(value, Bson::Document(_)) => {
                            parts.push(format!("= {place}"));
                        }
                        Written::Place(place) => parts.push(format!("{} = {place}", self.quote(name)?)),
                        Written::Refused(kind, shown) => {
                            return message(format!(
                                "Using Helper '$set' must be type of 'Object->String, Number, Boolean, Object, Function', but got '{kind}' with value '{shown}'"
                            ));
                        }
                    }
                }
                push_part(&mut sql, "SET ", &parts.join(", "));
            }
            // A list or a text in place of the columns. For PostgreSQL, `link` reads its keys as the names of
            // columns first, and a number has no `indexOf`.
            Some(Bson::Array(items)) if self.dialect.json_arrow && !items.is_empty() => {
                return Err(Error::TypeError("key.indexOf is not a function".to_owned()));
            }
            Some(Bson::String(text)) if self.dialect.json_arrow && !text.is_empty() => {
                return Err(Error::TypeError("key.indexOf is not a function".to_owned()));
            }
            Some(value @ (Bson::Array(_) | Bson::String(_))) => {
                let kind = if matches!(value, Bson::Array(_)) { "Array" } else { "String" };
                return message(format!(
                    "Using Helper '$set' must be type of 'Object', but got Type '{kind}' with value '{}'",
                    am_value::json::to_string(value)
                ));
            }
            Some(_) => return Err(Error::Unsupported),
        }
        self.where_part(&mut sql, query.get("$where").filter(|value| !matches!(value, Bson::Undefined)))?;
        Ok(sql)
    }

    /// `WHERE ...`, when there are conditions.
    fn where_part(&mut self, sql: &mut String, conditions: Option<&Bson>) -> Result<()> {
        match conditions {
            None => Ok(()),
            Some(Bson::Document(conditions)) => {
                let conditions = self.conditions(conditions)?;
                push_part(sql, "WHERE ", &conditions);
                Ok(())
            }
            Some(_) => Err(Error::Unsupported),
        }
    }

    /// A value of a row : a text, a number, a boolean, a date or `null` goes to the values, and an object or a
    /// list for a JSON column comes as `{ $json: value }` and goes there as the JSON text of it.
    /// An object in place of the value of a column which is no JSON value (`__buildUnknown__` with the syntax
    /// `<identifier> = <value>`) : each of its keys is a column whose value has to be operators. A value which
    /// holds nothing writes `column = ` and nothing after it, which the database refuses. Operators are not built
    /// here yet.
    fn set_expression(&mut self, column: &str, object: &Document) -> Result<String> {
        let mut parts: Vec<String> = Vec::with_capacity(object.len());
        for (key, inner) in object {
            query_unknown(key, inner)?;
            parts.push(format!("{} = ", self.quote(column)?));
        }
        Ok(parts.join(", "))
    }

    fn written(&mut self, value: &Bson) -> Result<Written> {
        match value {
            Bson::Undefined => Ok(Written::Refused("undefined", "undefined".to_owned())),
            Bson::Array(items) => {
                // The message prints the list as JavaScript does : what it holds has to print the same here.
                fn prints_the_same(item: &Bson) -> bool {
                    match item {
                        Bson::String(_) | Bson::Boolean(_) | Bson::Null | Bson::Undefined | Bson::Document(_) => true,
                        Bson::Array(items) => items.iter().all(prints_the_same),
                        other => as_number(other).is_some(),
                    }
                }
                if !items.iter().all(prints_the_same) {
                    return Err(Error::Unsupported);
                }
                Ok(Written::Refused("Array", to_text(value)))
            }
            Bson::Document(holder) => {
                let mut items = holder.iter();
                match (items.next(), items.next()) {
                    (Some((name, json)), None) if name == "$json" => {
                        if !matches!(json, Bson::Document(_) | Bson::Array(_)) {
                            return Err(Error::Unsupported);
                        }
                        let text = am_value::json::to_string(json);
                        Ok(Written::Place(self.add_value(&Bson::String(text))?))
                    }
                    // A value the driver of the database writes itself, whatever it is ([`BIND`]).
                    (Some((name, bound)), None) if name == BIND => Ok(Written::Place(self.bind(bound.clone()))),
                    // Any other object is a query of operators : one whose keys are no operators writes nothing.
                    _ => {
                        for (key, inner) in holder {
                            query_unknown(key, inner)?;
                        }
                        Ok(Written::Place(String::new()))
                    }
                }
            }
            other if is_primitive(other) => Ok(Written::Place(self.add_value(other)?)),
            _ => Err(Error::Unsupported),
        }
    }
}

/// One key of an object the builder reads as a query of operators (`_queryUnknown(inner, key)`) : every key of
/// what it walks has to be an operator. A key which is no operator, over a value with nothing to walk, gives
/// nothing. An operator is not built here.
fn query_unknown(key: &str, inner: &Bson) -> Result<()> {
    if is_operator(key) {
        return Err(Error::Unsupported);
    }
    let unknown = |name: &str| message(format!("Error on building query. Unknown Operator '{name}' found."));
    match inner {
        Bson::Document(operators) => match operators.keys().next() {
            None => Ok(()),
            Some(first) if CATALOG.operators.contains(first) => Err(Error::Unsupported),
            Some(first) => unknown(first),
        },
        // A text and a list are walked by their places.
        Bson::String(text) if !text.is_empty() => unknown("0"),
        Bson::Array(items) if !items.is_empty() => unknown("0"),
        Bson::String(_) | Bson::Array(_) | Bson::Boolean(_) | Bson::Null => Ok(()),
        other if as_number(other).is_some() => Ok(()),
        _ => Err(Error::Unsupported),
    }
}

/// The key of an object which stands for one value of a row the driver of the database writes itself, whatever
/// it is (`{ $bind: [1, 2, 3] }`) : a list, an object or bytes, which the builder would read as SQL otherwise. The
/// value goes to the values of the statement as it is, and the driver writes it the way its column takes it (a
/// vector, a JSON value, an array of PostgreSQL, bytes). json-sql-builder2 knows no such helper : only the backend
/// writes it, around the values of the rows it writes (`SqlDriver::adapt` of the backend), never a caller.
pub const BIND: &str = "$bind";

/// Whether an object is the JSON value of a column (`{ $json: ... }`, made for MySQL and MariaDB), or a value the
/// driver writes itself (`{ $bind: ... }`).
fn is_json_value(object: &Document) -> bool {
    object.len() == 1 && (object.contains_key("$json") || object.contains_key(BIND))
}

/// Whether a value is one the backend made for a statement which writes : `{ $json: ... }` or `{ $bind: ... }`.
#[must_use]
pub fn is_wrapped(value: &Bson) -> bool {
    matches!(value, Bson::Document(object) if is_json_value(object))
}

#[cfg(test)]
mod tests {
    use bson::{bson, doc};

    use super::*;

    #[test]
    fn a_row_is_deleted_by_its_conditions() {
        let query = doc! { "$where": { "id": 5 }, "$from": "shop.orders", "$limit": 1 };
        let built = delete(Dialect::MYSQL, &query, Options::default()).expect("a statement");
        assert_eq!(built.sql, "DELETE FROM `shop`.`orders` WHERE `id` = ? LIMIT ?");
        assert_eq!(built.values, [bson!(5), bson!(1)]);

        // Only MySQL and MariaDB limit what a `DELETE` removes.
        assert_eq!(delete(Dialect::POSTGRESQL, &query, Options::default()), Err(Error::Unsupported));
        let query = doc! { "$where": {}, "$from": "public.orders" };
        let built = delete(Dialect::POSTGRESQL, &query, Options::default()).expect("a statement");
        assert_eq!(built.sql, "DELETE FROM \"public\".\"orders\"");
    }

    #[test]
    fn rows_are_inserted_with_the_columns_of_the_first_one() {
        let query = doc! { "$documents": { "a": 1, "b": { "$json": { "x": [1, "y"] } }, "c": null }, "$table": "s.t" };
        let built = insert(Dialect::MYSQL, &query, Options::default()).expect("a statement");
        assert_eq!(built.sql, "INSERT INTO `s`.`t` (`a`, `b`, `c`) VALUES (?, ?, ?)");
        assert_eq!(built.values, [bson!(1), bson!("{\"x\":[1,\"y\"]}"), Bson::Null]);

        let query = doc! { "$documents": [{ "a": 1, "b": "x" }, { "b": "y", "a": 2 }], "$table": "s.t" };
        let built = insert(Dialect::POSTGRESQL, &query, Options::default()).expect("a statement");
        assert_eq!(built.sql, "INSERT INTO \"s\".\"t\" (\"a\", \"b\") VALUES ($1, $2), ($3, $4)");
        assert_eq!(built.values, [bson!(1), bson!("x"), bson!(2), bson!("y")]);

        // A row without a column of the first one has no value for it.
        let query = doc! { "$documents": [{ "a": 1, "b": "x" }, { "a": 2 }], "$table": "s.t" };
        assert_eq!(
            insert(Dialect::MYSQL, &query, Options::default()),
            Err(Error::Message(
                "Using Helper '$values' must be type of 'Array->Primitive, Object, Function', but got 'undefined' with value 'undefined'"
                    .to_owned()
            ))
        );
    }

    #[test]
    fn columns_are_set_before_the_conditions() {
        let query = doc! { "$set": { "a": 1, "b": "__:NOW()" }, "$where": { "id": 7 }, "$table": "S.t" };
        let built = update(Dialect::POSTGRESQL, &query, Options::default()).expect("a statement");
        assert_eq!(built.sql, "UPDATE \"S\".\"t\" SET \"a\" = $1, \"b\" = NOW() WHERE \"id\" = $2");
        assert_eq!(built.values, [bson!(1), bson!(7)]);

        let strict = Options { allow_inline_sql: false };
        let built = update(Dialect::POSTGRESQL, &query, strict).expect("a statement");
        assert_eq!(built.sql, "UPDATE \"S\".\"t\" SET \"a\" = $1, \"b\" = $2 WHERE \"id\" = $3");

        let query = doc! { "$set": { "a": [1, 2] }, "$where": { "id": 7 }, "$table": "s.t" };
        assert_eq!(
            update(Dialect::MYSQL, &query, Options::default()),
            Err(Error::Message(
                "Using Helper '$set' must be type of 'Object->String, Number, Boolean, Object, Function', but got 'Array' with value '1,2'"
                    .to_owned()
            ))
        );
    }

    #[test]
    fn a_bound_value_goes_to_the_values_as_it_is() {
        let bytes = Bson::Binary(bson::Binary { subtype: bson::spec::BinarySubtype::Generic, bytes: vec![1, 2] });
        let row = doc! {
            "v": { "$bind": [1, 2.5] },
            "j": { "$bind": { "a": [1] } },
            "b": { "$bind": bytes.clone() },
            "t": { "$bind": "__:NOW()" },
            "n": 3,
        };
        let query = doc! { "$documents": [row.clone(), row], "$table": "s.t" };
        for dialect in Dialect::BUILT_IN {
            let built = insert(dialect, &query, Options::default()).expect("a statement");
            // Bound as they are : neither read as SQL (`__:`) nor as operators.
            let one = [bson!([1, 2.5]), bson!({ "a": [1] }), bytes.clone(), bson!("__:NOW()"), bson!(3)];
            assert_eq!(built.values, [one.clone(), one].concat(), "{dialect:?}");
            assert!(!built.sql.contains("NOW()"), "{}", built.sql);
        }
        let query =
            doc! { "$set": { "v": { "$bind": [1] }, "w": { "$json": [2] } }, "$where": { "id": 7 }, "$table": "s.t" };
        let built = update(Dialect::POSTGRESQL, &query, Options::default()).expect("a statement");
        assert_eq!(built.sql, "UPDATE \"s\".\"t\" SET \"v\" = $1, \"w\" = $2 WHERE \"id\" = $3");
        assert_eq!(built.values, [bson!([1]), bson!("[2]"), bson!(7)]);
        assert!(is_wrapped(&bson!({ "$bind": 1 })) && is_wrapped(&bson!({ "$json": [1] })));
        assert!(!is_wrapped(&bson!({ "$bind": 1, "x": 2 })) && !is_wrapped(&bson!([1])));
    }
}
