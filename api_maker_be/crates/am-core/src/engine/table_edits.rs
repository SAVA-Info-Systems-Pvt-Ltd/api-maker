//! A table walked through what a person changes in the designer of the panel, one change after the other, on a real
//! server of each kind asked in SQL (the tests `on_a_server_…` of each engine run it, with the catalog asked the way
//! the designer asks it).
//!
//! Each change starts from the table as the catalog gives it back, as the designer opens it, and is made the way the
//! panel makes it (a column renamed takes its indexes and its keys along, a column removed its parts of them). Its
//! statements ([`am_ddl::alter::table`]) run as the designer runs them, then the table is read back, and must be what
//! was asked : the design read back holds no error and makes no statement any more, the change is there, and the rows
//! stay. Every problem is kept, with the change and its script, and said at the end : one run shows them all.

use am_ddl::Kind;
use bson::{Bson, Document, doc};

use super::script::live::{read_back, sql};
use super::script::{Ran, RunOptions, Session, Statement, run_all};

/// What a step finds wrong with the table read back after it.
pub(super) type Wrong = Vec<String>;

/// The column of a design of a name, whatever its case.
pub(super) fn column<'a>(design: &'a Document, name: &str) -> Option<&'a Document> {
    item(design, "columns", name)
}

pub(super) fn column_mut<'a>(design: &'a mut Document, name: &str) -> Option<&'a mut Document> {
    item_mut(design, "columns", name)
}

/// The item of a list of a design (`columns`, `indexes`, `foreignKeys`, `checks`) of a name, whatever its case.
pub(super) fn item<'a>(design: &'a Document, list: &str, name: &str) -> Option<&'a Document> {
    design
        .get_array(list)
        .ok()?
        .iter()
        .filter_map(Bson::as_document)
        .find(|item| item.get_str("name").is_ok_and(|known| known.eq_ignore_ascii_case(name)))
}

pub(super) fn item_mut<'a>(design: &'a mut Document, list: &str, name: &str) -> Option<&'a mut Document> {
    design
        .get_array_mut(list)
        .ok()?
        .iter_mut()
        .filter_map(Bson::as_document_mut)
        .find(|item| item.get_str("name").is_ok_and(|known| known.eq_ignore_ascii_case(name)))
}

/// The names of the items of a list of a design.
pub(super) fn names(design: &Document, list: &str) -> Vec<String> {
    design
        .get_array(list)
        .map(|items| {
            items.iter().filter_map(|item| item.as_document()?.get_str("name").ok().map(str::to_owned)).collect()
        })
        .unwrap_or_default()
}

/// The names of the columns of an index of a design.
pub(super) fn index_columns(design: &Document, name: &str) -> Vec<String> {
    item(design, "indexes", name)
        .and_then(|index| index.get_array("columns").ok())
        .map(|parts| {
            parts.iter().filter_map(|part| part.as_document()?.get_str("name").ok().map(str::to_lowercase)).collect()
        })
        .unwrap_or_default()
}

/// The value of the default of a column, `None` without one.
fn default_value(design: &Document, name: &str) -> Option<String> {
    let default = column(design, name)?.get_document("default").ok()?;
    match default.get_str("kind").ok()? {
        "value" | "expression" => default.get_str("value").ok().map(str::to_owned),
        _ => None,
    }
}

/// Whether two values of a default say the same : `0.00` is `0`, `'n/a'` is `n/a`.
fn same_value(read: Option<&str>, wanted: &str) -> bool {
    let Some(read) = read else { return false };
    let bare = read.trim().trim_matches(['(', ')']).trim_matches('\'');
    match (bare.parse::<f64>(), wanted.parse::<f64>()) {
        (Ok(read), Ok(wanted)) => (read - wanted).abs() < f64::EPSILON,
        _ => bare.eq_ignore_ascii_case(wanted),
    }
}

/// A whole number of a column (`length`, `precision`, `scale`).
fn number(design: &Document, name: &str, key: &str) -> Option<i64> {
    column(design, name)?.get_i64(key).ok()
}

/// Whether a column is of the type (a name of the list of the kind, or one of its other names).
fn typed(kind: Kind, design: &Document, name: &str, wanted: &str) -> bool {
    let read = column(design, name).and_then(|column| column.get_str("type").ok()).unwrap_or_default();
    let listed = |name: &str| am_ddl::types::find(kind, name).map(|found| found.name);
    listed(read).is_some() && listed(read) == listed(wanted)
}

pub(super) fn flag(design: &Document, name: &str, key: &str) -> bool {
    column(design, name).and_then(|column| column.get_bool(key).ok()).unwrap_or(false)
}

pub(super) fn want(wrong: &mut Wrong, ok: bool, said: impl Into<String>) {
    if !ok {
        wrong.push(said.into());
    }
}

/// A column renamed the way the panel renames one : the indexes and the keys which name it follow.
pub(super) fn rename_column(design: &mut Document, from: &str, to: &str) {
    if let Some(column) = column_mut(design, from) {
        column.insert("name", to);
    }
    let table = design.get_str("name").unwrap_or_default().to_owned();
    for index in design.get_array_mut("indexes").map(|list| list.iter_mut()).into_iter().flatten() {
        let Some(index) = index.as_document_mut() else { continue };
        for part in index.get_array_mut("columns").map(|parts| parts.iter_mut()).into_iter().flatten() {
            if let Some(part) = part.as_document_mut()
                && part.get_str("name").is_ok_and(|name| name == from)
            {
                part.insert("name", to);
            }
        }
    }
    for key in design.get_array_mut("foreignKeys").map(|list| list.iter_mut()).into_iter().flatten() {
        let Some(key) = key.as_document_mut() else { continue };
        let itself = key.get_str("refTable").is_ok_and(|refers| refers == table);
        let lists: &[&str] = if itself { &["columns", "refColumns"] } else { &["columns"] };
        for list in lists {
            for name in key.get_array_mut(list).map(|names| names.iter_mut()).into_iter().flatten() {
                if name.as_str() == Some(from) {
                    *name = Bson::String(to.to_owned());
                }
            }
        }
    }
}

