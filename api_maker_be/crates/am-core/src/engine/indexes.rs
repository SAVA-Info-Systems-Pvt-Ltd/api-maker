//! The indexes of tables : how one is asked for, in words every kind of database understands, what a database
//! is asked to make of it, and what a table has.
//!
//! An index is asked for as an object (`IIndexDefinition`) : where it goes, its fields with their orders, and
//! whether its values are unique. What a database is asked to make is an object too, the one the log of the
//! indexes keeps (`IIndexCreateLogs`) : its common part is made here, and each kind of database adds what it
//! calls an order and a kind of index ([`super::catalog::Catalog`]).

use am_value::js::value::{is_truthy, to_text, trim};
use bson::{Bson, Document};

use super::catalog::Catalog;
use super::index_condition::Condition;

/// The orders a field of an index can be asked in (`EIndexFieldOrder`).
pub const ORDERS: [&str; 4] = ["ASC", "DESC", "HASHED", "TEXT"];

/// What the names of the indexes API Maker names itself begin with.
const NAME_PREFIX: &str = "am_ix";

/// A field of an index, as it is asked for.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// The name, without white space around it.
    pub name: String,
    /// The order as it was written (`asc`), when one was.
    pub order: Option<String>,
    /// Rows without a value come first, for a database which can say so.
    pub nulls_first: bool,
}

impl Field {
    /// The order in capitals : `ASC` when none was written.
    #[must_use]
    pub fn order_in_capitals(&self) -> String {
        self.order.as_deref().unwrap_or("ASC").to_uppercase()
    }
}

/// An index as it is asked for (`IIndexDefinition`).
#[derive(Debug, Clone, PartialEq)]
pub struct Wanted {
    /// The name it was given, without white space around it. Empty : API Maker names it.
    pub name: String,
    /// Its fields, in their order.
    pub fields: Vec<Field>,
    /// Whether two rows can not have the same values in its fields.
    pub unique: bool,
    /// The kind of index (`type`), as its database calls it. Empty : the usual one.
    pub kind: String,
    /// How the index is kept (`method`), where a database lets one choose.
    pub method: String,
    /// The rows it holds (`where`), when it does not hold them all : a `find` ([`super::index_condition`]).
    pub condition: Option<Bson>,
}

impl Wanted {
    /// What a definition asks for.
    #[must_use]
    pub fn of(definition: &Document) -> Self {
        let text = |name: &str| -> String {
            let value = definition.get(name).filter(|value| is_truthy(value));
            value.map(|value| trim(&to_text(value)).to_owned()).unwrap_or_default()
        };
        Self {
            name: text("name"),
            fields: fields_of(definition),
            unique: definition.get("unique").is_some_and(is_truthy),
            kind: text("type"),
            method: text("method"),
            condition: condition_of(definition),
        }
    }
}

/// The condition of a definition (`where`), when it says one.
#[must_use]
pub fn condition_of(definition: &Document) -> Option<Bson> {
    definition.get("where").filter(|condition| !matches!(condition, Bson::Null | Bson::Undefined)).cloned()
}

/// What the index of a request holds of the rows ([`Wanted::condition`]).
///
/// # Errors
///
/// `400` for a condition an index can not hold.
pub fn condition_of_request(request: &Document) -> crate::error::Outcome<Option<Condition>> {
    let given = condition_of(request);
    given.map(|given| Condition::of(&given).map_err(crate::error::Thrown::bad_request)).transpose()
}

/// The fields of a definition (`fieldsOf`) : the ones with a name which is more than white space.
#[must_use]
pub fn fields_of(definition: &Document) -> Vec<Field> {
    let Some(Bson::Array(fields)) = definition.get("fields") else { return Vec::new() };
    let mut found = Vec::with_capacity(fields.len());
    for field in fields {
        let Bson::Document(field) = field else { continue };
        let Some(Bson::String(name)) = field.get("name") else { continue };
        let name = trim(name);
        if name.is_empty() {
            continue;
        }
        let order = field.get("order").filter(|order| is_truthy(order)).map(to_text);
        found.push(Field { name: name.to_owned(), order, nulls_first: field.get("nullsFirst").is_some_and(is_truthy) });
    }
    found
}

/// The table of a definition (`collectionOf`), which names it as `collection` or as `table`.
#[must_use]
pub fn table_of(definition: &Document) -> String {
    let named = ["collection", "table"].iter().find_map(|name| definition.get(*name).filter(|value| is_truthy(value)));
    named.map(|name| trim(&to_text(name)).to_owned()).unwrap_or_default()
}

