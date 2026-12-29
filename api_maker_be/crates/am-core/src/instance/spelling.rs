//! One column in several spellings. MySQL and MariaDB take `CUSTOMER_ID` for `customer_id`, and MariaDB `ſtatus` for `status`. A
//! setting which says something of a column ([`super::row_owner`], [`super::server_writes`]) means the column, whatever a caller
//! calls it.
//!
//! So a row which goes to the APIs without a schema is looked at first : another spelling of a column the settings name gets its
//! name, and a name which is not in plain letters has to be the one of a column the schema of the table knows. (Which letters
//! are one for a collation is known to the database alone.) The APIs with a schema know the columns by their names.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use super::row_owner::refused;
use crate::consts::status;
use crate::error::{Outcome, Thrown};
use crate::request::{ApiRequest, Common};
use crate::security::api_family;

/// Whether a kind of database takes more than one spelling of a column.
pub(super) fn are_many(instance: &Document) -> bool {
    instance.get_str("type").is_ok_and(|kind| ["MYSQL_DB", "MARIA_DB"].contains(&kind))
}

/// The columns the settings of a table say something of, where its database takes more than one spelling of them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Spelling {
    columns: Vec<String>,
    /// Every column the schema of the table names.
    known: Vec<String>,
}

/// The spelling the rows of a request are looked at for : of a caller, on an API without a schema.
pub(super) fn of_a_caller(am: &Common) -> Option<Arc<Spelling>> {
    am.hooks.spelling.as_ref().filter(|_| am.internals.serves_a_caller() && am.api.id.starts_with("GEN_")).cloned()
}

impl Spelling {
    /// `None` when the settings name no column.
    pub(super) fn of(columns: Vec<String>, schema: Option<&Document>) -> Option<Self> {
        let known = schema.and_then(|schema| schema.get_document("properties").ok());
        let known = known.map(|columns| columns.keys().cloned().collect()).unwrap_or_default();
        (!columns.is_empty()).then_some(Self { columns, known })
    }

    /// Calls the columns in the rows a request writes by their names.
    ///
    /// # Errors
    ///
    /// A name the database could take for a column of the settings (403).
    pub(super) fn on(&self, request: &mut ApiRequest, api: &str) -> Outcome<()> {
        match (api_family(api), &mut request.body) {
            (Some("STAMP_OWNER"), rows) => self.rows(rows),
            (Some("QUERY_FIND"), row) if api.ends_with("PUT_UPDATE_BY_ID") => self.rows(row),
            (Some("BODY_FIND"), Bson::Document(body)) => self.on_body(api, body),
            _ => Ok(()),
        }
    }

    /// [`Self::on`] for an API whose filter is in its body.
    pub(super) fn on_body(&self, api: &str, body: &mut Document) -> Outcome<()> {
        let changes = body.get_mut("updateData").filter(|_| api.ends_with("UPDATE_MANY"));
        changes.map_or(Ok(()), |changes| self.rows(changes))
    }

    fn rows(&self, rows: &mut Bson) -> Outcome<()> {
        match rows {
            Bson::Array(rows) => rows.iter_mut().filter_map(Bson::as_document_mut).try_for_each(|row| self.row(row)),
            Bson::Document(row) => self.row(row),
            _ => Ok(()),
        }
    }

    fn row(&self, row: &mut Document) -> Outcome<()> {
        let is_plain = |name: &str| name == name.trim() && name.chars().all(|letter| (' '..='~').contains(&letter));
        let mut others: Vec<(String, &String)> = Vec::new();
        for name in row.keys().filter(|name| !self.columns.contains(name)) {
            if let Some(column) = self.columns.iter().find(|column| column.eq_ignore_ascii_case(name)) {
                others.push((name.clone(), column));
            } else if !(is_plain(name) && self.columns.iter().all(|column| is_plain(column)))
                && !self.known.contains(name)
            {
                return Err(refused(format!(
                    "The schema of this table names no column \"{name}\", and its database could take it for \"{}\" : call each column by its name.",
                    self.columns.join("\" or \"")
                )));
            }
        }
        for (name, column) in others {
            let value = row.remove(&name);
            if let Some(value) = value.filter(|_| !row.contains_key(column)) {
                row.insert(column.clone(), value);
            }
        }
        Ok(())
    }
}