/// A column removed the way the panel removes one : its parts of indexes go, an index left empty goes, and so does a
/// key which names it.
pub(super) fn remove_column(design: &mut Document, name: &str) {
    if let Ok(columns) = design.get_array_mut("columns") {
        columns.retain(|column| column.as_document().and_then(|column| column.get_str("name").ok()) != Some(name));
    }
    if let Ok(indexes) = design.get_array_mut("indexes") {
        for index in indexes.iter_mut().filter_map(Bson::as_document_mut) {
            if let Ok(parts) = index.get_array_mut("columns") {
                parts.retain(|part| part.as_document().and_then(|part| part.get_str("name").ok()) != Some(name));
            }
        }
        indexes.retain(|index| {
            index.as_document().and_then(|index| index.get_array("columns").ok()).is_some_and(|parts| !parts.is_empty())
        });
    }
    if let Ok(keys) = design.get_array_mut("foreignKeys") {
        keys.retain(|key| {
            !key.as_document()
                .and_then(|key| key.get_array("columns").ok())
                .is_some_and(|columns| columns.iter().any(|column| column.as_str() == Some(name)))
        });
    }
}

pub(super) fn remove_item(design: &mut Document, list: &str, name: &str) {
    if let Ok(items) = design.get_array_mut(list) {
        items.retain(|item| {
            !item
                .as_document()
                .and_then(|item| item.get_str("name").ok())
                .is_some_and(|known| known.eq_ignore_ascii_case(name))
        });
    }
}

pub(super) fn push(design: &mut Document, list: &str, item: Document) {
    match design.get_array_mut(list) {
        Ok(items) => items.push(Bson::Document(item)),
        Err(_) => {
            design.insert(list, vec![item]);
        }
    }
}

fn insert_column(design: &mut Document, at: usize, column: Document) {
    if let Ok(columns) = design.get_array_mut("columns") {
        let at = at.min(columns.len());
        columns.insert(at, Bson::Document(column));
    }
}

/// The types of a kind the steps use.
struct Types {
    big: Document,
    int: Document,
    text: &'static str,
    decimal: &'static str,
    when: &'static str,
    now: &'static str,
}

impl Types {
    /// The types of MySQL and MariaDB, or of PostgreSQL : the walk runs on the kinds asked in SQL.
    fn of(kind: Kind) -> Self {
        if kind.is_mysql() {
            Self {
                big: doc! { "type": "BIGINT" },
                int: doc! { "type": "INT" },
                text: "VARCHAR",
                decimal: "DECIMAL",
                when: "DATETIME",
                now: "CURRENT_TIMESTAMP",
            }
        } else {
            Self {
                big: doc! { "type": "bigint" },
                int: doc! { "type": "integer" },
                text: "varchar",
                decimal: "numeric",
                when: "timestamptz",
                now: "now()",
            }
        }
    }

    /// A column of a type, with what it is besides.
    fn column(&self, base: &Document, more: Document) -> Document {
        let mut made = base.clone();
        made.extend(more);
        made
    }
}

/// A change a person makes, what has to run before it (rows given a value), and what the table read back after it
/// has to be.
struct Step<'a> {
    what: &'static str,
    /// Only for these kinds, else for all.
    only: &'a [Kind],
    before: Vec<String>,
    change: Box<dyn Fn(&mut Document) + 'a>,
    check: Box<dyn Fn(&Document) -> Wrong + 'a>,
}

impl<'a> Step<'a> {
    fn new(what: &'static str, change: impl Fn(&mut Document) + 'a, check: impl Fn(&Document) -> Wrong + 'a) -> Self {
        Self { what, only: &[], before: Vec::new(), change: Box::new(change), check: Box::new(check) }
    }

    fn only(mut self, kinds: &'a [Kind]) -> Self {
        self.only = kinds;
        self
    }

    fn before(mut self, statement: impl Into<String>) -> Self {
        self.before.push(statement.into());
        self
    }
}

/// The text of the first value of the first row of a statement, or what went wrong.
async fn first_value(session: &mut dyn Session, kind: Kind, statement: &str) -> Result<String, String> {
    let report =
        run_all(session, &sql(kind, statement), RunOptions::default()).await.map_err(|thrown| format!("{thrown:?}"))?;
    match report.ran.first() {
        Some(Ran::Done { answer, .. }) => Ok(answer
            .rows
            .first()
            .and_then(Bson::as_document)
            .and_then(|row| row.values().next())
            .map(am_value::js::value::to_text)
            .unwrap_or_default()),
        other => Err(format!("{other:?}")),
    }
}

