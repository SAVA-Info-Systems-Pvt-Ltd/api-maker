//! What a request which saves rows of several tables did so far.
//!
//! A row can carry the rows of other tables in place of their ids, and a master save saves a whole tree of
//! them : each of those rows is saved by a call of the insert or the update API inside the process. The calls
//! of one request share the list of what they did ([`Transactions`]), so that everything is taken back when a
//! later step fails, and the rows which were saved for one row of a master save ([`SavedRows`]), so that a row
//! further down gets the id of the row it belongs to.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use bson::{Bson, Document};
use parking_lot::Mutex;

/// What was done to a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    /// It was inserted : taking that back removes it.
    Insert,
    /// It was changed : taking that back writes the columns it had.
    Update,
}

/// A row a request saved or changed on its way (`ITransaction`), with what taking that back needs.
#[derive(Debug, Clone, PartialEq)]
pub struct Transaction {
    /// What was done.
    pub operation: Operation,
    /// The parameters of the call which did it : the table, and the id of the row.
    pub params: Document,
    /// The column the row is found by.
    pub primary_key: String,
    /// The other columns of its key, when it has more than one : the row is found by them too.
    pub beside: Document,
    /// The headers of the request the call was made for.
    pub headers: Document,
    /// The row as it was before it was changed, without its key.
    pub before: Option<Document>,
    /// A row of a virtual field, which is still to be saved. Such an entry is no row which was saved.
    pub virtual_row: Option<VirtualRow>,
    /// The request the call was made for is a call of code, which skips the hooks of the APIs or does not :
    /// what takes the row back is a call of code then, like every call made for such a request.
    pub of_code: Option<bool>,
}

/// A row of a virtual field which came with a row (`buildTransactionForVirtualField`) : it is saved into the table
/// of the field once that row is.
#[derive(Debug, Clone, PartialEq)]
pub struct VirtualRow {
    /// The place of the row it came with among the rows of the request : `0` for a request of one row.
    pub place: usize,
    /// The field, by its path in the row (`items`, `address.items`).
    pub field: String,
    /// What the schema says about the field : the table of its rows, and the columns they link by.
    pub property: Document,
    /// The row, as it was given.
    pub row: Bson,
    /// The id of the request the row it came with is saved by : that request saves it, once its own row is saved.
    /// A call the request makes on its way, for a row of another table, leaves it alone.
    pub request_id: String,
}

/// The rows a request saved and changed so far, in their order (`transactions`).
#[derive(Debug, Default)]
pub struct Transactions {
    list: Mutex<Vec<Transaction>>,
    /// A statement which writes was sent for the request, by any of its calls.
    wrote: AtomicBool,
}

impl Transactions {
    /// Adds what was done to a row.
    pub fn push(&self, transaction: Transaction) {
        self.list.lock().push(transaction);
    }

    /// Whether nothing was done so far.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.list.lock().is_empty()
    }

    /// What was done so far.
    #[must_use]
    pub fn all(&self) -> Vec<Transaction> {
        self.list.lock().clone()
    }

    /// Takes the rows of virtual fields the request `request_id` is to save out of the list, in their order. The
    /// ones of the other requests stay.
    #[must_use]
    pub fn take_virtual(&self, request_id: &str) -> Vec<VirtualRow> {
        let mut list = self.list.lock();
        let (taken, kept): (Vec<Transaction>, Vec<Transaction>) =
            std::mem::take(&mut *list).into_iter().partition(|transaction| {
                transaction.virtual_row.as_ref().is_some_and(|noted| noted.request_id == request_id)
            });
        *list = kept;
        taken.into_iter().filter_map(|transaction| transaction.virtual_row).collect()
    }

    /// Whether the request `request_id` noted rows of virtual fields which are still to be saved.
    #[must_use]
    pub fn has_virtual(&self, request_id: &str) -> bool {
        self.list
            .lock()
            .iter()
            .any(|transaction| transaction.virtual_row.as_ref().is_some_and(|noted| noted.request_id == request_id))
    }

    /// The fields of the rows of virtual fields the request `request_id` noted, each once, with what the schema says
    /// about them : the rows stay to be saved.
    #[must_use]
    pub fn virtual_fields(&self, request_id: &str) -> Vec<(String, Document)> {
        let mut fields: Vec<(String, Document)> = Vec::new();
        for noted in self.list.lock().iter().filter_map(|transaction| transaction.virtual_row.as_ref()) {
            if noted.request_id == request_id && !fields.iter().any(|(field, _)| *field == noted.field) {
                fields.push((noted.field.clone(), noted.property.clone()));
            }
        }
        fields
    }

    /// Notes that a statement which writes was sent.
    pub fn note_write(&self) {
        self.wrote.store(true, Ordering::Relaxed);
    }

    /// Whether a statement which writes was sent for the request.
    #[must_use]
    pub fn wrote(&self) -> bool {
        self.wrote.load(Ordering::Relaxed)
    }
}

/// The row each table got last on the way of one row of a master save (`previouslySavedDataMap`), by the
/// names of its instance, its database and itself.
#[derive(Debug, Default)]
pub struct SavedRows {
    /// The rows, with the primary key of their table when it has one.
    rows: Mutex<HashMap<String, (Bson, Option<String>)>>,
}