/// Where an index goes (`IIndexTarget`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target<'a> {
    /// The instance.
    pub instance: &'a str,
    /// The database as the database server names it.
    pub database: &'a str,
    /// The table.
    pub table: &'a str,
    /// The account.
    pub user: &'a str,
}

/// What a database is asked to make of a definition (`toCreateRequest`) : the object the log of the indexes
/// keeps.
///
/// # Errors
///
/// What is wrong with the definition, in words for the caller.
pub fn request(catalog: &dyn Catalog, wanted: &Wanted, target: &Target<'_>) -> Result<Document, String> {
    if wanted.fields.is_empty() {
        return Err("An index needs at least one field.".to_owned());
    }
    if let Some(condition) = &wanted.condition {
        Condition::of(condition)?;
        if !wanted.unique && !catalog.keeps_part_of_the_rows() {
            return Err("This database keeps the condition (where) of a unique index only : an index which is not unique holds every row here.".to_owned());
        }
    }
    let name = match (&wanted.condition, wanted.name.is_empty()) {
        (_, false) => wanted.name.clone(),
        (None, _) => name_of(catalog.longest_index_name(), target.table, &wanted.fields, wanted.unique),
        // The same fields with another condition are another index.
        (Some(condition), _) => {
            let told = hash(&am_value::json::to_string(condition));
            let name =
                name_of(catalog.longest_index_name().saturating_sub(7), target.table, &wanted.fields, wanted.unique);
            format!("{name}_{}", &told[..6])
        }
    };
    let mut fields = Vec::with_capacity(wanted.fields.len());
    for field in &wanted.fields {
        let order = field.order_in_capitals();
        if !ORDERS.contains(&order.as_str()) {
            let written = field.order.as_deref().unwrap_or("undefined");
            return Err(format!("Order '{written}' of field '{}' is not one of {}.", field.name, ORDERS.join(", ")));
        }
        if !catalog.indexes_words() && (order == "HASHED" || order == "TEXT") {
            return Err(format!("Order '{order}' of field '{}' exists on MongoDB only.", field.name));
        }
        let mut out = Document::new();
        out.insert("fieldName", field.name.clone());
        catalog.index_field(&order, field.nulls_first, &mut out);
        fields.push(Bson::Document(out));
    }
    let mut request = Document::new();
    request.insert("name", name);
    request.insert("instanceName", target.instance);
    request.insert("databaseNameEnv", target.database);
    request.insert("collectionName", target.table);
    request.insert("user", target.user);
    request.insert("fields", Bson::Array(fields));
    if let Some(condition) = &wanted.condition {
        request.insert("where", condition.clone());
    }
    catalog.index_kind(wanted, &mut request)?;
    Ok(request)
}

/// The kind of index a definition names, when it is one of `known` : read in capitals, or in small letters for
/// a database which writes its kinds that way.
///
/// # Errors
///
/// When the definition names a kind which is none of them.
pub fn one_of(what: &str, written: &str, known: &[&'static str], in_capitals: bool) -> Result<&'static str, String> {
    let read = if in_capitals { written.to_uppercase() } else { written.to_lowercase() };
    known
        .iter()
        .find(|known| **known == read)
        .copied()
        .ok_or_else(|| format!("Index {what} '{written}' is not one of {}.", known.join(", ")))
}

/// The orders a field of an index of a SQL database is kept in.
pub const DIRECTIONS: [&str; 2] = ["ASC", "DESC"];

/// The word of SQL a request for an index names under `key` (the order of a field, the kind of the index, the
/// way it is kept), as the statement writes it : the one of `known` it is, in whatever case it was asked. `None`
/// when the request names none there. A request is what a caller sent, and a word of it stands in the statement
/// outside every quote : only a word there is may be written, where the Node.js backend writes what it was sent.
///
/// # Errors
///
/// `400` when the request names a word which is none of them.
pub fn word(
    request: &Document,
    key: &str,
    what: &str,
    known: &[&'static str],
) -> crate::error::Outcome<Option<&'static str>> {
    let Some(written) = request.get_str(key).ok().map(str::trim).filter(|written| !written.is_empty()) else {
        return Ok(None);
    };
    match known.iter().find(|known| known.eq_ignore_ascii_case(written)) {
        Some(known) => Ok(Some(*known)),
        None => Err(crate::error::Thrown::bad_request(format!(
            "Index {what} '{written}' is not one of {}.",
            known.join(", ")
        ))),
    }
}

/// FNV-1a over the UTF-16 units of a text, as eight hexadecimal digits.
#[must_use]
pub fn hash(text: &str) -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for unit in text.encode_utf16() {
        hash ^= u32::from(unit);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{hash:08x}")
}

/// A part of a name every database takes as it is : small letters, digits and `_`.
#[must_use]
pub fn safe_word(text: &str) -> String {
    let mut word = String::with_capacity(text.len());
    let mut gap = false;
    for character in text.to_lowercase().chars() {
        if character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_' {
            if gap {
                word.push('_');
                gap = false;
            }
            word.push(character);
        } else {
            gap = true;
        }
    }
    if gap {
        word.push('_');
    }
    word.trim_matches('_').to_owned()
}

/// Several `_` in a row as one, and none at the ends.
fn tidy(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        if character == '_' && out.ends_with('_') {
            continue;
        }
        out.push(character);
    }
    out.trim_matches('_').to_owned()
}