/// The table of the steps, its parent and their rows, then every step : what went wrong, by step.
#[expect(clippy::too_many_lines, reason = "the steps are read one after the other, as a person makes them")]
pub(crate) async fn edits_every_part_of_a_table(
    session: &mut dyn Session,
    kind: Kind,
    database: &str,
    ask: &impl AsyncFn(String) -> Vec<Document>,
) {
    let n = |name: &str| name.to_owned();
    let t = Types::of(kind);
    let schema = kind.default_schema();
    let auto = doc! { "primaryKey": true, "autoIncrement": true, "nullable": false };
    let id = {
        let mut id = t.column(&t.big, auto);
        id.insert("name", n("id"));
        id
    };
    let mut teams = doc! {
        "name": n("teams"),
        "columns": [
            id.clone(),
            { "name": n("label"), "type": t.text, "length": 50, "nullable": false },
        ],
    };
    let mut items = doc! {
        "name": n("items"),
        "columns": [
            id,
            { "name": n("code"), "type": t.text, "length": 20, "nullable": false, "unique": true },
            { "name": n("title"), "type": t.text, "length": 100, "nullable": true },
            t.column(&t.int, doc! { "name": n("qty"), "nullable": false, "default": { "kind": "value", "value": "0" } }),
            { "name": n("price"), "type": t.decimal, "precision": 10, "scale": 2, "nullable": true },
            t.column(&t.big, doc! { "name": n("team_id"), "nullable": true }),
            { "name": n("created_at"), "type": t.when, "nullable": false, "default": { "kind": "expression", "value": t.now } },
        ],
        "indexes": [{ "name": n("ix_items_title"), "columns": [{ "name": n("title"), "order": "ASC" }] }],
        "checks": [{ "name": n("ck_items_qty"), "expression": format!("{} >= 0", n("qty")) }],
    };
    if let Some(schema) = schema {
        teams.insert("schema", schema);
        items.insert("schema", schema);
    }
    let separator = ";\n";
    let mut script = String::new();
    for design in [&teams, &items] {
        let made = am_ddl::table(kind, design);
        assert!(!am_ddl::has_errors(&made.issues), "{kind:?} : {:?}", made.issues);
        script.push_str(&made.script);
        script.push('\n');
    }
    let rows = [
        "INSERT INTO teams (label) VALUES ('red')",
        "INSERT INTO teams (label) VALUES ('blue')",
        "INSERT INTO items (code, title, qty, price, team_id) VALUES ('c1', 'one', 1, 1.5, 1)",
        "INSERT INTO items (code, title, qty, price, team_id) VALUES ('c2', NULL, 2, 2.25, 2)",
        "INSERT INTO items (code, title, qty, price, team_id) VALUES ('c3', 'three', 3, NULL, NULL)",
    ];
    script.push_str(&rows.join(separator));
    let report = run_all(session, &sql(kind, &script), RunOptions::default()).await.expect("a report");
    assert_eq!(report.first_error(), None, "{kind:?} : {script}");

    let mysql = &[Kind::MySql, Kind::MariaDb][..];
    let not_mysql = &[Kind::PostgreSql][..];
    let numbered = &[Kind::PostgreSql][..];
    let text = t.text;
    let steps: Vec<Step<'_>> = vec![
        Step::new(
            "columns are added : one at the end, one which can not be NULL with its default, one in the middle",
            |design| {
                push(design, "columns", doc! { "name": n("note"), "type": text, "length": 200, "nullable": true });
                push(
                    design,
                    "columns",
                    t.column(
                        &t.int,
                        doc! { "name": n("stage"), "nullable": false, "default": { "kind": "value", "value": "1" } },
                    ),
                );
                insert_column(design, 2, doc! { "name": n("sku"), "type": text, "length": 30, "nullable": true });
            },
            |now| {
                let mut wrong = Wrong::new();
                want(&mut wrong, flag(now, "note", "nullable"), "note can be NULL");
                want(&mut wrong, !flag(now, "stage", "nullable"), "stage can not be NULL");
                want(&mut wrong, same_value(default_value(now, "stage").as_deref(), "1"), "the default of stage is 1");
                want(&mut wrong, column(now, "sku").is_some(), "sku is there");
                if kind.is_mysql() {
                    let order: Vec<String> = names(now, "columns").iter().map(|name| name.to_lowercase()).collect();
                    want(
                        &mut wrong,
                        order.get(2).map(String::as_str) == Some("sku"),
                        format!("sku is the third column : {order:?}"),
                    );
                }
                wrong
            },
        ),
        Step::new(
            "a column is renamed, with the index which names it",
            |design| rename_column(design, &n("title"), &n("heading")),
            |now| {
                let mut wrong = Wrong::new();
                want(
                    &mut wrong,
                    column(now, "heading").is_some() && column(now, "title").is_none(),
                    "title is heading",
                );
                want(&mut wrong, index_columns(now, "ix_items_title") == ["heading"], "the index names heading");
                wrong
            },
        ),
        Step::new(
            "a column a check names is renamed",
            |design| rename_column(design, &n("qty"), &n("quantity")),
            |now| {
                let mut wrong = Wrong::new();
                want(&mut wrong, column(now, "quantity").is_some() && column(now, "qty").is_none(), "qty is quantity");
                let check = item(now, "checks", "ck_items_qty")
                    .and_then(|check| check.get_str("expression").ok())
                    .unwrap_or_default();
                want(
                    &mut wrong,
                    check.to_lowercase().contains("quantity"),
                    format!("the check names quantity : {check}"),
                );
                wrong
            },
        ),
        Step::new(
            "two columns swap their names",
            |design| {
                rename_column(design, &n("heading"), "swapping");
                rename_column(design, &n("sku"), &n("heading"));
                rename_column(design, "swapping", &n("sku"));
            },
            |now| {
                let mut wrong = Wrong::new();
                want(
                    &mut wrong,
                    number(now, "sku", "length") == Some(100),
                    format!("sku is the column of 100 : {:?}", column(now, "sku")),
                );
                want(
                    &mut wrong,
                    number(now, "heading", "length") == Some(30),
                    format!("heading is the column of 30 : {:?}", column(now, "heading")),
                );
                want(&mut wrong, index_columns(now, "ix_items_title") == ["sku"], "the index follows its column");
                wrong
            },
        ),
        Step::new(
            "they swap their names back",
            |design| {
                rename_column(design, &n("heading"), "swapping");
                rename_column(design, &n("sku"), &n("heading"));
                rename_column(design, "swapping", &n("sku"));
            },
            |now| {
                let mut wrong = Wrong::new();
                want(
                    &mut wrong,
                    number(now, "heading", "length") == Some(100) && number(now, "sku", "length") == Some(30),
                    "as they were",
                );
                want(&mut wrong, index_columns(now, "ix_items_title") == ["heading"], "the index follows its column");
                wrong
            },
        ),
        Step::new(
            "types change : a number wider, a text longer, a decimal more precise",
            |design| {
                if let Some(column) = column_mut(design, &n("quantity")) {
                    column.extend(t.big.clone());
                }
                if let Some(column) = column_mut(design, &n("heading")) {
                    column.insert("length", 200);
                }
                if let Some(column) = column_mut(design, &n("price")) {
                    column.insert("precision", 12);
                    column.insert("scale", 3);
                }
            },
            |now| {
                let mut wrong = Wrong::new();
                let big = t.big.get_str("type").unwrap_or_default();
                want(
                    &mut wrong,
                    typed(kind, now, "quantity", big),
                    format!("quantity is {big} : {:?}", column(now, "quantity")),
                );
                want(&mut wrong, number(now, "heading", "length") == Some(200), "heading is 200 long");
                want(
                    &mut wrong,
                    number(now, "price", "precision") == Some(12) && number(now, "price", "scale") == Some(3),
                    "price is (12, 3)",
                );
                wrong
            },
        ),
        Step::new(
            "a column which could be NULL can not be any more, one which could not can",
            |design| {
                if let Some(column) = column_mut(design, &n("note")) {
                    column.insert("nullable", false);
                }
                if let Some(column) = column_mut(design, &n("code")) {
                    column.insert("nullable", true);
                }
            },
            |now| {
                let mut wrong = Wrong::new();
                want(&mut wrong, !flag(now, "note", "nullable"), "note can not be NULL");
                want(&mut wrong, flag(now, "code", "nullable"), "code can be NULL");
                want(&mut wrong, flag(now, "code", "unique"), "code is still unique");
                wrong
            },
        )
        .before("UPDATE items SET note = 'none' WHERE note IS NULL"),
        Step::new(
            "defaults : one changed, one removed, one added",
            |design| {
                if let Some(column) = column_mut(design, &n("stage")) {
                    column.insert("default", doc! { "kind": "value", "value": "2" });
                }
                if let Some(column) = column_mut(design, &n("quantity")) {
                    column.insert("default", doc! { "kind": "none" });
                }
                if let Some(column) = column_mut(design, &n("note")) {
                    column.insert("default", doc! { "kind": "value", "value": "n/a" });
                }
            },
            |now| {
                let mut wrong = Wrong::new();
                want(
                    &mut wrong,
                    same_value(default_value(now, "stage").as_deref(), "2"),
                    format!("the default of stage is 2 : {:?}", default_value(now, "stage")),
                );
                want(
                    &mut wrong,
                    default_value(now, "quantity").is_none(),
                    format!("quantity has no default : {:?}", default_value(now, "quantity")),
                );
                want(
                    &mut wrong,
                    same_value(default_value(now, "note").as_deref(), "n/a"),
                    format!("the default of note is n/a : {:?}", default_value(now, "note")),
                );
                wrong
            },
        ),
        Step::new(
            "indexes : one renamed, one added on two columns",
            |design| {
                if let Some(index) = item_mut(design, "indexes", &n("ix_items_title")) {
                    index.insert("name", n("ix_items_heading"));
                }
                push(
                    design,
                    "indexes",
                    doc! { "name": n("ix_items_team_stage"), "columns": [{ "name": n("team_id"), "order": "ASC" }, { "name": n("stage"), "order": "DESC" }] },
                );
            },
            |now| {
                let mut wrong = Wrong::new();
                let found = names(now, "indexes");
                want(
                    &mut wrong,
                    item(now, "indexes", "ix_items_heading").is_some()
                        && item(now, "indexes", "ix_items_title").is_none(),
                    format!("ix_items_title is ix_items_heading : {found:?}"),
                );
                want(
                    &mut wrong,
                    index_columns(now, "ix_items_team_stage") == ["team_id", "stage"],
                    format!("ix_items_team_stage : {found:?}"),
                );
                wrong
            },
        ),
        Step::new(
            "an index changes its columns and becomes unique, another is removed",
            |design| {
                if let Some(index) = item_mut(design, "indexes", &n("ix_items_heading")) {
                    index.insert(
                        "columns",
                        vec![doc! { "name": n("heading"), "order": "ASC" }, doc! { "name": n("sku"), "order": "ASC" }],
                    );
                    index.insert("unique", true);
                }
                remove_item(design, "indexes", &n("ix_items_team_stage"));
            },
            |now| {
                let mut wrong = Wrong::new();
                let found = names(now, "indexes");
                want(
                    &mut wrong,
                    index_columns(now, "ix_items_heading") == ["heading", "sku"],
                    format!("ix_items_heading is (heading, sku) : {found:?}"),
                );
                let unique = item(now, "indexes", "ix_items_heading").and_then(|index| index.get_bool("unique").ok());
                want(&mut wrong, unique == Some(true), "ix_items_heading is unique");
                want(
                    &mut wrong,
                    item(now, "indexes", "ix_items_team_stage").is_none(),
                    format!("ix_items_team_stage is gone : {found:?}"),
                );
                wrong
            },
        ),
        Step::new(
            "a column becomes unique, another is no more",
            |design| {
                if let Some(column) = column_mut(design, &n("sku")) {
                    column.insert("unique", true);
                }
                if let Some(column) = column_mut(design, &n("code")) {
                    column.insert("unique", false);
                }
            },
            |now| {
                let mut wrong = Wrong::new();
                want(&mut wrong, flag(now, "sku", "unique"), "sku is unique");
                want(&mut wrong, !flag(now, "code", "unique"), "code is no more unique");
                wrong
            },
        )
        // The rows get their values first.
        .before("UPDATE items SET sku = code"),
        Step::new(
            "a foreign key is added",
            |design| {
                push(
                    design,
                    "foreignKeys",
                    doc! { "name": n("fk_items_team"), "columns": [n("team_id")], "refTable": n("teams"), "refColumns": [n("id")], "onDelete": "SET NULL", "onUpdate": "NO ACTION" },
                );
            },
            |now| {
                let mut wrong = Wrong::new();
                let key = item(now, "foreignKeys", "fk_items_team");
                want(
                    &mut wrong,
                    key.is_some_and(|key| key.get_str("onDelete").ok() == Some("SET NULL")),
                    format!("fk_items_team sets NULL : {key:?}"),
                );
                wrong
            },
        ),
        Step::new(
            "the foreign key changes its action",
            |design| {
                if let Some(key) = item_mut(design, "foreignKeys", &n("fk_items_team")) {
                    key.insert("onDelete", "CASCADE");
                }
            },
            |now| {
                let mut wrong = Wrong::new();
                let key = item(now, "foreignKeys", "fk_items_team");
                want(
                    &mut wrong,
                    key.is_some_and(|key| key.get_str("onDelete").ok() == Some("CASCADE")),
                    format!("fk_items_team cascades : {key:?}"),
                );
                wrong
            },
        ),
        Step::new(
            "the foreign key is renamed",
            |design| {
                if let Some(key) = item_mut(design, "foreignKeys", &n("fk_items_team")) {
                    key.insert("name", n("fk_items_teams"));
                }
            },
            |now| {
                let mut wrong = Wrong::new();
                let found = names(now, "foreignKeys");
                want(
                    &mut wrong,
                    item(now, "foreignKeys", "fk_items_teams").is_some()
                        && item(now, "foreignKeys", "fk_items_team").is_none(),
                    format!("the key is fk_items_teams : {found:?}"),
                );
                wrong
            },
        ),
        Step::new(
            "the foreign key is removed",
            |design| {
                design.insert("foreignKeys", Vec::<Document>::new());
            },
            |now| {
                let mut wrong = Wrong::new();
                want(
                    &mut wrong,
                    names(now, "foreignKeys").is_empty(),
                    format!("no key : {:?}", names(now, "foreignKeys")),
                );
                wrong
            },
        ),
        Step::new(
            "checks : one added, one changed",
            |design| {
                push(
                    design,
                    "checks",
                    doc! { "name": n("ck_items_stage"), "expression": format!("{} BETWEEN 0 AND 100", n("stage")) },
                );
                if let Some(check) = item_mut(design, "checks", &n("ck_items_qty")) {
                    check.insert("expression", format!("{0} >= 0 AND {0} < 1000000", n("quantity")));
                }
            },
            |now| {
                let mut wrong = Wrong::new();
                want(
                    &mut wrong,
                    item(now, "checks", "ck_items_stage").is_some(),
                    format!("ck_items_stage is there : {:?}", names(now, "checks")),
                );
                let check = item(now, "checks", "ck_items_qty")
                    .and_then(|check| check.get_str("expression").ok())
                    .unwrap_or_default();
                want(&mut wrong, check.contains("1000000"), format!("ck_items_qty is the new one : {check}"));
                wrong
            },
        ),
        Step::new(
            "a check is renamed, another is removed",
            |design| {
                if let Some(check) = item_mut(design, "checks", &n("ck_items_stage")) {
                    check.insert("name", n("ck_items_stages"));
                }
                remove_item(design, "checks", &n("ck_items_qty"));
            },
            |now| {
                let mut wrong = Wrong::new();
                let found = names(now, "checks");
                want(
                    &mut wrong,
                    item(now, "checks", "ck_items_stages").is_some() && item(now, "checks", "ck_items_stage").is_none(),
                    format!("the check is ck_items_stages : {found:?}"),
                );
                want(
                    &mut wrong,
                    item(now, "checks", "ck_items_qty").is_none(),
                    format!("ck_items_qty is gone : {found:?}"),
                );
                wrong
            },
        ),
        Step::new(
            "comments : of the table and of a column, added",
            |design| {
                design.insert("comment", "Stock items");
                if let Some(column) = column_mut(design, &n("note")) {
                    column.insert("comment", "Free text");
                }
            },
            |now| {
                let mut wrong = Wrong::new();
                want(&mut wrong, now.get_str("comment").ok() == Some("Stock items"), "the comment of the table");
                let comment = column(now, "note").and_then(|column| column.get_str("comment").ok());
                want(&mut wrong, comment == Some("Free text"), format!("the comment of note : {comment:?}"));
                wrong
            },
        ),
        Step::new(
            "comments : of the table changed, of a column removed",
            |design| {
                design.insert("comment", "Items");
                if let Some(column) = column_mut(design, &n("note")) {
                    column.remove("comment");
                }
            },
            |now| {
                let mut wrong = Wrong::new();
                want(&mut wrong, now.get_str("comment").ok() == Some("Items"), "the comment of the table is Items");
                let comment = column(now, "note").and_then(|column| column.get_str("comment").ok());
                want(&mut wrong, comment.is_none(), format!("note has no comment : {comment:?}"));
                wrong
            },
        ),
        Step::new(
            "a computed column is added",
            |design| {
                let total = doc! { "name": n("total"), "computed": { "expression": format!("{} * {}", n("quantity"), n("price")), "stored": true }, "type": t.decimal, "precision": 24, "scale": 3 };
                push(design, "columns", total);
            },
            |now| {
                let mut wrong = Wrong::new();
                let computed = column(now, "total").and_then(|column| column.get_document("computed").ok());
                want(&mut wrong, computed.is_some(), format!("total is computed : {:?}", column(now, "total")));
                wrong
            },
        ),
        Step::new(
            "the computed column computes something else",
            |design| {
                if let Some(column) = column_mut(design, &n("total")) {
                    column.insert(
                        "computed",
                        doc! { "expression": format!("{} * {} * 2", n("quantity"), n("price")), "stored": true },
                    );
                }
            },
            |now| {
                let mut wrong = Wrong::new();
                let expression = column(now, "total")
                    .and_then(|column| column.get_document("computed").ok())
                    .and_then(|computed| computed.get_str("expression").ok())
                    .unwrap_or_default();
                want(&mut wrong, expression.contains('2'), format!("total is computed anew : {expression}"));
                wrong
            },
        ),
        Step::new(
            "a column the computed column reads changes its type",
            |design| {
                if let Some(column) = column_mut(design, &n("price")) {
                    column.insert("precision", 14);
                }
            },
            |now| {
                let mut wrong = Wrong::new();
                want(&mut wrong, number(now, "price", "precision") == Some(14), "price has 14 digits");
                want(
                    &mut wrong,
                    column(now, "total").and_then(|column| column.get_document("computed").ok()).is_some(),
                    "total is still computed",
                );
                wrong
            },
        ),
        Step::new(
            "a column a computed column reads is renamed",
            |design| rename_column(design, &n("price"), &n("unit_price")),
            |now| {
                let mut wrong = Wrong::new();
                want(&mut wrong, column(now, "unit_price").is_some(), "price is unit_price");
                let expression = column(now, "total")
                    .and_then(|column| column.get_document("computed").ok())
                    .and_then(|computed| computed.get_str("expression").ok())
                    .unwrap_or_default();
                want(
                    &mut wrong,
                    expression.to_lowercase().contains("unit_price"),
                    format!("total reads unit_price : {expression}"),
                );
                wrong
            },
        ),
        Step::new(
            "the computed column is removed, and a column too",
            |design| {
                remove_column(design, &n("total"));
                remove_column(design, &n("note"));
            },
            |now| {
                let mut wrong = Wrong::new();
                want(
                    &mut wrong,
                    column(now, "total").is_none() && column(now, "note").is_none(),
                    format!("total and note are gone : {:?}", names(now, "columns")),
                );
                wrong
            },
        ),
        Step::new(
            "the columns change their order",
            |design| {
                if let Ok(columns) = design.get_array_mut("columns") {
                    let at = columns.iter().position(|column| {
                        column.as_document().and_then(|column| column.get_str("name").ok()) == Some("sku")
                    });
                    if let Some(at) = at {
                        let sku = columns.remove(at);
                        columns.insert(1, sku);
                    }
                }
            },
            |now| {
                let mut wrong = Wrong::new();
                let order: Vec<String> = names(now, "columns").iter().map(|name| name.to_lowercase()).collect();
                want(
                    &mut wrong,
                    order.get(1).map(String::as_str) == Some("sku"),
                    format!("sku is the second column : {order:?}"),
                );
                wrong
            },
        )
        .only(mysql),
        Step::new(
            "the primary key is renamed",
            |design| {
                design.insert("primaryKeyName", n("pk_items_id"));
            },
            |now| {
                let mut wrong = Wrong::new();
                let name = now.get_str("primaryKeyName").unwrap_or_default();
                want(
                    &mut wrong,
                    name.eq_ignore_ascii_case("pk_items_id"),
                    format!("the primary key is pk_items_id : {name}"),
                );
                wrong
            },
        )
        .only(not_mysql),
        Step::new(
            "the database numbers by 2",
            |design| {
                if let Some(column) = column_mut(design, &n("id")) {
                    let mut identity = column.get_document("identity").cloned().unwrap_or_default();
                    identity.insert("increment", 2_i64);
                    column.insert("identity", identity);
                }
            },
            |now| {
                let mut wrong = Wrong::new();
                let identity = column(now, "id").and_then(|column| column.get_document("identity").ok());
                want(
                    &mut wrong,
                    identity.and_then(|identity| identity.get_i64("increment").ok()) == Some(2),
                    format!("id goes by 2 : {identity:?}"),
                );
                wrong
            },
        )
        .only(numbered),
        Step::new(
            "the table is renamed",
            |design| {
                design.insert("name", n("stock"));
            },
            |now| {
                let mut wrong = Wrong::new();
                want(
                    &mut wrong,
                    now.get_str("name").is_ok_and(|name| name.eq_ignore_ascii_case("stock")),
                    "the table is stock",
                );
                wrong
            },
        ),
    ];

    let mut problems: Vec<String> = Vec::new();
    let mut now = read_back(kind, database, &n("items"), ask).await.design;
    let options = RunOptions { stop_on_error: true, atomic: kind.transactional_ddl() };
    for step in &steps {
        if !step.only.is_empty() && !step.only.contains(&kind) {
            continue;
        }
        let what = step.what;
        let table = now.get_str("name").unwrap_or_default().to_owned();
        for statement in &step.before {
            let report = run_all(session, &sql(kind, statement), RunOptions::default()).await.expect("a report");
            if let Some(error) = report.first_error() {
                problems.push(format!("{what} : before it, {statement} : {error}"));
            }
        }
        let mut new = now.clone();
        (step.change)(&mut new);
        let altered = am_ddl::alter::table(kind, &now, &new, database);
        let errors: Vec<&am_ddl::Issue> = altered.generated.issues.iter().filter(|issue| issue.is_error()).collect();
        if !errors.is_empty() {
            problems.push(format!("{what} : the design is refused : {errors:?}"));
            continue;
        }
        if altered.generated.statements.is_empty() {
            problems.push(format!("{what} : no statement"));
            continue;
        }
        let statements: Vec<Statement> = altered.generated.statements.iter().cloned().map(Statement::Sql).collect();
        let report = run_all(session, &statements, options).await.expect("a report");
        if let Some(error) = report.first_error() {
            problems.push(format!(
                "{what} : {}\n{}",
                error.get_str("message").unwrap_or_default(),
                altered.generated.script
            ));
            // The next step starts from the table as it is.
            let read = read_back(kind, database, &table, ask).await;
            if read.found {
                now = read.design;
            } else {
                let renamed = new.get_str("name").unwrap_or_default().to_owned();
                now = read_back(kind, database, &renamed, ask).await.design;
            }
            continue;
        }
        let renamed = new.get_str("name").unwrap_or_default().to_owned();
        let read = read_back(kind, database, &renamed, ask).await;
        if !read.found {
            problems.push(format!("{what} : the table {renamed} is not there\n{}", altered.generated.script));
            now = read_back(kind, database, &table, ask).await.design;
            continue;
        }
        now = read.design;
        let (designed, mut issues) = am_ddl::design::read(kind, &now);
        issues.extend(am_ddl::design::check(kind, &designed));
        if am_ddl::has_errors(&issues) {
            problems.push(format!("{what} : the table read back has errors : {issues:?}\n{now}"));
        }
        let again = am_ddl::alter::table(kind, &now, &now, database);
        if !again.generated.statements.is_empty() || am_ddl::has_errors(&again.generated.issues) {
            problems.push(format!(
                "{what} : the table read back is not its own design : {:?} {:?}\n{now}",
                again.generated.statements, again.generated.issues
            ));
        }
        for wrong in (step.check)(&now) {
            problems.push(format!("{what} : {wrong}\n{}", altered.generated.script));
        }
        let counted = format!("SELECT COUNT(*) AS n FROM {}", am_ddl::names::quote(kind, &renamed));
        match first_value(session, kind, &counted).await {
            Ok(count) if count == "3" => {}
            other => problems.push(format!("{what} : the rows stay : {other:?}")),
        }
    }
    // The rows kept their values through the renames and the new types.
    let values = format!(
        "SELECT {} FROM {} WHERE code = 'c1'",
        am_ddl::names::quote(kind, &n("heading")),
        am_ddl::names::quote(kind, now.get_str("name").unwrap_or_default())
    );
    match first_value(session, kind, &values).await {
        Ok(heading) if heading == "one" => {}
        other => problems.push(format!("the rows keep their values : {other:?}")),
    }

    // The table another refers to : its column and its name change, the key of the other follows; a change no database
    // makes while the key is there is refused, before anything runs.
    let child = now.get_str("name").unwrap_or_default().to_owned();
    let mut keyed = now.clone();
    push(
        &mut keyed,
        "foreignKeys",
        doc! { "name": n("fk_stock_team"), "columns": [n("team_id")], "refTable": n("teams"), "refColumns": [n("id")], "onDelete": "NO ACTION", "onUpdate": "NO ACTION" },
    );
    let parent = n("crews");
    match run_design(session, kind, database, ask, &now, &keyed).await {
        Ok(_) => {
            parent_steps(session, kind, database, ask, &child, &mut problems).await;
        }
        Err(problem) => problems.push(format!("a key to the other table is added : {problem}")),
    }

    let table = now.get_str("name").unwrap_or_default().to_owned();
    for gone in [table, n("teams"), parent] {
        if !read_back(kind, database, &gone, ask).await.found {
            continue;
        }
        let made = am_ddl::alter::drop_table(kind, schema, &gone, false, false);
        let statements: Vec<Statement> = made.statements.into_iter().map(Statement::Sql).collect();
        let report = run_all(session, &statements, RunOptions::default()).await.expect("a report");
        if let Some(error) = report.first_error() {
            problems.push(format!("the table {gone} is removed : {error}"));
        }
    }
    assert!(problems.is_empty(), "{kind:?} : {} problems :\n\n{}", problems.len(), problems.join("\n\n"));
}