impl SavedRows {
    /// The name a table goes by here (`getIDCKeyForSavedDataMap`).
    #[must_use]
    pub fn key(instance: &str, database: &str, table: &str) -> String {
        format!("{instance}:{database}:{table}")
    }

    /// Notes the row a table got, and the primary key of the table : the column a row which refers to the table
    /// without naming a column takes the value of.
    pub fn set(&self, key: String, row: Bson, primary_key: Option<String>) {
        self.rows.lock().insert(key, (row, primary_key));
    }

    /// The row a table got last.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<Bson> {
        self.rows.lock().get(key).map(|(row, _)| row.clone())
    }

    /// The primary key of a table which got a row.
    #[must_use]
    pub fn primary_key(&self, key: &str) -> Option<String> {
        self.rows.lock().get(key).and_then(|(_, primary_key)| primary_key.clone())
    }

    /// Whether no table got a row so far.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.lock().is_empty()
    }
}

#[cfg(test)]
mod tests {
    use bson::{bson, doc};

    use super::*;

    /// What was done to the row `id`, or, with the id of a request, a row of a virtual field that request noted.
    fn transaction(id: i32, noted_by: Option<&str>) -> Transaction {
        Transaction {
            operation: Operation::Insert,
            params: doc! { "id": id },
            primary_key: "id".to_owned(),
            beside: Document::new(),
            headers: Document::new(),
            before: None,
            virtual_row: noted_by.map(|request_id| VirtualRow {
                place: usize::try_from(id).unwrap_or_default() % 2,
                field: if id == 5 { "notes".to_owned() } else { "lines".to_owned() },
                property: doc! { "table": "lines" },
                row: bson!({ "n": id }),
                request_id: request_id.to_owned(),
            }),
            of_code: None,
        }
    }

    #[test]
    fn rows_of_virtual_fields_are_taken_out_of_what_was_done_by_the_request_which_noted_them() {
        let transactions = Transactions::default();
        assert!(transactions.is_empty());
        // The order : a row saved, a row of a field of the order, a row saved, a row of a field of a customer the order
        // refers to (saved on the way of the order, by a call of its own), a row of a field of the order.
        for (id, noted_by) in [(1, None), (2, Some("order")), (3, None), (4, Some("customer")), (5, Some("order"))] {
            transactions.push(transaction(id, noted_by));
        }
        let ids =
            |list: &[Transaction]| list.iter().map(|done| done.params.get_i32("id").unwrap_or(0)).collect::<Vec<_>>();
        let numbers = |rows: &[VirtualRow]| rows.iter().map(|noted| noted.row.clone()).collect::<Vec<_>>();
        // What a request noted is seen without being taken : each field once, in the order of the rows.
        assert!(transactions.has_virtual("order") && transactions.has_virtual("customer"));
        assert!(!transactions.has_virtual("nobody"));
        let fields: Vec<String> = transactions.virtual_fields("order").into_iter().map(|(field, _)| field).collect();
        assert_eq!(fields, ["lines", "notes"]);
        assert_eq!(ids(&transactions.all()), [1, 2, 3, 4, 5]);
        // The call for the customer takes only its own row : the rows of the order wait for the order.
        assert_eq!(numbers(&transactions.take_virtual("customer")), [bson!({ "n": 4 })]);
        assert!(!transactions.has_virtual("customer"));
        assert_eq!(ids(&transactions.all()), [1, 2, 3, 5]);
        let of_order = transactions.take_virtual("order");
        assert_eq!(numbers(&of_order), [bson!({ "n": 2 }), bson!({ "n": 5 })]);
        // Each row says which row of the request it came with.
        assert_eq!(of_order.iter().map(|noted| noted.place).collect::<Vec<_>>(), [0, 1]);
        assert!(of_order.iter().all(|noted| noted.request_id == "order"));
        assert_eq!(ids(&transactions.all()), [1, 3]);
        assert!(transactions.take_virtual("order").is_empty());
        assert!(transactions.take_virtual("customer").is_empty());
        assert!(transactions.virtual_fields("order").is_empty());

        assert!(!transactions.wrote());
        transactions.note_write();
        assert!(transactions.wrote());
    }

    #[test]
    fn the_last_row_of_a_table_is_kept_by_its_names() {
        let saved = SavedRows::default();
        assert!(saved.is_empty());
        let key = SavedRows::key("mysql", "shop", "countries");
        assert_eq!(key, "mysql:shop:countries");
        saved.set(key.clone(), bson!({ "id": 1 }), None);
        saved.set(key.clone(), bson!({ "id": 2 }), Some("id".to_owned()));
        assert_eq!(saved.get(&key), Some(bson!({ "id": 2 })));
        assert_eq!(saved.primary_key(&key).as_deref(), Some("id"));
        assert_eq!(saved.get("mysql:shop:states"), None);
        assert_eq!(saved.primary_key("mysql:shop:states"), None);
        assert!(!saved.is_empty());
    }
}
