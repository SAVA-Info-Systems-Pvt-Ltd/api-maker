//! The columns of a table its server writes, said in the settings of the table instead of in a hook.
//!
//! ```ts
//! serverWrites: { status: 'OPEN', active: true, created_at: 'NOW' },
//! ```
//!
//! What a caller sends for these columns is thrown away. A new row gets the values which stand there (`'NOW'` : the time of
//! the save), and a change leaves the columns as they are : the state of a ticket, the balance of a wallet, the day a row was
//! made are for the code of the account to write. A write which can not leave them alone (the replacement of a whole row, a
//! pipeline) is refused.
//!
//! It is for the callers of the APIs, as `rowOwner` is ([`super::row_owner`]) : code (`g.sys.db`) writes what it wants, and so
//! do the persons who reach every row (`rowOwner.everybody`). It is done before the hooks, whose code may decide otherwise,
//! and before the rows are checked and converted : a required column has its value by then, on every database.

use std::sync::Arc;

use am_value::js::value::{is_nullish, is_truthy};
use bson::{Bson, DateTime, Document, doc};

use super::hooks::Query;
use super::row_owner::{overlaps, refused, touches};
use crate::error::Outcome;
use crate::request::{ApiRequest, Common};
use crate::security::api_family;

/// The name of the setting.
pub(crate) const SERVER_WRITES: &str = "serverWrites";
/// The value which is the time of the save.
const NOW: &str = "NOW";

/// What the settings of a table say of it, or what is wrong with that.
pub(crate) type Declared = Result<ServerWrites, String>;

/// The columns the server writes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ServerWrites {
    /// Each with the value a new row gets.
    columns: Vec<(String, Bson)>,
    /// The primary key of the table, when its schema says it : a row of a master save which carries one is changed.
    key: Option<String>,
}

/// What the settings of a table say. `None` : its server writes nothing.
pub(crate) fn declared(settings: &Document) -> Option<Declared> {
    let given = settings.get(SERVER_WRITES).filter(|given| !is_nullish(given))?;
    let Bson::Document(columns) = given else {
        return Some(Err(format!("{SERVER_WRITES} is an object of columns and values, ex : {{ status: 'OPEN' }}.")));
    };
    if let Some(column) = columns.keys().find(|column| column.trim().is_empty() || column.starts_with('$')) {
        return Some(Err(format!("{SERVER_WRITES} : '{column}' is no name of a column.")));
    }
    if columns.is_empty() {
        return None;
    }
    let columns = columns.iter().map(|(column, value)| (column.trim().to_owned(), value.clone())).collect();
    Some(Ok(ServerWrites { columns, key: None }))
}

/// The columns the server of a table writes, for a request of a caller : not for code, nor for the persons who reach every
/// row. (A setting which can not be read never gets here : it is refused where it is saved.)
pub(super) fn for_a_caller(am: &Common) -> Option<Arc<Declared>> {
    let declared = am.hooks.server_writes.as_ref()?;
    let reaches_every_row = am
        .hooks
        .row_owner
        .as_deref()
        .and_then(|owner| owner.as_ref().ok())
        .is_some_and(|owner| owner.is_for_everybody(&am.auth));
    (am.internals.serves_a_caller() && !reaches_every_row).then(|| Arc::clone(declared))
}

impl ServerWrites {
    /// The same for a table whose primary key is known.
    pub(super) fn of_a_table_with(self, key: Option<String>) -> Self {
        Self { key, ..self }
    }