/// What PostgreSQL 18 adds, on a server of that version or later (nothing on an older one) : a computed column which is
/// not stored (`VIRTUAL`) opens as one, stays one when its expression or a column it reads changes, and a check and a
/// foreign key which are not enforced (`NOT ENFORCED`) stay out of the design, said in its notes, as they are.
pub(crate) async fn opens_what_postgresql_18_adds(
    session: &mut dyn Session,
    database: &str,
    ask: &impl AsyncFn(String) -> Vec<Document>,
) {
    let kind = Kind::PostgreSql;
    let version = first_value(session, kind, "SELECT current_setting('server_version_num') AS v").await;
    if version.ok().and_then(|version| version.parse::<u32>().ok()).is_none_or(|version| version < 180_000) {
        return;
    }
    let made = "CREATE TABLE pg18_things (id integer PRIMARY KEY, qty integer, price numeric(10,2), \
                total numeric GENERATED ALWAYS AS (qty * price) VIRTUAL, parent integer, \
                CONSTRAINT ck_pg18_soft CHECK (qty > 0) NOT ENFORCED, \
                CONSTRAINT fk_pg18_soft FOREIGN KEY (parent) REFERENCES pg18_things (id) NOT ENFORCED)";
    let report = run_all(session, &sql(kind, made), RunOptions::default()).await.expect("a report");
    assert_eq!(report.first_error(), None, "{made}");
    let opened = async || {
        let read = read_back(kind, database, "pg18_things", ask).await;
        assert!(read.found);
        let same = am_ddl::alter::table(kind, &read.design, &read.design, database);
        assert!(!am_ddl::has_errors(&same.generated.issues), "{:?}\n{}", same.generated.issues, read.design);
        assert!(same.generated.statements.is_empty(), "{:?}", same.generated.statements);
        read
    };
    let read = opened().await;
    let total = column(&read.design, "total").and_then(|total| total.get_document("computed").ok()).cloned();
    assert_eq!(total.as_ref().and_then(|total| total.get_bool("stored").ok()), Some(false), "{}", read.design);
    assert!(
        names(&read.design, "checks").is_empty() && names(&read.design, "foreignKeys").is_empty(),
        "{}",
        read.design
    );
    let notes = read.notes.join("\n");
    assert!(notes.contains("ck_pg18_soft") && notes.contains("fk_pg18_soft"), "{notes}");

    for (what, change) in [
        ("the expression changes", doc! { "computed": { "expression": "qty * price * 2", "stored": false } }),
        ("a column it reads changes its type", doc! {}),
    ] {
        let now = opened().await.design;
        let mut new = now.clone();
        if change.is_empty() {
            if let Some(price) = column_mut(&mut new, "price") {
                price.insert("precision", 12);
            }
        } else if let Some(total) = column_mut(&mut new, "total") {
            total.extend(change);
        }
        let altered = am_ddl::alter::table(kind, &now, &new, database);
        assert!(!am_ddl::has_errors(&altered.generated.issues), "{what} : {:?}", altered.generated.issues);
        let statements: Vec<Statement> = altered.generated.statements.iter().cloned().map(Statement::Sql).collect();
        let options = RunOptions { stop_on_error: true, atomic: true };
        let report = run_all(session, &statements, options).await.expect("a report");
        assert_eq!(report.first_error(), None, "{what} :\n{}", altered.generated.script);
        let read = opened().await;
        let total = column(&read.design, "total").and_then(|total| total.get_document("computed").ok()).cloned();
        assert_eq!(total.and_then(|total| total.get_bool("stored").ok()), Some(false), "{what} : {}", read.design);
    }
    let report = run_all(session, &sql(kind, "DROP TABLE pg18_things"), RunOptions::default()).await.expect("a report");
    assert_eq!(report.first_error(), None);
}