/// The name API Maker gives an index : `am_ix_<table>_<fields>_<hash>`, the same
/// for the same table and fields wherever it is made, and no longer than `longest`. The words are cut, the
/// hash never.
#[must_use]
pub fn name_of(longest: usize, table: &str, fields: &[Field], unique: bool) -> String {
    let last = |name: &str| -> String { name.rsplit('.').next().unwrap_or_default().to_owned() };
    let mut words = vec![safe_word(&last(table))];
    for field in fields {
        let of_name = last(&field.name);
        words.push(safe_word(if of_name.is_empty() { &field.name } else { &of_name }));
    }
    words.retain(|word| !word.is_empty());
    let ordered: Vec<String> =
        fields.iter().map(|field| format!("{}:{}", field.name, field.order.as_deref().unwrap_or("ASC"))).collect();
    let digest = hash(&format!("{table}|{}|{}", ordered.join(","), if unique { "u" } else { "" }));
    let digest = &digest[..6];
    let prefix = if unique { format!("{NAME_PREFIX}u") } else { NAME_PREFIX.to_owned() };
    // The two `_` around the middle.
    let room = longest.saturating_sub(prefix.len() + digest.len() + 2);
    let join = |per: usize| -> String {
        let cut: Vec<&str> = words.iter().map(|word| &word[..word.len().min(per)]).collect();
        tidy(&cut.join("_"))
    };
    let mut middle = join(usize::MAX);
    if middle.len() > room && !words.is_empty() {
        // Every word is cut evenly before the end is cut off, so that the fields can still be told.
        let mut per = (room / words.len()).saturating_sub(1).max(2);
        middle = join(per);
        while middle.len() > room && per > 1 {
            per -= 1;
            middle = join(per);
        }
        if middle.len() > room {
            middle = middle[..room].trim_end_matches('_').to_owned();
        }
    }
    if middle.is_empty() { format!("{prefix}_{digest}") } else { format!("{prefix}_{middle}_{digest}") }
}

/// An index a table has (`IIndexInfo`).
#[derive(Debug, Clone, PartialEq)]
pub struct Index {
    /// The name.
    pub name: String,
    /// Its fields in their order, each with its direction : `1`, `-1`, or a word (`hashed`, `text`).
    pub key: Document,
    /// Whether two rows can not have the same values in its fields.
    pub unique: bool,
    /// How the index is kept, where the database tells.
    pub method: Option<Bson>,
    /// The database does not use it : a build of PostgreSQL which did not block the writes of its table
    /// (`CREATE INDEX CONCURRENTLY`) and ended half way left it so. It is still there (and kept up to date) until it is
    /// removed, but it serves no query : it is no index which is there already, nor one which covers fields.
    pub invalid: bool,
    /// It holds a part of the rows only (`WHERE`, `partialFilterExpression`) : it serves the queries which ask for that part,
    /// and its values are unique there. It is no index of the whole table with the same fields.
    pub partial: bool,
}

impl Index {
    /// The index as an answer has it. One the database does not use says so (`invalid`).
    #[must_use]
    pub fn to_document(&self) -> Document {
        let mut info = Document::new();
        info.insert("name", self.name.clone());
        info.insert("key", self.key.clone());
        info.insert("unique", self.unique);
        if let Some(method) = self.method.as_ref().filter(|method| is_truthy(method)) {
            info.insert("method", method.clone());
        }
        if self.invalid {
            info.insert("invalid", true);
        }
        if self.partial {
            info.insert("partial", true);
        }
        info
    }