    /// The names of the columns.
    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        self.columns.iter().map(|(column, _)| column.as_str())
    }

    /// Takes what a caller sends for the columns out of the request of an API, and writes them into new rows. Doing it once more
    /// changes nothing.
    ///
    /// # Errors
    ///
    /// A write which can not leave the columns alone (403).
    pub(super) fn on(&self, request: &mut ApiRequest, api: &str, query: &Query<'_>) -> Outcome<()> {
        match api_family(api) {
            Some("QUERY_FIND") if api.ends_with("PUT_UPDATE_BY_ID") => {
                let inserts = matches!(query, Query::Read(read) if read.get("upsert").is_some_and(is_truthy));
                self.change(&mut request.body, inserts)
            }
            Some("QUERY_FIND") if api.ends_with("PUT_REPLACE_BY_ID") => {
                Err(self.refuses("a row can not be replaced as a whole. Change the other columns with update-by-id"))
            }
            Some("BODY_FIND") => match &mut request.body {
                Bson::Document(body) => self.on_body(api, body),
                _ => Ok(()),
            },
            Some("STAMP_OWNER") => {
                if !is_truthy(&request.body) {
                    request.body = Bson::Document(Document::new());
                }
                let is_master_save = api.ends_with("MASTER_SAVE");
                match &mut request.body {
                    Bson::Array(rows) => {
                        let rows = rows.iter_mut().filter_map(Bson::as_document_mut);
                        rows.for_each(|row| self.row(row, is_master_save));
                    }
                    Bson::Document(row) => self.row(row, is_master_save),
                    _ => {}
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// [`Self::on`] for an API whose filter is in its body.
    pub(super) fn on_body(&self, api: &str, body: &mut Document) -> Outcome<()> {
        if api.ends_with("UPDATE_MANY")
            && let Some(changes) = body.get_mut("updateData")
        {
            return self.change(changes, false);
        }
        if api.ends_with("ARRAY_OPERATIONS")
            && let Ok(operations) = body.get_array("operations")
        {
            let is_ours = |operation: &Document| {
                let path = operation.get("path").map(am_value::js::value::to_text).unwrap_or_default();
                let set = operation.get_document("dataToSet").ok();
                self.names().any(|column| overlaps(&path, column) || set.is_some_and(|set| touches(set, column)))
            };
            if operations.iter().filter_map(Bson::as_document).any(is_ours) {
                return Err(self.refuses("an array operation can not change them"));
            }
        }
        Ok(())
    }

    /// A row which is saved : a new one gets the values, one which carries its key is changed.
    fn row(&self, row: &mut Document, is_master_save: bool) {
        let has_its_key = self.key.as_deref().is_some_and(|key| row.get(key).is_some_and(|key| !is_nullish(key)));
        self.take_out(row);
        if is_master_save && has_its_key {
            return;
        }
        for (column, value) in &self.columns {
            let value = if value.as_str() == Some(NOW) { Bson::DateTime(DateTime::now()) } else { value.clone() };
            put(row, column, value);
        }
    }

    /// The columns of an update : they stay as they are.
    fn change(&self, changes: &mut Bson, inserts: bool) -> Outcome<()> {
        let changes = match changes {
            Bson::Document(changes) => changes,
            // A pipeline works its values out in the database.
            Bson::Array(stages) if !stages.is_empty() => {
                return Err(
                    self.refuses("an update by a pipeline can not leave them alone. Send the columns to change")
                );
            }
            _ => return Ok(()),
        };
        if inserts {
            return Err(self.refuses("an update which inserts a row can not write them. Save the row first"));
        }
        let was_empty = changes.is_empty();
        if changes.keys().any(|key| key.starts_with('$')) {
            for (operator, fields) in changes.iter_mut().filter(|(operator, _)| operator.starts_with('$')) {
                let Bson::Document(fields) = fields else { continue };
                self.parts_of(fields)?;
                let renames =
                    |column: &str| fields.values().any(|to| to.as_str().is_some_and(|to| overlaps(to, column)));
                if operator == "$rename" && self.names().any(renames) {
                    return Err(self.refuses("no other column can be renamed to them"));
                }
                self.take_out(fields);
            }
            let empty: Vec<String> = changes
                .iter()
                .filter(|(operator, fields)| {
                    operator.starts_with('$') && fields.as_document().is_some_and(Document::is_empty)
                })
                .map(|(operator, _)| operator.clone())
                .collect();
            for operator in empty {
                changes.remove(&operator);
            }
        } else {
            self.parts_of(changes)?;
            self.take_out(changes);
        }
        if changes.is_empty() && !was_empty {
            return Err(self.refuses("nothing else was sent to change"));
        }
        Ok(())
    }

    /// Takes the columns out of a row, and what is a part of them : `status`, `address.city` of `address: { city }`.
    fn take_out(&self, row: &mut Document) {
        for column in self.names() {
            let ours: Vec<String> = row
                .keys()
                .filter(|key| *key == column || key.strip_prefix(column).is_some_and(|rest| rest.starts_with('.')))
                .cloned()
                .collect();
            for key in ours {
                row.remove(&key);
            }
            take_out_below(row, column);
        }
    }

    /// A column which is a part of one that is written as a whole (`address: { zip }` where the server writes `address.city`) would
    /// be gone after the change.
    fn parts_of(&self, changes: &Document) -> Outcome<()> {
        let replaced = self.names().find_map(|column| {
            let is_above = |key: &&String| column.strip_prefix(key.as_str()).is_some_and(|rest| rest.starts_with('.'));
            changes.keys().find(is_above).map(|key| (column, key))
        });
        match replaced {
            Some((column, key)) => Err(refused(format!(
                "\"{column}\" is written by the server (serverWrites) : change the parts of \"{key}\" one by one."
            ))),
            None => Ok(()),
        }
    }

    fn refuses(&self, why: &str) -> crate::error::Thrown {
        let names = self.names().map(|column| format!("\"{column}\"")).collect::<Vec<_>>().join(", ");
        let is_one = self.columns.len() == 1;
        refused(format!("{names} {} written by the server (serverWrites) : {why}.", if is_one { "is" } else { "are" }))
    }
}

/// Takes `address.city` out of `address: { city, zip }`.
fn take_out_below(row: &mut Document, column: &str) {
    for (at, _) in column.match_indices('.') {
        if let Some(Bson::Document(inner)) = row.get_mut(&column[..at]) {
            let below = &column[at + 1..];
            inner.remove(below);
            take_out_below(inner, below);
        }
    }
}

/// Writes a column of a new row : in the object the row has for it (`address: { zip }`), else as a nested row.
fn put(row: &mut Document, column: &str, value: Bson) {
    match column.split_once('.') {
        Some((first, rest)) => {
            if !matches!(row.get(first), Some(Bson::Document(_))) {
                row.insert(first, doc! {});
            }
            if let Some(Bson::Document(inner)) = row.get_mut(first) {
                put(inner, rest, value);
            }
        }
        None => {
            row.insert(column, value);
        }
    }
}

#[cfg(test)]
#[path = "server_writes_tests.rs"]
mod tests;