/// Runs the statements which change a table from `old` into `new` as the designer runs them, and gives the table
/// read back, or what went wrong.
async fn run_design(
    session: &mut dyn Session,
    kind: Kind,
    database: &str,
    ask: &impl AsyncFn(String) -> Vec<Document>,
    old: &Document,
    new: &Document,
) -> Result<Document, String> {
    let altered = am_ddl::alter::table(kind, old, new, database);
    if am_ddl::has_errors(&altered.generated.issues) || altered.generated.statements.is_empty() {
        return Err(format!("{:?} {:?}", altered.generated.issues, altered.generated.statements));
    }
    let statements: Vec<Statement> = altered.generated.statements.iter().cloned().map(Statement::Sql).collect();
    let options = RunOptions { stop_on_error: true, atomic: kind.transactional_ddl() };
    let report = run_all(session, &statements, options).await.map_err(|thrown| format!("{thrown:?}"))?;
    if let Some(error) = report.first_error() {
        return Err(format!("{}\n{}", error.get_str("message").unwrap_or_default(), altered.generated.script));
    }
    let name = new.get_str("name").unwrap_or_default();
    let read = read_back(kind, database, name, ask).await;
    if !read.found {
        return Err(format!("the table {name} is not there"));
    }
    Ok(read.design)
}