    /// Whether the index is the one which is asked for (`sameFields`) : the same fields, in the same order, in
    /// the same directions.
    #[must_use]
    pub fn has_fields(&self, fields: &[Field]) -> bool {
        self.key.len() == fields.len()
            && self.key.iter().zip(fields).all(|((name, direction), field)| {
                *name == field.name && same_direction(direction, &field.order_in_capitals())
            })
    }
}

fn same_direction(existing: &Bson, wanted: &str) -> bool {
    match existing {
        Bson::String(text) if text == "1" => wanted == "ASC",
        Bson::String(text) if text == "-1" => wanted == "DESC",
        // `hashed`, `text`
        Bson::String(text) => text.to_uppercase() == wanted,
        other => match am_value::js::value::as_number(other) {
            Some(1.0) => wanted == "ASC",
            Some(-1.0) => wanted == "DESC",
            // A key which does not say its direction.
            _ => wanted == "ASC",
        },
    }
}

/// A column, for the question whether a plain index can hold it (`IEligibilityField`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Column {
    /// The name.
    pub name: String,
    /// The type as the catalog of the database names it.
    pub db_type: String,
    /// Whether it is the primary key, or a part of it.
    pub primary_key: bool,
    /// Its declared length, `-1` for one without a limit.
    pub length: Option<f64>,
    /// PostgreSQL : the type of a `USER-DEFINED` column (`geometry`, an enum...).
    pub udt_name: Option<String>,
}

impl Column {
    /// The column a field of a table is ([`Catalog::fields`]).
    #[must_use]
    pub fn of_field(field: &Document) -> Option<Self> {
        let name = field.get("name").filter(|name| is_truthy(name)).map(to_text)?;
        let length = field
            .get_document("validations")
            .ok()
            .and_then(|validations| validations.get("maxLength"))
            .filter(|length| !am_value::js::value::is_nullish(length))
            .or_else(|| field.get("dbMaxLength"));
        Some(Self {
            name,
            db_type: field.get("originalDBType").filter(|kind| is_truthy(kind)).map(to_text).unwrap_or_default(),
            primary_key: field.get("isPrimaryKey").is_some_and(is_truthy),
            length: length.map(am_value::js::value::to_number),
            udt_name: field.get("udtName").filter(|name| is_truthy(name)).map(to_text),
        })
    }

    /// The length as a number (`Number(maxLength)`, `0` when it is none).
    #[must_use]
    pub fn length(&self) -> f64 {
        self.length.filter(|length| length.is_finite()).unwrap_or(0.0)
    }

    /// The type without what is written in brackets after it : `varchar` of `varchar(20)`.
    #[must_use]
    pub fn base_type(kind: &str) -> &str {
        kind.split('(').next().unwrap_or_default().trim()
    }
}

/// Why a plain index can not hold a column (`IndexFieldEligibility.main`), when it can not.
#[must_use]
pub fn unindexable(catalog: &dyn Catalog, column: &Column) -> Option<String> {
    if column.primary_key {
        return Some("the primary key : the database indexes it already".to_owned());
    }
    catalog.unindexable(column)
}

/// Indexes in the order JavaScript lists the keys of an object they are kept in by their names : the names
/// which are positions of a list first, in ascending order, then the others as they were found.
#[must_use]
pub fn in_key_order(mut found: Vec<Index>) -> Vec<Index> {
    use am_value::json::array_index;
    if found.iter().any(|index| array_index(&index.name).is_some()) {
        found.sort_by_key(|index| array_index(&index.name).map_or((1, 0), |position| (0, position)));
    }
    found
}