/// A column which gets two values in one update, in two spellings. MySQL and MariaDB take the last one without a word : a hook
/// which writes the column would write it for nothing.
///
/// # Errors
///
/// Such an update (400).
pub(super) fn each_once(row: &Document) -> Outcome<()> {
    // What the two have of a letter in more than one form : `S`, `s` and `ſ`, `K` and the sign of Kelvin, `I`, `i` and `İ`.
    let one = |name: &str| -> String {
        let same = name.chars().flat_map(char::to_uppercase).flat_map(char::to_lowercase);
        same.filter(|letter| *letter != '\u{307}').collect()
    };
    let mut seen: Vec<(String, &String)> = Vec::new();
    for name in row.keys() {
        let letters = one(name);
        if let Some((_, other)) = seen.iter().find(|(known, _)| *known == letters) {
            let message = format!("\"{other}\" and \"{name}\" are one column of this table : send one value for it.");
            return Err(Thrown::Errors(vec![doc! { "code": status::BAD_REQUEST, "message": message }]));
        }
        seen.push((letters, name));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    fn spelling(columns: &[&str], known: &[&str]) -> Spelling {
        let properties: Document = known.iter().map(|name| ((*name).to_owned(), Bson::Null)).collect();
        let columns = columns.iter().map(|name| (*name).to_owned()).collect();
        Spelling::of(columns, Some(&doc! { "properties": properties })).expect("columns")
    }

    fn row(spelling: &Spelling, row: Document) -> Result<Document, String> {
        let mut rows = Bson::Document(row);
        match spelling.rows(&mut rows) {
            Ok(()) => Ok(rows.as_document().cloned().expect("a row")),
            Err(Thrown::Errors(errors)) => Err(errors[0].get_str("message").unwrap_or_default().to_owned()),
            Err(other) => panic!("{other:?}"),
        }
    }

    #[test]
    fn another_spelling_gets_the_name_of_the_column() {
        let of = spelling(&["customer_id", "status"], &["id", "customer_id", "status", "total"]);
        assert_eq!(
            row(&of, doc! { "CUSTOMER_ID": 2, "Status": "x", "Total": 1 }),
            Ok(doc! { "Total": 1, "customer_id": 2, "status": "x" })
        );
        // Both : the one with the name stays.
        assert_eq!(row(&of, doc! { "customer_id": 1, "CUSTOMER_ID": 2 }), Ok(doc! { "customer_id": 1 }));
        assert_eq!(row(&of, doc! { "customer_id": 1, "note": 2 }), Ok(doc! { "customer_id": 1, "note": 2 }));
        assert_eq!(Spelling::of(Vec::new(), None), None);
    }

    /// Letters a database may not tell apart : a long s, one of another width, a space at the end, one which is not seen.
    #[test]
    fn a_name_the_database_could_take_for_the_column_is_refused() {
        let of = spelling(&["status"], &["id", "status", "größe", "名前"]);
        for name in [
            "\u{17f}tatus",
            "\u{ff53}tatus",
            "status ",
            "sta\u{ad}tus",
            "status\u{1f600}",
            "st\u{e1}tus",
            "sta\u{0}tus",
        ] {
            let said = row(&of, doc! { name: "paid" }).expect_err(name);
            assert!(said.contains("could take it for \"status\""), "{said}");
        }
        // A column the schema knows is one, whatever its letters.
        for name in ["größe", "名前"] {
            assert_eq!(row(&of, doc! { name: 5 }), Ok(doc! { name: 5 }));
        }
        // `grosse` can be `größe` : with such a name in the settings every column has to be one the schema knows.
        let of = spelling(&["größe"], &["id", "größe", "total"]);
        assert_eq!(row(&of, doc! { "total": 5 }), Ok(doc! { "total": 5 }));
        assert!(row(&of, doc! { "grosse": 5 }).is_err());
    }

    #[test]
    fn the_rows_are_found_in_every_api_which_writes() {
        let of = spelling(&["status"], &[]);
        for (api, body, wanted) in [
            ("GEN_PUT_UPDATE_BY_ID", bson!({ "STATUS": 1 }), bson!({ "status": 1 })),
            ("GEN_POST_BULK_INSERT", bson!({ "STATUS": 1 }), bson!({ "status": 1 })),
            ("GEN_POST_BULK_INSERT", bson!([{ "STATUS": 1 }, 5, { "a": 1 }]), bson!([{ "status": 1 }, 5, { "a": 1 }])),
            (
                "GEN_UPDATE_MANY",
                bson!({ "find": { "STATUS": 2 }, "updateData": { "STATUS": 1 } }),
                bson!({ "find": { "STATUS": 2 }, "updateData": { "status": 1 } }),
            ),
            ("GEN_GET_ALL", bson!({ "STATUS": 1 }), bson!({ "STATUS": 1 })),
        ] {
            let mut request = ApiRequest { body, ..ApiRequest::default() };
            of.on(&mut request, api).expect("settled");
            assert_eq!(request.body, wanted, "{api}");
        }
    }

    #[test]
    fn a_column_gets_one_value() {
        assert!(each_once(&doc! { "customer_id": 1, "status": "x", "名前": 1, "名": 2 }).is_ok());
        for other in ["CUSTOMER_ID", "Customer_Id", "cu\u{17f}tomer_id", "customer_\u{130}d"] {
            let twice = each_once(&doc! { "customer_id": 1, "total": 5, other: 2 });
            assert!(
                matches!(twice, Err(Thrown::Errors(ref errors)) if errors[0].get_i32("code").ok() == Some(400)),
                "{other} : {twice:?}"
            );
        }
    }
}