/// The steps of the table `teams`, which the table `child` refers to by its key `fk_stock_team`.
async fn parent_steps(
    session: &mut dyn Session,
    kind: Kind,
    database: &str,
    ask: &impl AsyncFn(String) -> Vec<Document>,
    child: &str,
    problems: &mut Vec<String>,
) {
    let n = |name: &str| name.to_owned();
    let key_of_child = async || {
        let read = read_back(kind, database, child, ask).await;
        item(&read.design, "foreignKeys", &n("fk_stock_team")).cloned().unwrap_or_default()
    };
    let read = read_back(kind, database, &n("teams"), ask).await;
    let mut teams = read.design;
    let referred = column(&teams, "id").and_then(|id| id.get_array("referredBy").ok()).map(Vec::len);
    if referred != Some(1) || !read.notes.iter().any(|note| note.to_lowercase().contains("fk_stock_team")) {
        problems.push(format!("the table another refers to says so : {referred:?} {:?}", read.notes));
    }
    // What no database does while the key is there : the design is refused, nothing runs.
    let mut removed = teams.clone();
    remove_column(&mut removed, &n("id"));
    let refused = am_ddl::alter::table(kind, &teams, &removed, database);
    if !refused.generated.issues.iter().any(|issue| issue.is_error() && issue.path == "columns") {
        problems.push(format!("a column another table refers to is not removed : {:?}", refused.generated.issues));
    }
    let mut retyped = teams.clone();
    if let Some(id) = column_mut(&mut retyped, &n("id")) {
        id.extend(Types::of(kind).int);
    }
    let retyping = am_ddl::alter::table(kind, &teams, &retyped, database);
    let said = retyping
        .generated
        .issues
        .iter()
        .find(|issue| issue.path == "columns[0].type" && issue.message.contains("referred to"))
        .map(|issue| issue.level);
    let wanted = match kind {
        Kind::MariaDb => Some(am_ddl::Level::Error),
        Kind::MySql => Some(am_ddl::Level::Warning),
        _ => None,
    };
    if said != wanted {
        problems.push(format!(
            "the type of a column another table refers to : {said:?}, not {wanted:?} : {:?}",
            retyping.generated.issues
        ));
    }

    let mut renamed = teams.clone();
    rename_column(&mut renamed, &n("id"), &n("team_no"));
    match run_design(session, kind, database, ask, &teams, &renamed).await {
        Ok(now) => {
            teams = now;
            let key = key_of_child().await;
            let refers: Vec<String> = key
                .get_array("refColumns")
                .map(|columns| columns.iter().map(am_value::js::value::to_text).collect())
                .unwrap_or_default();
            if !refers.iter().any(|name| name.eq_ignore_ascii_case("team_no")) {
                problems.push(format!("a column another table refers to is renamed : the key follows : {key}"));
            }
        }
        Err(problem) => problems.push(format!("a column another table refers to is renamed : {problem}")),
    }
    let mut moved = teams.clone();
    moved.insert("name", n("crews"));
    match run_design(session, kind, database, ask, &teams, &moved).await {
        Ok(_) => {
            let key = key_of_child().await;
            if !key.get_str("refTable").is_ok_and(|table| table.eq_ignore_ascii_case("crews")) {
                problems.push(format!("the table another table refers to is renamed : the key follows : {key}"));
            }
        }
        Err(problem) => problems.push(format!("the table another table refers to is renamed : {problem}")),
    }
}