/// The indexes rows of a catalog describe, one row per field of an index : rows of one name are one index, in
/// the order the names were first found in. `direction` gives the direction of the field of a row, when the
/// row has one; `unique` and `method` are asked of the first row of an index.
pub fn grouped<'a>(
    rows: &'a [Bson],
    name: &str,
    column: impl Fn(&'a Bson) -> String,
    direction: impl Fn(&'a Bson) -> Option<i32>,
    unique: impl Fn(&'a Bson) -> bool,
    method: impl Fn(&'a Bson) -> Option<Bson>,
) -> Vec<Index> {
    let mut found: Vec<Index> = Vec::new();
    for row in rows {
        let of = to_text(&super::catalog::value(row, name));
        let place = found.iter().position(|index| index.name == of).unwrap_or_else(|| {
            found.push(Index {
                name: of.clone(),
                key: Document::new(),
                unique: unique(row),
                method: method(row),
                invalid: false,
                partial: false,
            });
            found.len() - 1
        });
        if let Some(direction) = direction(row) {
            found[place].key.insert(column(row), direction);
        }
    }
    for index in &mut found {
        index.key = am_value::js::object::in_js_order(std::mem::take(&mut index.key));
    }
    found
}

/// A length as JavaScript prints a number.
#[must_use]
pub fn printed(length: f64) -> String {
    am_value::js::number::number_to_string(length)
}

#[cfg(test)]
mod tests {
    use bson::{bson, doc};

    use super::*;

    fn field(name: &str, order: Option<&str>) -> Field {
        Field { name: name.to_owned(), order: order.map(str::to_owned), nulls_first: false }
    }

    #[test]
    fn the_hash_is_fnv_1a_over_the_units_of_the_text() {
        assert_eq!(hash(""), "811c9dc5");
        assert_eq!(hash("a"), "e40c292c");
        assert_eq!(hash("foobar"), "bf9cf968");
        // A character outside the first plane is two units.
        assert_eq!(hash("😀").len(), 8);
        assert_ne!(hash("😀"), hash("?"));
    }

    #[test]
    fn a_word_of_a_name_has_small_letters_digits_and_underscores_only() {
        assert_eq!(safe_word("Order Details"), "order_details");
        assert_eq!(safe_word("  --first.Name--  "), "first_name");
        assert_eq!(safe_word("zip_code"), "zip_code");
        assert_eq!(safe_word("__a__"), "a");
        assert_eq!(safe_word("ÉTÉ"), "t");
        assert_eq!(safe_word("***"), "");
        assert_eq!(safe_word(""), "");
    }

    #[test]
    fn an_index_is_named_after_its_table_and_fields() {
        // The names every server gives.
        assert_eq!(name_of(64, "orders", &[field("status", None)], false), "am_ix_orders_status_da4229");
        let name = name_of(64, "public.orders", &[field("customer.id", Some("DESC")), field("at", None)], true);
        assert!(name.starts_with("am_ixu_orders_id_at_"), "{name}");
        assert_eq!(name.len(), "am_ixu_orders_id_at_".len() + 6);
        // The order is part of the name as it was written.
        assert_ne!(
            name_of(64, "orders", &[field("status", Some("asc"))], false),
            name_of(64, "orders", &[field("status", Some("ASC"))], false)
        );
        assert_eq!(
            name_of(64, "orders", &[field("status", Some("ASC"))], false),
            name_of(64, "orders", &[field("status", None)], false)
        );
    }

    #[test]
    fn a_long_name_is_cut_to_what_the_database_takes() {
        let fields =
            [field("customer_reference_number", None), field("delivery_window_start", None), field("status", None)];
        for longest in [30, 63, 64, 128] {
            let name = name_of(longest, "customer_order_line_items", &fields, false);
            assert!(name.len() <= longest, "{name} : {} > {longest}", name.len());
            assert!(name.starts_with("am_ix_"), "{name}");
            assert!(!name.contains("__"), "{name}");
        }
        assert_eq!(name_of(128, "customer_order_line_items", &fields, false).len(), 93);
        // Words which leave nothing : the hash alone.
        let nameless = name_of(30, "***", &[field("***", None)], false);
        assert_eq!(nameless.len(), "am_ix_".len() + 6);
    }

    #[test]
    fn a_definition_is_read_with_its_fields() {
        let definition = doc! {
            "instance": "shop", "database": "inventory", "table": " orders ", "name": "  ix_one  ",
            "fields": [{ "name": " status " }, { "name": "at", "order": "desc", "nullsFirst": true }, { "name": "  " }, 5],
            "unique": true, "type": " btree ", "method": "",
        };
        let wanted = Wanted::of(&definition);
        assert_eq!(wanted.name, "ix_one");
        assert_eq!(wanted.kind, "btree");
        assert_eq!(wanted.method, "");
        assert!(wanted.unique);
        assert_eq!(
            wanted.fields,
            vec![
                Field { name: "status".to_owned(), order: None, nulls_first: false },
                Field { name: "at".to_owned(), order: Some("desc".to_owned()), nulls_first: true },
            ]
        );
        assert_eq!(wanted.fields[1].order_in_capitals(), "DESC");
        assert_eq!(table_of(&definition), "orders");
        assert_eq!(table_of(&doc! { "collection": "people", "table": "orders" }), "people");
        assert_eq!(table_of(&doc! { "collection": "", "table": "orders" }), "orders");
        assert_eq!(table_of(&doc! {}), "");
        assert!(Wanted::of(&doc! {}).fields.is_empty());
    }

    #[test]
    fn an_index_is_the_one_asked_for_when_its_fields_and_directions_are() {
        let index = Index {
            name: "ix".to_owned(),
            key: doc! { "a": 1, "b": -1 },
            unique: false,
            method: None,
            invalid: false,
            partial: false,
        };
        assert!(index.has_fields(&[field("a", None), field("b", Some("desc"))]));
        assert!(index.has_fields(&[field("a", Some("ASC")), field("b", Some("DESC"))]));
        assert!(!index.has_fields(&[field("a", None), field("b", None)]));
        assert!(!index.has_fields(&[field("b", Some("DESC")), field("a", None)]));
        assert!(!index.has_fields(&[field("a", None)]));
        let words = Index {
            name: "ix".to_owned(),
            key: doc! { "t": "text", "h": "hashed", "n": Bson::Null },
            unique: true,
            method: None,
            invalid: false,
            partial: false,
        };
        assert!(words.has_fields(&[field("t", Some("text")), field("h", Some("HASHED")), field("n", None)]));
        assert!(!words.has_fields(&[field("t", None), field("h", Some("HASHED")), field("n", None)]));
        let texts = Index {
            name: "ix".to_owned(),
            key: doc! { "a": "1", "b": "-1", "c": 1.0 },
            unique: false,
            method: None,
            invalid: false,
            partial: false,
        };
        assert!(texts.has_fields(&[field("a", None), field("b", Some("DESC")), field("c", None)]));

        assert_eq!(index.to_document(), doc! { "name": "ix", "key": { "a": 1, "b": -1 }, "unique": false });
        let kept = Index {
            name: "ix".to_owned(),
            key: doc! {},
            unique: true,
            method: Some(bson!("btree")),
            invalid: false,
            partial: false,
        };
        assert_eq!(kept.to_document(), doc! { "name": "ix", "key": {}, "unique": true, "method": "btree" });
        // One the database does not use says so.
        let broken = Index { invalid: true, ..kept };
        assert_eq!(
            broken.to_document(),
            doc! { "name": "ix", "key": {}, "unique": true, "method": "btree", "invalid": true }
        );
        // So does one of a part of the rows.
        let of_a_part = Index { partial: true, method: None, ..Index { invalid: false, ..broken } };
        assert_eq!(of_a_part.to_document(), doc! { "name": "ix", "key": {}, "unique": true, "partial": true });
    }

    #[test]
    fn a_column_is_read_from_the_field_of_its_table() {
        let column = Column::of_field(&doc! {
            "name": "code", "originalDBType": "varchar", "isPrimaryKey": true,
            "validations": { "required": true, "maxLength": 20 }, "dbMaxLength": 25,
        });
        assert_eq!(
            column,
            Some(Column {
                name: "code".to_owned(),
                db_type: "varchar".to_owned(),
                primary_key: true,
                length: Some(20.0),
                udt_name: None,
            })
        );
        let long = Column::of_field(&doc! { "name": "note", "originalDBType": "nvarchar", "dbMaxLength": -1 });
        assert_eq!(long.map(|column| column.length()), Some(-1.0));
        let plain = Column::of_field(&doc! { "name": "n", "originalDBType": "int" }).expect("a column");
        assert_eq!((plain.length, plain.length()), (None, 0.0));
        assert_eq!(Column::of_field(&doc! { "originalDBType": "int" }), None);
        assert_eq!(Column::base_type("varchar(20) "), "varchar");
        assert_eq!(Column::base_type("TIMESTAMP(6) WITH TIME ZONE"), "TIMESTAMP");
    }

    #[test]
    fn a_kind_is_one_of_the_known_ones_whatever_its_letters() {
        assert_eq!(one_of("type", "fulltext", &["FULLTEXT", "NORMAL"], true), Ok("FULLTEXT"));
        assert_eq!(one_of("type", "BTree", &["btree", "hash"], false), Ok("btree"));
        assert_eq!(
            one_of("method", "skip", &["BTREE", "HASH"], true),
            Err("Index method 'skip' is not one of BTREE, HASH.".to_owned())
        );
    }
}
