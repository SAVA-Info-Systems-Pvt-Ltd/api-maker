//! The statements which change a table into its new design, written the way the tools of each database write them,
//! and what each change costs.
//!
//! The design the table had is the one [`crate::existing`] read from the server : every item of it is named as the
//! server names it. Each item of the new design says which one it was (`originalName`); an item which says none is
//! new, and an item of the old design no new one says it was is removed. A column which keeps its name and its
//! definition is not touched, and nothing the designer does not show is either.
//!
//! The statements run in the order the databases need : what refers to a column goes before the column changes,
//! and comes back after it; the foreign keys go first and come back last. A change which can lose data (a column
//! removed, a type which may not hold every value, a column which can not be `NULL` any more) is a warning of the
//! design, at the place it is about : the panel asks before it runs.
//!
//! - **MySQL and MariaDB** change a table with one `ALTER TABLE` of many parts, which also puts columns in their new
//!   order (`AFTER`). Each statement commits by itself.
//! - **PostgreSQL** runs a statement per change, all in one transaction : the whole is made, or none of it.
//! - **MongoDB** changes the checks of a collection with `collMod`, renames it with `renameCollection`, and renames
//!   or removes a field in its documents with `$rename` and `$unset` : a collection keeps no columns. That update
//!   skips the checks of the collection : the documents there are meet the new ones on their next change.

use bson::{Bson, Document, doc};

use crate::design::{self, Column, ForeignKey, Index, Table};
use crate::names::{made, qualified, quote, text};
use crate::types::{self, Group, Params};
use crate::{Generated, Issue, Kind, has_errors, mongo, sql};

/// A change a new design makes to a table, for the person to read before it runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// What changes : `table`, `column`, `primaryKey`, `index`, `foreignKey`, `check` or `option`.
    pub what: &'static str,
    /// How : `add`, `drop`, `rename` or `change`.
    pub action: &'static str,
    /// The name of what changes, as it is after the change (or was, for what is removed).
    pub name: String,
    /// The change in words : `VARCHAR(100) → VARCHAR(255)`, `was customer`.
    pub detail: String,
    /// The place of the new design it is about (`columns[2]`), empty for what is removed.
    pub path: String,
    /// Whether data can be lost, or the statement fail on the rows there are.
    pub risky: bool,
}

impl Change {
    /// The change as the panel is given it.
    #[must_use]
    pub fn to_document(&self) -> Document {
        doc! {
            "what": self.what,
            "action": self.action,
            "name": &self.name,
            "detail": &self.detail,
            "path": &self.path,
            "risky": self.risky,
        }
    }
}

/// What a new design of a table makes : the statements, and the changes they make.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Altered {
    /// The statements, their script and what is wrong with the design. A design with an error makes no statements.
    pub generated: Generated,
    /// The changes, in the order the panel lists them.
    pub changes: Vec<Change>,
}

impl Altered {
    /// What the panel is given : `{ script, statements, issues, valid, changes }`.
    #[must_use]
    pub fn to_document(&self) -> Document {
        let mut made = self.generated.to_document();
        made.insert("changes", self.changes.iter().map(Change::to_document).collect::<Vec<Document>>());
        made
    }
}

// ── Reading the two designs ───────────────────────────────────────────────────────────────────────────────────────

/// What a column of the old design says of the things of the server which belong to it.
#[derive(Debug, Clone, Default)]
struct Hidden {
    /// The key or the index of its unique values.
    unique_name: Option<String>,
    /// That key is a constraint (else an index).
    unique_constraint: bool,
    /// The foreign keys of other tables which refer to it, `(table, key)`.
    referred_by: Vec<(String, String)>,
}

/// The objects of a list of a design.
fn items<'a>(design: &'a Document, list: &str) -> Vec<Option<&'a Document>> {
    design.get_array(list).map(|items| items.iter().map(Bson::as_document).collect()).unwrap_or_default()
}

/// A text of an object of a design, `None` when it says nothing.
fn said(item: Option<&Document>, key: &str) -> Option<String> {
    item.and_then(|item| item.get_str(key).ok()).map(str::trim).filter(|text| !text.is_empty()).map(str::to_owned)
}

/// The name each item of a list of the new design says it had.
fn originals(design: &Document, list: &str) -> Vec<Option<String>> {
    items(design, list).into_iter().map(|item| said(item, "originalName")).collect()
}

/// Whether two names are one name for the database.
fn same_name(kind: Kind, left: &str, right: &str) -> bool {
    match kind {
        Kind::MySql | Kind::MariaDb => left.eq_ignore_ascii_case(right),
        _ => left == right,
    }
}

/// The items of a list of the new design paired with the ones of the old design they were.
#[derive(Debug, Default)]
struct Matched {
    /// `(old, new)`
    pairs: Vec<(usize, usize)>,
    /// The new items which were none of the old ones.
    added: Vec<usize>,
    /// The old items no new one was.
    dropped: Vec<usize>,
}

/// Pairs the items of the new design with the old ones by the names they say they had.
fn matched(
    kind: Kind,
    old_names: &[String],
    said_names: &[Option<String>],
    list: &str,
    issues: &mut Vec<Issue>,
) -> Matched {
    let mut found = Matched::default();
    let mut taken = vec![false; old_names.len()];
    for (at, original) in said_names.iter().enumerate() {
        let old = original.as_deref().and_then(|original| {
            old_names.iter().position(|name| same_name(kind, name, original)).filter(|old| !taken[*old])
        });
        match (original, old) {
            (_, Some(old)) => {
                taken[old] = true;
                found.pairs.push((old, at));
            }
            (Some(original), None) if old_names.iter().any(|name| same_name(kind, name, original)) => {
                issues.push(Issue::error(
                    format!("{list}[{at}]"),
                    format!("Two items say they were '{original}' : one of them is a copy, remove it or name it anew."),
                ));
            }
            _ => found.added.push(at),
        }
    }
    found.dropped = (0..old_names.len()).filter(|old| !taken[*old]).collect();
    found
}

/// The longest run of the items which keep their order : the others are the ones which moved.
fn kept_in_order(sequence: &[usize]) -> Vec<bool> {
    let count = sequence.len();
    let mut length = vec![1_usize; count];
    let mut previous = vec![usize::MAX; count];
    for at in 0..count {
        for before in 0..at {
            if sequence[before] < sequence[at] && length[before] + 1 > length[at] {
                length[at] = length[before] + 1;
                previous[at] = before;
            }
        }
    }
    let mut kept = vec![false; count];
    let Some(mut at) = (0..count).max_by_key(|at| (length[*at], usize::MAX - at)) else { return kept };
    loop {
        kept[at] = true;
        if previous[at] == usize::MAX {
            break;
        }
        at = previous[at];
    }
    kept
}

// ── Comparing what was and what will be ───────────────────────────────────────────────────────────────────────────

/// The type of a column as its statement writes it, `serial` of PostgreSQL as the type it numbers.
fn written_type(kind: Kind, column: &Column) -> String {
    let written = sql::type_of(kind, column, types::find(kind, &column.type_name));
    match written.as_str() {
        "serial" => "integer".to_owned(),
        "bigserial" => "bigint".to_owned(),
        "smallserial" => "smallint".to_owned(),
        _ => written,
    }
}

fn is_serial(kind: Kind, column: &Column) -> bool {
    kind == Kind::PostgreSql && types::find(kind, &column.type_name).is_some_and(|data_type| data_type.serial)
}

/// The default of a column as its statement writes it : a column the database numbers has none.
fn written_default(kind: Kind, column: &Column) -> Option<String> {
    if column.auto_increment || column.computed.is_some() || is_serial(kind, column) {
        return None;
    }
    sql::default_of(kind, column, types::find(kind, &column.type_name))
}

/// What differs between the definitions of a column.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Delta {
    kind: bool,
    collation: bool,
    nullable: bool,
    default: bool,
    identity: bool,
    computed: bool,
    comment: bool,
    on_update: bool,
    check: bool,
    /// The checks of a field of MongoDB : the values it takes, its bounds, its lengths, its pattern, its items.
    field_checks: bool,
}

impl Delta {
    /// What differs between an old column and its new design. The expressions of the old one are read with the renames
    /// of the design (`renames`) : an expression the database follows a rename in is the same.
    fn of(kind: Kind, old: &Column, new: &Column, renames: &[(String, String)]) -> Self {
        let identity_of = |column: &Column| {
            (column.auto_increment, column.identity_always, column.identity_start, column.identity_increment)
        };
        // MySQL counts its numbers by table : the first one is an option of the table.
        let identity = if kind.is_mysql() {
            old.auto_increment != new.auto_increment
        } else {
            identity_of(old) != identity_of(new)
        };
        Self {
            kind: written_type(kind, old) != written_type(kind, new) || is_serial(kind, old) != is_serial(kind, new),
            collation: old.collation != new.collation || old.charset != new.charset,
            nullable: old.not_null() != new.not_null(),
            default: written_default(kind, old) != written_default(kind, new),
            identity,
            computed: old.computed.as_ref().map(|computed| design::Computed {
                expression: follow(kind, &computed.expression, renames),
                stored: computed.stored,
            }) != new.computed,
            comment: old.comment != new.comment,
            on_update: old.on_update_now != new.on_update_now,
            check: old.check.as_deref().map(|check| follow(kind, check, renames)) != new.check,
            field_checks: kind == Kind::MongoDb
                && (old.values != new.values
                    || old.minimum != new.minimum
                    || old.maximum != new.maximum
                    || old.min_length != new.min_length
                    || old.length != new.length
                    || old.pattern != new.pattern
                    || old.items != new.items),
        }
    }

    /// Whether the definition of the column changes.
    fn any(self) -> bool {
        self != Self::default()
    }

    /// What changes, in words.
    fn words(self, kind: Kind, old: &Column, new: &Column) -> String {
        let mut said = Vec::new();
        if self.kind {
            said.push(format!("{} → {}", shown_type(kind, old), shown_type(kind, new)));
        }
        if self.nullable {
            said.push(if new.not_null() { "NOT NULL".to_owned() } else { "can be NULL".to_owned() });
        }
        if self.default {
            let shown = |column: &Column| written_default(kind, column).unwrap_or_else(|| "none".to_owned());
            said.push(format!("default {} → {}", shown(old), shown(new)));
        }
        if self.identity {
            said.push(if new.auto_increment {
                "numbered by the database".to_owned()
            } else {
                "not numbered".to_owned()
            });
        }
        if self.computed {
            said.push(match &new.computed {
                Some(computed) => format!("computed as {}", computed.expression),
                None => "not computed".to_owned(),
            });
        }
        if self.collation {
            said.push(format!("collation {}", new.collation.as_deref().unwrap_or("of the table")));
        }
        if self.on_update {
            said.push(if new.on_update_now {
                "set on every change".to_owned()
            } else {
                "not set on change".to_owned()
            });
        }
        if self.check {
            said.push(match &new.check {
                Some(check) => format!("check {check}"),
                None => "no check".to_owned(),
            });
        }
        if self.field_checks {
            said.push("its checks".to_owned());
        }
        if self.comment {
            said.push("comment".to_owned());
        }
        said.join(", ")
    }
}

/// A type for a person : `VARCHAR(255)`, `computed`.
fn shown_type(kind: Kind, column: &Column) -> String {
    let written = written_type(kind, column);
    if written.is_empty() { "computed".to_owned() } else { written }
}

/// Whether a column of a new type may not hold every value of its old one.
fn narrows(kind: Kind, old: &Column, new: &Column) -> bool {
    let old_type = types::find(kind, &old.type_name);
    let new_type = types::find(kind, &new.type_name);
    let (Some(old_type), Some(new_type)) = (old_type, new_type) else { return true };
    if old_type.group != new_type.group {
        // A number or a date becomes a text without a loss, when the text is long enough.
        let fits = new_type.group == Group::Text && new.length.is_none_or(|length| length >= 40);
        return !fits;
    }
    if old_type.name != new_type.name {
        let size = |name: &str| {
            let lowered = name.to_lowercase();
            ["tiny", "small", "medium", "int", "big", "long"].iter().position(|word| lowered.contains(word))
        };
        return match (size(old_type.name), size(new_type.name)) {
            (Some(old_size), Some(new_size)) => new_size < old_size,
            _ => !matches!(new_type.params, Params::None) || old_type.group != Group::Text,
        };
    }
    let smaller = |old: Option<i64>, new: Option<i64>| {
        matches!((old, new), (Some(old), Some(new)) if new < old) || old.is_none() && new.is_some()
    };
    smaller(old.length, new.length)
        || smaller(old.precision, new.precision)
        || smaller(old.scale, new.scale)
        || old.values.iter().any(|value| !new.values.contains(value))
        || (!old.unsigned && new.unsigned)
}

/// The name of an index of the old design, `renamed` the name its column has in the new one.
fn same_index(
    kind: Kind,
    old: &Index,
    new: &Index,
    renamed: &dyn Fn(&str) -> String,
    renames: &[(String, String)],
) -> bool {
    let methods = design::index_methods(kind);
    let method = |index: &Index| {
        index
            .method
            .as_deref()
            .filter(|method| !method.eq_ignore_ascii_case(methods.first().copied().unwrap_or_default()))
            .map(str::to_lowercase)
    };
    old.unique == new.unique
        && method(old) == method(new)
        && old.filter.as_deref().map(|filter| follow(kind, filter, renames).trim().to_owned())
            == new.filter.as_deref().map(|filter| filter.trim().to_owned())
        && old.columns.len() == new.columns.len()
        && old.columns.iter().zip(&new.columns).all(|(old, new)| {
            same_name(kind, &renamed(&old.name), &new.name)
                && old.descending == new.descending
                && old.length == new.length
        })
}

fn same_key(kind: Kind, old: &ForeignKey, new: &ForeignKey, renamed: &dyn Fn(&str) -> String, itself: bool) -> bool {
    // RESTRICT and NO ACTION are one action for InnoDB.
    let action = |action: &Option<String>| {
        action.clone().filter(|action| action != "NO ACTION" && !(kind.is_mysql() && action == "RESTRICT"))
    };
    let same_names = |old: &[String], new: &[String], map: bool| {
        old.len() == new.len()
            && old.iter().zip(new).all(|(old, new)| same_name(kind, &if map { renamed(old) } else { old.clone() }, new))
    };
    same_names(&old.columns, &new.columns, true)
        && same_names(&old.ref_columns, &new.ref_columns, itself)
        && (itself || same_name(kind, &old.ref_table, &new.ref_table))
        && old.ref_schema == new.ref_schema
        && action(&old.on_delete) == action(&new.on_delete)
        && action(&old.on_update) == action(&new.on_update)
}

/// What becomes of the items of a list : the ones kept as they are, renamed, made again, added and removed.
#[derive(Debug, Default)]
struct ListPlan {
    /// `(old, new)` : the same definition under a new name.
    renamed: Vec<(usize, usize)>,
    /// `(old, new)` : a new definition, so the item is removed and made again.
    remade: Vec<(usize, usize)>,
    added: Vec<usize>,
    dropped: Vec<usize>,
}

impl ListPlan {
    fn of(matched: Matched, same: impl Fn(usize, usize) -> bool, names: impl Fn(usize, usize) -> bool) -> Self {
        let mut plan = Self { added: matched.added, dropped: matched.dropped, ..Self::default() };
        for (old, new) in matched.pairs {
            if !same(old, new) {
                plan.remade.push((old, new));
            } else if !names(old, new) {
                plan.renamed.push((old, new));
            }
        }
        plan
    }

    /// The old items which go : removed, or made again.
    fn going(&self) -> impl Iterator<Item = usize> + '_ {
        self.dropped.iter().copied().chain(self.remade.iter().map(|(old, _)| *old))
    }

    /// The new items which come : added, or made again.
    fn coming(&self) -> impl Iterator<Item = usize> + '_ {
        self.added.iter().copied().chain(self.remade.iter().map(|(_, new)| *new))
    }
}

/// Everything a new design changes, worked out once for the statements of every kind.
struct Plan<'a> {
    kind: Kind,
    database: &'a str,
    old: &'a Table,
    new: &'a Table,
    hidden: Vec<Hidden>,
    /// The old indexes which are constraints (`UNIQUE`), not indexes.
    constraint_index: Vec<bool>,
    columns: Matched,
    /// The columns renamed, `(old name, new name)`, which the expressions of the new design follow.
    renames: Vec<(String, String)>,
    /// `(old, new, delta)` of the columns which are there before and after.
    deltas: Vec<(usize, usize, Delta)>,
    /// The new columns whose place changes (MySQL puts them there).
    moved: Vec<usize>,
    renamed_table: bool,
    moved_schema: bool,
    primary_changed: bool,
    primary_renamed: bool,
    /// The old columns whose unique key goes, the new ones whose unique key comes.
    unique_off: Vec<usize>,
    unique_on: Vec<usize>,
    indexes: ListPlan,
    keys: ListPlan,
    checks: ListPlan,
}

impl Plan<'_> {
    /// The table with its old name and its new columns : what the statements of the old table refer to.
    fn old_index_name(&self, at: usize) -> String {
        sql::index_name(self.kind, self.old, at, &self.old.indexes[at])
    }

    fn new_index_name(&self, at: usize) -> String {
        sql::index_name(self.kind, self.new, at, &self.new.indexes[at])
    }

    fn delta_of_new(&self, new: usize) -> Option<(usize, Delta)> {
        self.deltas.iter().find(|(_, at, _)| *at == new).map(|(old, _, delta)| (*old, *delta))
    }

    /// The unique key of an old column, as the server names it.
    fn unique_name_of_old(&self, old: usize) -> String {
        self.hidden
            .get(old)
            .and_then(|hidden| hidden.unique_name.clone())
            .unwrap_or_else(|| sql::unique_name(self.kind, self.old, &self.old.columns[old]))
    }

    /// The checks which stay as they are, `(old, new)` : neither removed, made again nor renamed.
    fn checks_kept(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        let (old, new) = (self.old, self.new);
        (0..old.checks.len()).filter_map(move |old_at| {
            if self.checks.going().any(|going| going == old_at)
                || self.checks.renamed.iter().any(|(renamed, _)| *renamed == old_at)
            {
                return None;
            }
            let wanted = sql::check_name(self.kind, old, old_at, &old.checks[old_at]);
            (0..new.checks.len())
                .find(|new_at| {
                    same_name(self.kind, &sql::check_name(self.kind, new, *new_at, &new.checks[*new_at]), &wanted)
                })
                .map(|new_at| (old_at, new_at))
        })
    }

    /// The new columns whose definition changes (or which move, for MySQL).
    fn changed_columns(&self) -> impl Iterator<Item = (usize, usize, Delta)> + '_ {
        self.deltas.iter().copied().filter(|(_, _, delta)| delta.any())
    }
}

/// Works out what a new design changes.
fn plan<'a>(
    kind: Kind,
    database: &'a str,
    old: &'a Table,
    new: &'a Table,
    old_raw: &Document,
    new_raw: &Document,
    issues: &mut Vec<Issue>,
) -> Plan<'a> {
    let hidden: Vec<Hidden> = items(old_raw, "columns")
        .into_iter()
        .map(|item| Hidden {
            unique_name: said(item, "uniqueName"),
            unique_constraint: said(item, "uniqueKind").as_deref() == Some("constraint"),
            referred_by: item
                .and_then(|item| item.get_array("referredBy").ok())
                .map(|keys| {
                    keys.iter()
                        .map(Bson::as_document)
                        .filter_map(|key| Some((said(key, "table")?, said(key, "name")?)))
                        .collect()
                })
                .unwrap_or_default(),
        })
        .collect();
    let constraint_index: Vec<bool> = items(old_raw, "indexes")
        .into_iter()
        .map(|item| item.and_then(|item| item.get_bool("constraint").ok()).unwrap_or(false))
        .collect();
    let old_names: Vec<String> = old.columns.iter().map(|column| column.name.clone()).collect();
    let columns = matched(kind, &old_names, &originals(new_raw, "columns"), "columns", issues);
    let renames = renames_of(kind, old, new, new_raw);
    let deltas: Vec<(usize, usize, Delta)> = columns
        .pairs
        .iter()
        .map(|(old_at, new_at)| {
            (*old_at, *new_at, Delta::of(kind, &old.columns[*old_at], &new.columns[*new_at], &renames))
        })
        .collect();
    // The places of the columns which stay : the ones out of the longest run in order moved.
    let mut kept: Vec<(usize, usize)> = columns.pairs.clone();
    kept.sort_by_key(|(_, new_at)| *new_at);
    let order: Vec<usize> = kept.iter().map(|(old_at, _)| *old_at).collect();
    let in_order = kept_in_order(&order);
    let moved: Vec<usize> =
        kept.iter().zip(&in_order).filter(|(_, stays)| !**stays).map(|((_, new_at), _)| *new_at).collect();

    let renamed_table = !same_name(kind, &old.name, &new.name) || (kind != Kind::MongoDb && old.name != new.name);
    let moved_schema = kind.default_schema().is_some() && {
        let schema = |table: &Table| table.schema.clone().or_else(|| kind.default_schema().map(str::to_owned));
        schema(old) != schema(new)
    };

    let mut primary_changed = false;
    let mut primary_renamed = false;
    if kind != Kind::MongoDb {
        let old_keyed: Vec<String> =
            old.columns.iter().filter(|column| column.primary_key).map(|column| column.name.clone()).collect();
        let new_keyed: Vec<String> =
            new.columns.iter().filter(|column| column.primary_key).map(|column| column.name.clone()).collect();
        let mapped: Vec<String> = old_keyed
            .iter()
            .map(|name| {
                let old_at = old.columns.iter().position(|column| &column.name == name);
                old_at
                    .and_then(|old_at| columns.pairs.iter().find(|(from, _)| *from == old_at))
                    .map_or_else(|| format!("\u{0}{name}"), |(_, new_at)| new.columns[*new_at].name.clone())
            })
            .collect();
        primary_changed = mapped.len() != new_keyed.len()
            || !mapped.iter().all(|name| new_keyed.iter().any(|keyed| same_name(kind, keyed, name)));
        primary_renamed = !primary_changed
            && !new_keyed.is_empty()
            && !kind.is_mysql()
            && sql::primary_key_name(kind, old) != sql::primary_key_name(kind, new);
    }

    let mut unique_off = Vec::new();
    let mut unique_on = Vec::new();
    let unique = |column: &Column| column.unique && !column.primary_key;
    for (old_at, new_at) in &columns.pairs {
        let (was, is) = (unique(&old.columns[*old_at]), unique(&new.columns[*new_at]));
        let moved_field = kind == Kind::MongoDb && old.columns[*old_at].name != new.columns[*new_at].name;
        if was && (!is || moved_field) {
            unique_off.push(*old_at);
        }
        if is && (!was || moved_field) {
            unique_on.push(*new_at);
        }
    }
    unique_on.extend(columns.added.iter().copied().filter(|new_at| unique(&new.columns[*new_at])));

    let column_renames: Vec<(String, String)> = columns
        .pairs
        .iter()
        .map(|(old_at, new_at)| (old.columns[*old_at].name.clone(), new.columns[*new_at].name.clone()))
        .collect();
    // The indexes and the keys of a database asked in SQL follow a column renamed; an index of MongoDB keeps the
    // field it was made on, so it is made again on the new one.
    let renamed = |name: &str| {
        if kind == Kind::MongoDb {
            return name.to_owned();
        }
        column_renames
            .iter()
            .find(|(from, _)| same_name(kind, from, name))
            .map_or_else(|| name.to_owned(), |(_, to)| to.clone())
    };

    let index_names: Vec<String> =
        old.indexes.iter().enumerate().map(|(at, index)| sql::index_name(kind, old, at, index)).collect();
    let index_match = matched(kind, &index_names, &originals(new_raw, "indexes"), "indexes", issues);
    let indexes = ListPlan::of(
        index_match,
        |old_at, new_at| same_index(kind, &old.indexes[old_at], &new.indexes[new_at], &renamed, &renames),
        |old_at, new_at| {
            same_name(
                kind,
                &sql::index_name(kind, old, old_at, &old.indexes[old_at]),
                &sql::index_name(kind, new, new_at, &new.indexes[new_at]),
            )
        },
    );
    let key_names: Vec<String> = old.foreign_keys.iter().map(|key| sql::foreign_key_name(kind, old, key)).collect();
    let key_match = matched(kind, &key_names, &originals(new_raw, "foreignKeys"), "foreignKeys", issues);
    let keys = ListPlan::of(
        key_match,
        |old_at, new_at| {
            let (old_key, new_key) = (&old.foreign_keys[old_at], &new.foreign_keys[new_at]);
            let itself =
                same_name(kind, &old_key.ref_table, &old.name) && same_name(kind, &new_key.ref_table, &new.name);
            same_key(kind, old_key, new_key, &renamed, itself)
        },
        |old_at, new_at| {
            same_name(
                kind,
                &sql::foreign_key_name(kind, old, &old.foreign_keys[old_at]),
                &sql::foreign_key_name(kind, new, &new.foreign_keys[new_at]),
            )
        },
    );
    let check_names: Vec<String> =
        old.checks.iter().enumerate().map(|(at, check)| sql::check_name(kind, old, at, check)).collect();
    let check_match = matched(kind, &check_names, &originals(new_raw, "checks"), "checks", issues);
    let checks = ListPlan::of(
        check_match,
        |old_at, new_at| {
            follow(kind, &old.checks[old_at].expression, &renames).trim() == new.checks[new_at].expression.trim()
        },
        |old_at, new_at| {
            same_name(
                kind,
                &sql::check_name(kind, old, old_at, &old.checks[old_at]),
                &sql::check_name(kind, new, new_at, &new.checks[new_at]),
            )
        },
    );
    Plan {
        kind,
        database,
        old,
        new,
        hidden,
        constraint_index,
        columns,
        renames,
        deltas,
        moved,
        renamed_table,
        moved_schema,
        primary_changed,
        primary_renamed,
        unique_off,
        unique_on,
        indexes,
        keys,
        checks,
    }
}

// ── What changes, for the person ──────────────────────────────────────────────────────────────────────────────────

/// The changes of a plan, and the warnings of the ones which can lose data or fail on the rows there are.
fn changes(plan: &Plan<'_>, issues: &mut Vec<Issue>) -> Vec<Change> {
    let kind = plan.kind;
    let (old, new) = (plan.old, plan.new);
    let what_column = if kind == Kind::MongoDb { "field" } else { "column" };
    let mut made = Vec::new();
    let mut change =
        |what: &'static str, action: &'static str, name: &str, detail: String, path: String, risky: bool| {
            made.push(Change { what, action, name: name.to_owned(), detail, path, risky });
        };
    if plan.renamed_table {
        change("table", "rename", &new.name, format!("was {}", old.name), "name".to_owned(), false);
    }
    if plan.moved_schema {
        let schema = new.schema.clone().or_else(|| kind.default_schema().map(str::to_owned)).unwrap_or_default();
        change("table", "change", &new.name, format!("moved to the schema {schema}"), "schema".to_owned(), false);
    }
    if old.comment != new.comment {
        change("table", "change", &new.name, "comment".to_owned(), "comment".to_owned(), false);
    }
    for old_at in &plan.columns.dropped {
        let name = &old.columns[*old_at].name;
        change("column", "drop", name, "its data goes with it".to_string(), String::new(), true);
        let what = if kind == Kind::MongoDb { "is removed from every document" } else { "and its data are removed" };
        issues.push(Issue::warning("", format!("The {what_column} '{name}' {what}.")));
    }
    for new_at in &plan.columns.added {
        let column = &new.columns[*new_at];
        let path = format!("columns[{new_at}]");
        let fills = column.not_null()
            && written_default(kind, column).is_none()
            && !column.auto_increment
            && column.computed.is_none()
            && !is_serial(kind, column);
        change("column", "add", &column.name, shown_type(kind, column), path.clone(), fills && kind != Kind::MongoDb);
        if fills {
            let message = if kind == Kind::MongoDb {
                "The documents there are have no value of it : they fail the check of the collection on their next change.".to_owned()
            } else {
                format!(
                    "A {what_column} which can not be NULL and has no default can not be added to a table which has rows : give it a default, or let it be NULL."
                )
            };
            issues.push(Issue::warning(format!("{path}.nullable"), message));
        }
    }
    for (old_at, new_at) in &plan.columns.pairs {
        let (old_column, new_column) = (&old.columns[*old_at], &new.columns[*new_at]);
        let path = format!("columns[{new_at}]");
        if !same_name(kind, &old_column.name, &new_column.name) || old_column.name != new_column.name {
            let detail = format!("was {}", old_column.name);
            let risky = kind == Kind::MongoDb;
            change("column", "rename", &new_column.name, detail, format!("{path}.name"), risky);
            if kind == Kind::MongoDb {
                issues.push(Issue::warning(
                    format!("{path}.name"),
                    format!("The field '{}' is renamed '{}' in every document.", old_column.name, new_column.name),
                ));
            }
        }
        let Some((_, delta)) = plan.delta_of_new(*new_at) else { continue };
        if delta.any() {
            let narrowing = delta.kind && narrows(kind, old_column, new_column);
            let to_not_null = delta.nullable && new_column.not_null();
            let risky = (narrowing || to_not_null || (delta.computed && new_column.computed.is_some()))
                && kind != Kind::MongoDb;
            change(
                "column",
                "change",
                &new_column.name,
                delta.words(kind, old_column, new_column),
                path.clone(),
                risky,
            );
            if narrowing {
                let message = if kind == Kind::MongoDb {
                    "The documents keep their values : the ones of the old type fail the check of the collection on their next change.".to_owned()
                } else {
                    format!(
                        "{} → {} may not hold every value there is : the statement fails, or cuts them, when one does not fit.",
                        shown_type(kind, old_column),
                        shown_type(kind, new_column)
                    )
                };
                issues.push(Issue::warning(format!("{path}.type"), message));
            }
            if to_not_null && kind != Kind::MongoDb {
                issues.push(Issue::warning(
                    format!("{path}.nullable"),
                    "The statement fails when a row has no value in it : give those rows one first.",
                ));
            }
        }
        if plan.moved.contains(new_at) && !(kind.is_mysql() || kind == Kind::MongoDb) {
            issues.push(Issue::warning(
                path,
                format!(
                    "{} keeps the columns of a table in the order they were made : '{}' stays where it is.",
                    kind.label(),
                    new_column.name
                ),
            ));
        } else if plan.moved.contains(new_at) && kind.is_mysql() {
            change("column", "change", &new_column.name, "moved".to_owned(), path, false);
        }
    }
    if plan.primary_changed {
        let keyed: Vec<&str> =
            new.columns.iter().filter(|column| column.primary_key).map(|column| column.name.as_str()).collect();
        let detail = if keyed.is_empty() { "removed".to_owned() } else { format!("({})", keyed.join(", ")) };
        change("primaryKey", "change", &sql::primary_key_name(kind, new), detail, "primaryKeyName".to_owned(), false);
    } else if plan.primary_renamed {
        change(
            "primaryKey",
            "rename",
            &sql::primary_key_name(kind, new),
            format!("was {}", sql::primary_key_name(kind, old)),
            "primaryKeyName".to_owned(),
            false,
        );
    }
    for old_at in &plan.unique_off {
        change(
            "index",
            "drop",
            &plan.unique_name_of_old(*old_at),
            format!("{} is no more unique", old.columns[*old_at].name),
            String::new(),
            false,
        );
    }
    for new_at in &plan.unique_on {
        let column = &new.columns[*new_at];
        let path = format!("columns[{new_at}].unique");
        change("index", "add", &sql::unique_name(kind, new, column), format!("{} is unique", column.name), path, true);
    }
    for (list, label, plan_of) in [
        ("indexes", "index", &plan.indexes),
        ("foreignKeys", "foreignKey", &plan.keys),
        ("checks", "check", &plan.checks),
    ] {
        let old_name = |at: usize| match list {
            "indexes" => plan.old_index_name(at),
            "foreignKeys" => sql::foreign_key_name(kind, old, &old.foreign_keys[at]),
            _ => sql::check_name(kind, old, at, &old.checks[at]),
        };
        let new_name = |at: usize| match list {
            "indexes" => plan.new_index_name(at),
            "foreignKeys" => sql::foreign_key_name(kind, new, &new.foreign_keys[at]),
            _ => sql::check_name(kind, new, at, &new.checks[at]),
        };
        for old_at in &plan_of.dropped {
            change(label, "drop", &old_name(*old_at), String::new(), String::new(), false);
        }
        for new_at in &plan_of.added {
            let risky = label != "index" || new.indexes[*new_at].unique;
            change(label, "add", &new_name(*new_at), String::new(), format!("{list}[{new_at}]"), risky);
        }
        for (_, new_at) in &plan_of.remade {
            let risky = label != "index" || new.indexes[*new_at].unique;
            change(
                label,
                "change",
                &new_name(*new_at),
                "removed and made again".to_owned(),
                format!("{list}[{new_at}]"),
                risky,
            );
        }
        for (old_at, new_at) in &plan_of.renamed {
            change(
                label,
                "rename",
                &new_name(*new_at),
                format!("was {}", old_name(*old_at)),
                format!("{list}[{new_at}].name"),
                false,
            );
        }
    }
    for (key, label) in option_changes(kind, old, new) {
        change("option", "change", &label, String::new(), format!("options.{key}"), false);
    }
    made
}

/// The options of a table which change, with their words.
fn option_changes(kind: Kind, old: &Table, new: &Table) -> Vec<(&'static str, String)> {
    let (old_options, new_options) = (&old.options, &new.options);
    let mut changed = Vec::new();
    let mut compare = |key: &'static str, label: &str, differs: bool| {
        if differs {
            changed.push((key, label.to_owned()));
        }
    };
    compare("engine", "engine", old_options.engine != new_options.engine);
    compare("charset", "character set", old_options.charset != new_options.charset);
    compare("collation", "collation", old_options.collation != new_options.collation);
    compare("tablespace", "tablespace", old_options.tablespace != new_options.tablespace);
    compare("unlogged", "unlogged", old_options.unlogged != new_options.unlogged);
    if kind.is_mysql() {
        let start = |table: &Table| {
            table.columns.iter().find(|column| column.auto_increment).and_then(|column| column.identity_start)
        };
        compare("autoIncrement", "next number", start(old) != start(new) && start(new).is_some());
    }
    if kind == Kind::MongoDb {
        compare("validationLevel", "validation level", old_options.validation_level != new_options.validation_level);
        compare(
            "validationAction",
            "validation action",
            old_options.validation_action != new_options.validation_action,
        );
        compare("strict", "only its fields", old_options.strict != new_options.strict);
        compare("expireAfterSeconds", "expiry", old_options.expire_after_seconds != new_options.expire_after_seconds);
        compare("size", "size", old_options.size != new_options.size);
        compare("max", "most documents", old_options.max != new_options.max);
    }
    changed
}

/// What the kind of database can not change on a table there is : errors at their places.
fn refused(plan: &Plan<'_>, old_raw: &Document, issues: &mut Vec<Issue>) {
    let kind = plan.kind;
    let (old, new) = (plan.old, plan.new);
    for (old_at, new_at, _) in &plan.deltas {
        let (old_column, new_column) = (&old.columns[*old_at], &new.columns[*new_at]);
        let path = format!("columns[{new_at}]");
        if kind == Kind::PostgreSql && is_serial(kind, new_column) && !is_serial(kind, old_column) {
            issues.push(Issue::error(
                format!("{path}.type"),
                "A column there is can not become a serial : keep its type, and let the database number it (AI).",
            ));
        }
    }
    let options = |table: &Table| table.options.clone();
    let (old_options, new_options) = (options(old), options(new));
    if kind == Kind::MongoDb {
        let fixed = [
            ("capped", old_options.capped != new_options.capped),
            ("timeField", old_options.time_field != new_options.time_field),
            ("metaField", old_options.meta_field != new_options.meta_field),
            ("granularity", old_options.granularity != new_options.granularity),
            ("clustered", old_options.clustered != new_options.clustered),
            ("locale", old_options.locale != new_options.locale || old_options.strength != new_options.strength),
        ];
        for (key, differs) in fixed {
            if differs {
                issues.push(Issue::error(
                    format!("options.{key}"),
                    "MongoDB keeps this option as the collection was made with it : make a new collection.",
                ));
            }
        }
        let validator_changes = !plan.columns.added.is_empty()
            || !plan.columns.dropped.is_empty()
            || plan
                .deltas
                .iter()
                .any(|(old_at, new_at, delta)| delta.any() || old.columns[*old_at].name != new.columns[*new_at].name)
            || old_options.strict != new_options.strict
            || old.comment != new.comment;
        if validator_changes && old_raw.get_bool("validatorKept").unwrap_or(false) {
            issues.push(Issue::error(
                "columns",
                "The validator of the collection checks more than the designer shows : change it in a script, or it would lose those checks.",
            ));
        }
    }
}

/// What no database does while the foreign keys of other tables refer to a column : remove it, or the key of unique
/// values it refers to (errors) ; and what some refuse : change its type (MariaDB refuses any change of it, MySQL a
/// type the columns which refer to it can not take). The other tables are not the design's to change : the
/// person removes their keys in a script first.
fn referred(plan: &Plan<'_>, issues: &mut Vec<Issue>) {
    let kind = plan.kind;
    if kind == Kind::MongoDb {
        return;
    }
    let old = plan.old;
    let by = |old_at: usize| plan.hidden.get(old_at).map(|hidden| hidden.referred_by.clone()).unwrap_or_default();
    let words = |keys: &[(String, String)]| {
        let mut said: Vec<String> = Vec::new();
        for (table, key) in keys {
            let one = format!("the foreign key {key} of the table {table}");
            if !said.contains(&one) {
                said.push(one);
            }
        }
        said.join(" and ")
    };
    // The keys of other tables, each with the columns of this table it refers to.
    let mut keys: Vec<((String, String), Vec<String>)> = Vec::new();
    for (old_at, column) in old.columns.iter().enumerate() {
        for key in by(old_at) {
            match keys.iter_mut().find(|(known, _)| *known == key) {
                Some((_, columns)) => columns.push(column.name.clone()),
                None => keys.push((key, vec![column.name.clone()])),
            }
        }
    }
    if keys.is_empty() {
        return;
    }
    // The keys which refer to exactly these columns, whatever their order.
    let keys_of = |columns: &[String]| -> Vec<(String, String)> {
        keys.iter()
            .filter(|(_, referred)| {
                referred.len() == columns.len()
                    && referred.iter().all(|name| columns.iter().any(|column| same_name(kind, column, name)))
            })
            .map(|(key, _)| key.clone())
            .collect()
    };
    for old_at in &plan.columns.dropped {
        let keys = by(*old_at);
        if !keys.is_empty() {
            issues.push(Issue::error(
                "columns",
                format!(
                    "The column '{}' is referred to by {} : {} removes no such column. Remove those keys in a script first.",
                    old.columns[*old_at].name,
                    words(&keys),
                    kind.label()
                ),
            ));
        }
    }
    let keyed: Vec<String> =
        old.columns.iter().filter(|column| column.primary_key).map(|column| column.name.clone()).collect();
    if plan.primary_changed {
        let keys = keys_of(&keyed);
        if !keys.is_empty() {
            issues.push(Issue::error(
                "primaryKeyName",
                format!(
                    "The primary key is referred to by {} : {} changes no such key. Remove those keys in a script first.",
                    words(&keys),
                    kind.label()
                ),
            ));
        }
    }
    // The unique keys which go, each with the place of the design it is about : the flag of its column, or the index.
    let mut going_keys: Vec<(String, Vec<String>)> = plan
        .unique_off
        .iter()
        .map(|old_at| {
            let new_at = plan.columns.pairs.iter().find(|(from, _)| from == old_at).map(|(_, new_at)| *new_at);
            let path = new_at.map_or_else(|| "columns".to_owned(), |new_at| format!("columns[{new_at}].unique"));
            (path, vec![old.columns[*old_at].name.clone()])
        })
        .collect();
    going_keys.extend(
        plan.indexes
            .going()
            .filter(|at| old.indexes[*at].unique)
            .map(|at| ("indexes".to_owned(), old.indexes[at].columns.iter().map(|part| part.name.clone()).collect())),
    );
    for (path, columns) in going_keys {
        let keys = keys_of(&columns);
        if !keys.is_empty() {
            issues.push(Issue::error(
                path,
                format!(
                    "The unique key of ({}) is referred to by {} : {} removes no such key. Remove those keys in a script first.",
                    columns.join(", "),
                    words(&keys),
                    kind.label()
                ),
            ));
        }
    }
    for (old_at, new_at, delta) in &plan.deltas {
        let keys = by(*old_at);
        if keys.is_empty() {
            continue;
        }
        let path = format!("columns[{new_at}].type");
        let name = &old.columns[*old_at].name;
        match kind {
            Kind::MariaDb if delta.kind || delta.collation || delta.nullable => {
                issues.push(Issue::error(
                    path,
                    format!(
                        "The column '{name}' is referred to by {} : {} changes no such column. Remove those keys in a script first, and make them again after.",
                        words(&keys),
                        kind.label()
                    ),
                ));
            }
            Kind::MySql if delta.kind || delta.collation => issues.push(Issue::warning(
                path,
                format!(
                    "The column '{name}' is referred to by {} : MySQL refuses a type the columns which refer to it can not take with it.",
                    words(&keys)
                ),
            )),
            _ => {}
        }
    }
}

// ── MySQL and MariaDB ─────────────────────────────────────────────────────────────────────────────────────────────

fn mysql(plan: &Plan<'_>) -> Vec<String> {
    let kind = plan.kind;
    let (old, new) = (plan.old, plan.new);
    let mut statements = Vec::new();
    // MySQL renames no column a check or a generated column reads (errors 3959 and 3108) : in the same statement, such a
    // check is made again and such a column is written again, under the new names. MariaDB follows a rename itself.
    let reads_renamed =
        |expression: &str| kind == Kind::MySql && plan.renames.iter().any(|(from, _)| mentions(kind, expression, from));
    let kept_checks: Vec<(usize, usize)> = plan
        .checks
        .renamed
        .iter()
        .copied()
        .chain(plan.checks_kept().filter(|(old_at, _)| reads_renamed(&old.checks[*old_at].expression)))
        .collect();
    let rewritten: Vec<usize> = plan
        .deltas
        .iter()
        .filter(|(old_at, _, _)| {
            old.columns[*old_at].computed.as_ref().is_some_and(|computed| reads_renamed(&computed.expression))
        })
        .map(|(_, new_at, _)| *new_at)
        .collect();
    let mut table = quote(kind, &old.name);
    if plan.renamed_table {
        statements.push(format!("RENAME TABLE {table} TO {}", quote(kind, &new.name)));
        table = quote(kind, &new.name);
    }
    let dropped_keys: Vec<String> = plan
        .keys
        .going()
        .map(|at| format!("DROP FOREIGN KEY {}", quote(kind, &sql::foreign_key_name(kind, old, &old.foreign_keys[at]))))
        .collect();
    if !dropped_keys.is_empty() {
        statements.push(format!("ALTER TABLE {table}\n    {}", dropped_keys.join(",\n    ")));
    }
    let mut parts: Vec<String> = Vec::new();
    // Neither renames a check : it is removed and made again under its new name.
    for at in plan.checks.going().chain(kept_checks.iter().map(|(old_at, _)| *old_at)) {
        let word = if kind == Kind::MariaDb { "CONSTRAINT" } else { "CHECK" };
        parts.push(format!("DROP {word} {}", quote(kind, &sql::check_name(kind, old, at, &old.checks[at]))));
    }
    for at in plan.indexes.going() {
        parts.push(format!("DROP INDEX {}", quote(kind, &plan.old_index_name(at))));
    }
    for (old_at, new_at) in &plan.indexes.renamed {
        parts.push(format!(
            "RENAME INDEX {} TO {}",
            quote(kind, &plan.old_index_name(*old_at)),
            quote(kind, &plan.new_index_name(*new_at))
        ));
    }
    for old_at in &plan.unique_off {
        parts.push(format!("DROP INDEX {}", quote(kind, &plan.unique_name_of_old(*old_at))));
    }
    if plan.primary_changed && old.columns.iter().any(|column| column.primary_key) {
        parts.push("DROP PRIMARY KEY".to_owned());
    }
    for old_at in &plan.columns.dropped {
        parts.push(format!("DROP COLUMN {}", quote(kind, &old.columns[*old_at].name)));
    }
    // A column goes after the one before it in the new design, when it does not stay where it is.
    let position = |new_at: usize| {
        if new_at == 0 { " FIRST".to_owned() } else { format!(" AFTER {}", quote(kind, &new.columns[new_at - 1].name)) }
    };
    let last_kept = plan.columns.pairs.iter().map(|(_, new_at)| *new_at).max();
    for (new_at, column) in new.columns.iter().enumerate() {
        let line = sql::column_line(kind, column);
        if plan.columns.added.contains(&new_at) {
            let placed = if last_kept.is_some_and(|last| last > new_at) { position(new_at) } else { String::new() };
            parts.push(format!("ADD COLUMN {line}{placed}"));
            continue;
        }
        let Some((old_at, delta)) = plan.delta_of_new(new_at) else { continue };
        let moved = plan.moved.contains(&new_at);
        let placed = if moved { position(new_at) } else { String::new() };
        let old_name = &old.columns[old_at].name;
        if old_name != &column.name {
            parts.push(format!("CHANGE COLUMN {} {line}{placed}", quote(kind, old_name)));
        } else if delta.any() || moved || rewritten.contains(&new_at) {
            parts.push(format!("MODIFY COLUMN {line}{placed}"));
        }
    }
    if plan.primary_changed
        && let Some(line) = sql::primary_key_line(kind, new)
    {
        parts.push(format!("ADD {line}"));
    }
    for new_at in &plan.unique_on {
        parts.push(format!("ADD {}", sql::unique_line(kind, new, &new.columns[*new_at])));
    }
    for at in plan.indexes.coming() {
        parts.push(format!("ADD {}", sql::mysql_index(kind, new, at, &new.indexes[at])));
    }
    for at in plan.checks.coming().chain(kept_checks.iter().map(|(_, new_at)| *new_at)) {
        parts.push(format!("ADD {}", sql::check_line(kind, new, at, &new.checks[at])));
    }
    let (old_options, new_options) = (&old.options, &new.options);
    if old_options.engine != new_options.engine
        && let Some(engine) = &new_options.engine
    {
        parts.push(format!("ENGINE = {engine}"));
    }
    if old_options.charset != new_options.charset || old_options.collation != new_options.collation {
        let mut written = Vec::new();
        if let Some(charset) = &new_options.charset {
            written.push(format!("CHARACTER SET = {charset}"));
        }
        if let Some(collation) = &new_options.collation {
            written.push(format!("COLLATE = {collation}"));
        }
        if !written.is_empty() {
            parts.push(written.join(" "));
        }
    }
    if old.comment != new.comment {
        parts.push(format!("COMMENT = {}", text(kind, new.comment.as_deref().unwrap_or_default())));
    }
    let start = |table: &Table| {
        table.columns.iter().find(|column| column.auto_increment).and_then(|column| column.identity_start)
    };
    if let Some(next) = start(new).filter(|next| start(old) != Some(*next)) {
        parts.push(format!("AUTO_INCREMENT = {next}"));
    }
    if !parts.is_empty() {
        statements.push(format!("ALTER TABLE {table}\n    {}", parts.join(",\n    ")));
    }
    let added_keys: Vec<String> = plan
        .keys
        .coming()
        .map(|at| format!("ADD {}", sql::foreign_key_line(kind, new, &new.foreign_keys[at])))
        .collect();
    if !added_keys.is_empty() {
        statements.push(format!("ALTER TABLE {table}\n    {}", added_keys.join(",\n    ")));
    }
    // Neither renames a foreign key : it is removed and made again under its new name, in one statement, which takes
    // the index the server made for it along.
    for (old_at, new_at) in &plan.keys.renamed {
        statements.push(format!(
            "ALTER TABLE {table}\n    DROP FOREIGN KEY {},\n    ADD {}",
            quote(kind, &sql::foreign_key_name(kind, old, &old.foreign_keys[*old_at])),
            sql::foreign_key_line(kind, new, &new.foreign_keys[*new_at])
        ));
    }
    statements
}

// ── PostgreSQL ────────────────────────────────────────────────────────────────────────────────────────────────────

/// The comment of a table or of a column, as PostgreSQL writes it.
fn comment_statement(kind: Kind, name: &str, column: Option<&str>, was: bool, now: Option<&str>) -> Option<String> {
    if !was && now.is_none() {
        return None;
    }
    let value = now.map_or_else(|| "NULL".to_owned(), |now| text(kind, now));
    Some(match column {
        Some(column) => format!("COMMENT ON COLUMN {name}.{} IS {value}", quote(kind, column)),
        None => format!("COMMENT ON TABLE {name} IS {value}"),
    })
}

/// A constraint renamed.
fn rename_constraint(kind: Kind, table: &str, from: &str, to: &str) -> String {
    format!("ALTER TABLE {table} RENAME CONSTRAINT {} TO {}", quote(kind, from), quote(kind, to))
}

/// The statements of PostgreSQL : one per change.
fn apart(plan: &Plan<'_>) -> Vec<String> {
    let kind = plan.kind;
    let (old, new) = (plan.old, plan.new);
    let schema_of = |table: &Table| table.schema.clone().or_else(|| kind.default_schema().map(str::to_owned));
    let new_schema = schema_of(new);
    let mut statements: Vec<String> = Vec::new();
    let mut push = |statement: String| statements.push(statement);
    let mut table = qualified(kind, schema_of(old).as_deref(), &old.name);
    if plan.moved_schema {
        let schema = new_schema.clone().unwrap_or_default();
        push(format!("ALTER TABLE {table} SET SCHEMA {}", quote(kind, &schema)));
        table = qualified(kind, new_schema.as_deref(), &old.name);
    }
    if plan.renamed_table {
        push(format!("ALTER TABLE {table} RENAME TO {}", quote(kind, &new.name)));
    }
    let table = qualified(kind, new_schema.as_deref(), &new.name);
    let schema = new_schema.unwrap_or_default();
    // What an index is named with : its schema.
    let index_ref = |name: &str| qualified(kind, Some(&schema), name);

    for at in plan.keys.going() {
        push(format!(
            "ALTER TABLE {table} DROP CONSTRAINT {}",
            quote(kind, &sql::foreign_key_name(kind, old, &old.foreign_keys[at]))
        ));
    }
    for at in plan.checks.going() {
        push(format!(
            "ALTER TABLE {table} DROP CONSTRAINT {}",
            quote(kind, &sql::check_name(kind, old, at, &old.checks[at]))
        ));
    }
    for at in plan.indexes.going() {
        let name = plan.old_index_name(at);
        push(if plan.constraint_index.get(at).copied().unwrap_or(false) {
            format!("ALTER TABLE {table} DROP CONSTRAINT {}", quote(kind, &name))
        } else {
            format!("DROP INDEX {}", index_ref(&name))
        });
    }
    for old_at in &plan.unique_off {
        push(drop_unique(plan, &table, *old_at));
    }
    let old_keyed = old.columns.iter().any(|column| column.primary_key);
    if plan.primary_changed && old_keyed {
        push(format!("ALTER TABLE {table} DROP CONSTRAINT {}", quote(kind, &sql::primary_key_name(kind, old))));
    }
    // The columns which are made again go with the ones removed : a computed one whose expression changes, and one
    // which computes from a column whose type changes (the database changes no type a computed column reads).
    let retyped: Vec<&str> = plan
        .changed_columns()
        .filter(|(_, _, delta)| delta.kind || delta.collation)
        .map(|(old_at, _, _)| old.columns[old_at].name.as_str())
        .collect();
    let remade: Vec<(usize, usize)> = plan
        .deltas
        .iter()
        .filter(|(old_at, new_at, delta)| {
            let changed =
                delta.computed && (new.columns[*new_at].computed.is_some() || old.columns[*old_at].computed.is_none());
            let reads_retyped = old.columns[*old_at].computed.as_ref().is_some_and(|computed| {
                retyped
                    .iter()
                    .any(|name| *name != old.columns[*old_at].name && mentions(kind, &computed.expression, name))
            });
            changed || reads_retyped
        })
        .map(|(old_at, new_at, _)| (*old_at, *new_at))
        .collect();
    for old_at in plan.columns.dropped.iter().chain(remade.iter().map(|(old_at, _)| old_at)) {
        push(format!("ALTER TABLE {table} DROP COLUMN {}", quote(kind, &old.columns[*old_at].name)));
    }
    let rename_column = |from: &str, to: &str| {
        format!("ALTER TABLE {table} RENAME COLUMN {} TO {}", quote(kind, from), quote(kind, to))
    };
    for (from, to) in rename_order(plan, &remade) {
        push(rename_column(&from, &to));
    }
    for (old_at, new_at, delta) in plan.changed_columns() {
        if remade.iter().any(|(old, _)| *old == old_at) {
            continue;
        }
        let (old_column, column) = (&old.columns[old_at], &new.columns[new_at]);
        let name = quote(kind, &column.name);
        let data_type = types::find(kind, &column.type_name);
        let at = format!("ALTER TABLE {table} ALTER COLUMN {name}");
        if delta.identity && old_column.auto_increment && !column.auto_increment {
            push(format!("{at} DROP IDENTITY IF EXISTS"));
        }
        if delta.computed && old_column.computed.is_some() && column.computed.is_none() {
            push(format!("{at} DROP EXPRESSION"));
        }
        if delta.kind || delta.collation {
            let written = written_type(kind, column);
            let mut statement = format!("{at} TYPE {written}");
            if let Some(collation) = &column.collation {
                statement.push_str(&format!(" COLLATE {}", sql::collation(kind, collation)));
            }
            let old_group = types::find(kind, &old_column.type_name).map(|found| found.group);
            if delta.kind && (old_group != data_type.map(|found| found.group) || old_column.array != column.array) {
                statement.push_str(&format!(" USING {name}::{written}"));
            }
            push(statement);
        }
        if is_serial(kind, old_column) && !is_serial(kind, column) {
            push(format!("{at} DROP DEFAULT"));
        }
        if delta.default && !is_serial(kind, column) {
            push(match written_default(kind, column) {
                Some(default) => format!("{at} SET DEFAULT {default}"),
                None => format!("{at} DROP DEFAULT"),
            });
        }
        if delta.nullable {
            push(format!("{at} {} NOT NULL", if column.not_null() { "SET" } else { "DROP" }));
        }
        if delta.identity && column.auto_increment {
            if old_column.auto_increment {
                let mut options = Vec::new();
                if old_column.identity_always != column.identity_always {
                    options.push(format!(
                        "SET GENERATED {}",
                        if column.identity_always { "ALWAYS" } else { "BY DEFAULT" }
                    ));
                }
                if old_column.identity_increment != column.identity_increment {
                    options.push(format!("SET INCREMENT BY {}", column.identity_increment.unwrap_or(1)));
                }
                if old_column.identity_start != column.identity_start {
                    options.push(format!("RESTART WITH {}", column.identity_start.unwrap_or(1)));
                }
                if !options.is_empty() {
                    push(format!("{at} {}", options.join(" ")));
                }
            } else {
                push(format!("{at} ADD{}", sql::identity(column)));
            }
        }
        if delta.check
            && let Some(check) = &column.check
        {
            let constraint = made(kind, &["ck", &new.name, &column.name]);
            push(format!("ALTER TABLE {table} ADD CONSTRAINT {} CHECK ({check})", quote(kind, &constraint)));
        }
        if delta.comment {
            let was = old_column.comment.is_some();
            if let Some(statement) = comment_statement(kind, &table, Some(&column.name), was, column.comment.as_deref())
            {
                push(statement);
            }
        }
    }
    let added: Vec<usize> =
        plan.columns.added.iter().copied().chain(remade.iter().map(|(_, new_at)| *new_at)).collect();
    for new_at in &added {
        let column = &new.columns[*new_at];
        let line = sql::column_line(kind, column);
        push(format!("ALTER TABLE {table} ADD COLUMN {line}"));
        if let Some(statement) = comment_statement(kind, &table, Some(&column.name), false, column.comment.as_deref()) {
            push(statement);
        }
    }
    if plan.primary_changed
        && let Some(line) = sql::primary_key_line(kind, new)
    {
        push(format!("ALTER TABLE {table} ADD {line}"));
    } else if plan.primary_renamed {
        push(rename_constraint(kind, &table, &sql::primary_key_name(kind, old), &sql::primary_key_name(kind, new)));
    }
    for new_at in &plan.unique_on {
        push(format!("ALTER TABLE {table} ADD {}", sql::unique_line(kind, new, &new.columns[*new_at])));
    }
    let plain = Table { if_not_exists: false, ..new.clone() };
    for at in plan.indexes.coming() {
        let index = &new.indexes[at];
        let remade_constraint = plan
            .indexes
            .remade
            .iter()
            .any(|(old_at, new_at)| *new_at == at && plan.constraint_index.get(*old_at).copied().unwrap_or(false));
        if remade_constraint && index.unique {
            let columns = sql::list(kind, index.columns.iter().map(|part| part.name.as_str()));
            push(format!(
                "ALTER TABLE {table} ADD CONSTRAINT {} UNIQUE ({columns})",
                quote(kind, &plan.new_index_name(at))
            ));
        } else {
            push(sql::create_index(kind, &plain, &table, at, index));
        }
    }
    for (old_at, new_at) in &plan.indexes.renamed {
        let (from, to) = (plan.old_index_name(*old_at), plan.new_index_name(*new_at));
        push(if plan.constraint_index.get(*old_at).copied().unwrap_or(false) {
            rename_constraint(kind, &table, &from, &to)
        } else {
            format!("ALTER INDEX {} RENAME TO {}", index_ref(&from), quote(kind, &to))
        });
    }
    for at in plan.checks.coming() {
        push(format!("ALTER TABLE {table} ADD {}", sql::check_line(kind, new, at, &new.checks[at])));
    }
    for (old_at, new_at) in &plan.checks.renamed {
        push(rename_constraint(
            kind,
            &table,
            &sql::check_name(kind, old, *old_at, &old.checks[*old_at]),
            &sql::check_name(kind, new, *new_at, &new.checks[*new_at]),
        ));
    }
    for at in plan.keys.coming() {
        push(format!("ALTER TABLE {table} ADD {}", sql::foreign_key_line(kind, new, &new.foreign_keys[at])));
    }
    for (old_at, new_at) in &plan.keys.renamed {
        push(rename_constraint(
            kind,
            &table,
            &sql::foreign_key_name(kind, old, &old.foreign_keys[*old_at]),
            &sql::foreign_key_name(kind, new, &new.foreign_keys[*new_at]),
        ));
    }
    if old.comment != new.comment
        && let Some(statement) = comment_statement(kind, &table, None, old.comment.is_some(), new.comment.as_deref())
    {
        push(statement);
    }
    if old.options.unlogged != new.options.unlogged {
        push(format!("ALTER TABLE {table} SET {}", if new.options.unlogged { "UNLOGGED" } else { "LOGGED" }));
    }
    if old.options.tablespace != new.options.tablespace {
        push(format!(
            "ALTER TABLE {table} SET TABLESPACE {}",
            quote(kind, new.options.tablespace.as_deref().unwrap_or("pg_default"))
        ));
    }
    statements
}

/// An expression with the columns a design renamed (`(from, to)`) under their new names : a name of its own, quoted
/// or not, outside of texts, which is no call of a function. Every rename is made at once : two columns which swap
/// their names swap in it too. A name without quotes is matched the way the database reads it (PostgreSQL in small
/// letters, the others whatever their case), and written again quoted when it has to be.
#[must_use]
pub fn follow(kind: Kind, expression: &str, renames: &[(String, String)]) -> String {
    if renames.is_empty() {
        return expression.to_owned();
    }
    let renamed = |written: &str, quoted: bool| -> Option<&str> {
        renames
            .iter()
            .find(|(from, _)| match (kind, quoted) {
                (Kind::MySql | Kind::MariaDb, _) => from.eq_ignore_ascii_case(written),
                (Kind::PostgreSql, false) => *from == written.to_lowercase(),
                _ => from == written,
            })
            .map(|(_, to)| to.as_str())
    };
    let characters: Vec<char> = expression.chars().collect();
    let mut written = String::with_capacity(expression.len() + 8);
    let mut at = 0;
    while at < characters.len() {
        let character = characters[at];
        // A text, or a name between quotes : `"` is a text of MySQL and MariaDB, a name of the others.
        let close = match (kind, character) {
            (_, '\'') => Some(('\'', false)),
            (Kind::MySql | Kind::MariaDb, '"') => Some(('"', false)),
            (Kind::MySql | Kind::MariaDb, '`') => Some(('`', true)),
            (Kind::PostgreSql, '"') => Some(('"', true)),
            _ => None,
        };
        if let Some((close, name)) = close {
            let mut inner = String::new();
            let mut end = at + 1;
            while end < characters.len() {
                let next = characters[end];
                if next == '\\' && kind.is_mysql() && !name && end + 1 < characters.len() {
                    inner.push(next);
                    inner.push(characters[end + 1]);
                    end += 2;
                    continue;
                }
                if next == close {
                    // A quote written twice is one quote of the text or the name.
                    if characters.get(end + 1) == Some(&close) {
                        inner.push(close);
                        end += 2;
                        continue;
                    }
                    break;
                }
                inner.push(next);
                end += 1;
            }
            let whole: String = characters[at..(end + 1).min(characters.len())].iter().collect();
            match renamed(&inner, true).filter(|_| name) {
                Some(to) => {
                    let doubled: String = format!("{close}{close}");
                    written.push(character);
                    written.push_str(&to.replace(close, &doubled));
                    written.push(close);
                }
                None => written.push_str(&whole),
            }
            at = end + 1;
            continue;
        }
        if character.is_alphanumeric() || character == '_' {
            let mut end = at;
            while end < characters.len()
                && (characters[end].is_alphanumeric() || matches!(characters[end], '_' | '$' | '#'))
            {
                end += 1;
            }
            let word: String = characters[at..end].iter().collect();
            let next = characters[end..].iter().find(|character| !character.is_whitespace());
            // A number, a call of a function, the prefix of a text and a type after `::` stay.
            let cast = at >= 2 && characters[at - 2] == ':' && characters[at - 1] == ':';
            let kept = character.is_ascii_digit()
                || matches!(next, Some('(' | '\''))
                || cast
                || (at > 0 && matches!(characters[at - 1], '@' | '$'));
            match renamed(&word, false).filter(|_| !kept) {
                Some(to) => written.push_str(&quote(kind, to)),
                None => written.push_str(&word),
            }
            at = end;
            continue;
        }
        written.push(character);
        at += 1;
    }
    written
}

/// The columns a new design renames, `(old name, new name)`, by the names its columns say they had
/// (`originalName`) : the renames expressions follow.
fn renames_of(kind: Kind, old: &Table, new: &Table, new_raw: &Document) -> Vec<(String, String)> {
    let old_names: Vec<String> = old.columns.iter().map(|column| column.name.clone()).collect();
    let paired = matched(kind, &old_names, &originals(new_raw, "columns"), "columns", &mut Vec::new());
    paired
        .pairs
        .iter()
        .map(|(old_at, new_at)| (old.columns[*old_at].name.clone(), new.columns[*new_at].name.clone()))
        .filter(|(from, to)| from != to)
        .collect()
}

/// The expressions of a new design which come from the table there is (its checks, its computed columns, the filters
/// of its indexes : the items which say what they were, `originalName`) with the columns it renamed under their new
/// names, as the database itself reads them after a rename : an expression which still says an old name would name a
/// column which is gone, or another one. What the person added is written with the new names already.
fn follow_renames(kind: Kind, table: &mut Table, renames: &[(String, String)], new_raw: &Document) {
    if renames.is_empty() || kind == Kind::MongoDb {
        return;
    }
    let was = |list: &str| -> Vec<bool> { originals(new_raw, list).iter().map(Option::is_some).collect() };
    let (checks, columns, indexes) = (was("checks"), was("columns"), was("indexes"));
    for (at, check) in table.checks.iter_mut().enumerate() {
        if checks.get(at).copied().unwrap_or(false) {
            check.expression = follow(kind, &check.expression, renames);
        }
    }
    for (at, column) in table.columns.iter_mut().enumerate() {
        if !columns.get(at).copied().unwrap_or(false) {
            continue;
        }
        if let Some(computed) = &mut column.computed {
            computed.expression = follow(kind, &computed.expression, renames);
        }
        if let Some(check) = &mut column.check {
            *check = follow(kind, check, renames);
        }
    }
    for (at, index) in table.indexes.iter_mut().enumerate() {
        if indexes.get(at).copied().unwrap_or(false)
            && let Some(filter) = &mut index.filter
        {
            *filter = follow(kind, filter, renames);
        }
    }
}

/// The renames of the columns, one statement each, in an order in which no name is taken when a column gets it : a
/// column which takes the name of another renamed after it waits for it, and columns which swap their names (or go
/// round) go through a name of their own first. `remade` are the columns removed and made again under their new names.
fn rename_order(plan: &Plan<'_>, remade: &[(usize, usize)]) -> Vec<(String, String)> {
    let kind = plan.kind;
    let (old, new) = (plan.old, plan.new);
    let mut pending: Vec<(String, String)> = plan
        .columns
        .pairs
        .iter()
        .filter(|(old_at, _)| !remade.iter().any(|(remade, _)| remade == old_at))
        .map(|(old_at, new_at)| (old.columns[*old_at].name.clone(), new.columns[*new_at].name.clone()))
        .filter(|(from, to)| from != to)
        .collect();
    // The names of the columns when the renames run : the ones removed are gone already.
    let mut taken: Vec<String> = old
        .columns
        .iter()
        .enumerate()
        .filter(|(at, _)| !plan.columns.dropped.contains(at) && !remade.iter().any(|(remade, _)| remade == at))
        .map(|(_, column)| column.name.clone())
        .collect();
    let mut order = Vec::with_capacity(pending.len());
    while !pending.is_empty() {
        let free = pending
            .iter()
            .position(|(from, to)| !taken.iter().any(|name| same_name(kind, name, to) && !same_name(kind, name, from)));
        let (at, to) = match free {
            Some(at) => (at, pending[at].1.clone()),
            None => {
                let from = pending[0].0.clone();
                let mut through = made(kind, &[&from, "renaming"]);
                let mut count = 1;
                while taken.iter().chain(pending.iter().map(|(_, to)| to)).any(|name| same_name(kind, name, &through)) {
                    count += 1;
                    through = made(kind, &[&from, "renaming", &count.to_string()]);
                }
                (0, through)
            }
        };
        let from = pending[at].0.clone();
        order.push((from.clone(), to.clone()));
        if let Some(name) = taken.iter_mut().find(|name| **name == from) {
            name.clone_from(&to);
        }
        if free.is_some() {
            pending.remove(at);
        } else {
            pending[at].0 = to;
        }
    }
    order
}

/// Whether an expression names a column : as a word of its own, quoted or not.
pub(crate) fn mentions(kind: Kind, expression: &str, name: &str) -> bool {
    // PostgreSQL tells names apart by their case; the others read them without it.
    let (text, wanted) = if kind == Kind::PostgreSql {
        (expression.to_owned(), name.to_owned())
    } else {
        (expression.to_lowercase(), name.to_lowercase())
    };
    let word = |character: Option<char>| {
        character.is_some_and(|character| character.is_alphanumeric() || character == '_' || character == '$')
    };
    let mut from = 0;
    while let Some(found) = text[from..].find(&wanted) {
        let at = from + found;
        let before = text[..at].chars().next_back();
        let after = text[at + wanted.len()..].chars().next();
        if !word(before) && !word(after) {
            return true;
        }
        from = at + wanted.len().max(1);
    }
    false
}

/// The unique key of an old column removed : a constraint, or an index.
fn drop_unique(plan: &Plan<'_>, table: &str, old_at: usize) -> String {
    let kind = plan.kind;
    let name = plan.unique_name_of_old(old_at);
    let constraint =
        plan.hidden.get(old_at).is_none_or(|hidden| hidden.unique_constraint || hidden.unique_name.is_none());
    if constraint {
        format!("ALTER TABLE {table} DROP CONSTRAINT {}", quote(kind, &name))
    } else if kind == Kind::PostgreSql {
        let schema = plan.new.schema.clone().or_else(|| kind.default_schema().map(str::to_owned));
        format!("DROP INDEX {}", qualified(kind, schema.as_deref(), &name))
    } else {
        format!("DROP INDEX {}", quote(kind, &name))
    }
}

// ── MongoDB ───────────────────────────────────────────────────────────────────────────────────────────────────────

fn mongo_commands(plan: &Plan<'_>) -> Vec<Document> {
    let (old, new) = (plan.old, plan.new);
    let mut commands = Vec::new();
    let mut collection = old.name.clone();
    if plan.renamed_table {
        commands.push(doc! {
            "renameCollection": format!("{}.{}", plan.database, old.name),
            "to": format!("{}.{}", plan.database, new.name),
            "dropTarget": false,
        });
        collection.clone_from(&new.name);
    }
    // MongoDB renames no index : one renamed is removed and made again under its new name.
    for at in plan.indexes.going().chain(plan.indexes.renamed.iter().map(|(old_at, _)| *old_at)) {
        commands.push(doc! { "dropIndexes": &collection, "index": plan.old_index_name(at) });
    }
    for old_at in &plan.unique_off {
        commands.push(doc! { "dropIndexes": &collection, "index": plan.unique_name_of_old(*old_at) });
    }
    // The checks of the fields are written again whole when one of them changes.
    let (old_options, new_options) = (&old.options, &new.options);
    let validator_changes = !plan.columns.added.is_empty()
        || !plan.columns.dropped.is_empty()
        || plan
            .deltas
            .iter()
            .any(|(old_at, new_at, delta)| delta.any() || old.columns[*old_at].name != new.columns[*new_at].name)
        || old_options.strict != new_options.strict
        || old.comment != new.comment;
    let mut modified = doc! { "collMod": &collection };
    if validator_changes {
        let validator = if new.columns.is_empty() && !new_options.strict && new.comment.is_none() {
            Document::new()
        } else {
            doc! { "$jsonSchema": mongo::json_schema(new) }
        };
        modified.insert("validator", validator);
    }
    if validator_changes || old_options.validation_level != new_options.validation_level {
        modified.insert("validationLevel", new_options.validation_level.as_deref().unwrap_or("strict"));
    }
    if validator_changes || old_options.validation_action != new_options.validation_action {
        modified.insert("validationAction", new_options.validation_action.as_deref().unwrap_or("error"));
    }
    if old_options.expire_after_seconds != new_options.expire_after_seconds {
        modified.insert(
            "expireAfterSeconds",
            new_options.expire_after_seconds.map_or_else(|| Bson::String("off".to_owned()), mongo::number),
        );
    }
    if new_options.capped
        && old_options.size != new_options.size
        && let Some(size) = new_options.size
    {
        modified.insert("cappedSize", mongo::number(size));
    }
    if new_options.capped && old_options.max != new_options.max {
        modified.insert("cappedMax", mongo::number(new_options.max.unwrap_or(0)));
    }
    if modified.len() > 1 {
        commands.push(modified);
    }
    // The documents follow their fields : a field renamed is renamed in each, a field removed is removed from each.
    let mut renames = Document::new();
    for (old_at, new_at) in &plan.columns.pairs {
        let (from, to) = (&old.columns[*old_at].name, &new.columns[*new_at].name);
        if from != to {
            renames.insert(from, to);
        }
    }
    let removed: Document = plan
        .columns
        .dropped
        .iter()
        .map(|old_at| (old.columns[*old_at].name.clone(), Bson::String(String::new())))
        .collect();
    // One update does both, and the checks of the collection do not run on it. The new ones (`collMod` came first)
    // refuse a document there is which does not meet them yet : a field it must have now and lacks, a value of a type
    // the field takes no more. The old ones refuse a field of a new name in a strict collection. A document meets the
    // new checks on its next change, as after any `collMod`.
    if !renames.is_empty() || !removed.is_empty() {
        let any: Vec<Document> =
            renames.keys().chain(removed.keys()).map(|field| doc! { field: { "$exists": true } }).collect();
        let mut change = Document::new();
        if !renames.is_empty() {
            change.insert("$rename", renames);
        }
        if !removed.is_empty() {
            change.insert("$unset", removed);
        }
        commands.push(doc! {
            "update": &collection,
            "updates": [{ "q": { "$or": any }, "u": change, "multi": true }],
            "bypassDocumentValidation": true,
        });
    }
    for at in plan.indexes.coming().chain(plan.indexes.renamed.iter().map(|(_, new_at)| *new_at)) {
        commands.push(doc! { "createIndexes": &collection, "indexes": [mongo::index_of(&new.indexes[at])] });
    }
    for new_at in &plan.unique_on {
        let key = doc! { &new.columns[*new_at].name: 1 };
        let name = mongo::default_index_name(&key);
        commands.push(doc! { "createIndexes": &collection, "indexes": [{ "key": key, "name": name, "unique": true }] });
    }
    commands
}

// ── The whole ─────────────────────────────────────────────────────────────────────────────────────────────────────

/// The statements which change a table from its design `old` (as [`crate::existing`] read it) into the design `new`
/// (as the panel edited it), what each change costs, or what is wrong with the new design. `database` is the
/// database of the table : a collection of MongoDB is renamed with it.
#[must_use]
pub fn table(kind: Kind, old: &Document, new: &Document, database: &str) -> Altered {
    let (old_table, _) = design::read(kind, old);
    let (mut new_table, mut issues) = design::read(kind, new);
    let renames = renames_of(kind, &old_table, &new_table, new);
    follow_renames(kind, &mut new_table, &renames, new);
    // What MongoDB says once of a collection there is : nothing is made twice.
    issues.extend(design::check(kind, &new_table).into_iter().filter(|issue| issue.path != "ifNotExists"));
    let plan = plan(kind, database, &old_table, &new_table, old, new, &mut issues);
    refused(&plan, old, &mut issues);
    referred(&plan, &mut issues);
    let changes = changes(&plan, &mut issues);
    if has_errors(&issues) {
        return Altered { generated: Generated { issues, ..Generated::default() }, changes };
    }
    let (statements, script) = match kind {
        Kind::MongoDb => {
            let commands = mongo_commands(&plan);
            (commands.iter().map(mongo::shell).collect(), mongo::script(&commands))
        }
        Kind::MySql | Kind::MariaDb => {
            let statements = mysql(&plan);
            let script = sql::script(&statements);
            (statements, script)
        }
        _ => {
            let statements = apart(&plan);
            let script = sql::script(&statements);
            (statements, script)
        }
    };
    Altered { generated: Generated { statements, script, issues }, changes }
}

/// The statements which remove a table : with what refers to it (`cascade`, PostgreSQL), and only when it
/// is there (`if_exists`). `database` names the database of a collection of MongoDB.
#[must_use]
pub fn drop_table(kind: Kind, schema: Option<&str>, name: &str, cascade: bool, if_exists: bool) -> Generated {
    let mut issues = Vec::new();
    if name.trim().is_empty() {
        issues.push(Issue::error("name", "Name the table to remove."));
        return Generated { issues, ..Generated::default() };
    }
    if kind == Kind::MongoDb {
        let command = doc! { "drop": name };
        return Generated { statements: vec![mongo::shell(&command)], script: mongo::script(&[command]), issues };
    }
    let table = qualified(kind, schema.filter(|schema| !schema.is_empty()), name);
    let exists = if if_exists { " IF EXISTS" } else { "" };
    let statement = match kind {
        Kind::PostgreSql if cascade => format!("DROP TABLE{exists} {table} CASCADE"),
        _ => format!("DROP TABLE{exists} {table}"),
    };
    if cascade && !matches!(kind, Kind::PostgreSql) {
        issues.push(Issue::warning(
            "cascade",
            format!(
                "{} removes no table which another refers to : the foreign keys of the others are removed first.",
                kind.label()
            ),
        ));
    }
    let statements = vec![statement];
    let script = sql::script(&statements);
    Generated { statements, script, issues }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::existing;

    /// A design as `existing` gives it : every item with the name it has on the server.
    fn as_read(mut design: Document) -> Document {
        design.insert("originalName", design.get_str("name").unwrap_or_default().to_owned());
        for list in ["columns", "indexes", "foreignKeys", "checks"] {
            if let Ok(items) = design.get_array_mut(list) {
                for item in items.iter_mut() {
                    if let Bson::Document(item) = item
                        && let Ok(name) = item.get_str("name").map(str::to_owned)
                    {
                        item.insert("originalName", name);
                    }
                }
            }
        }
        design
    }

    fn column_at<'a>(design: &'a mut Document, name: &str) -> &'a mut Document {
        design
            .get_array_mut("columns")
            .expect("columns")
            .iter_mut()
            .filter_map(Bson::as_document_mut)
            .find(|column| column.get_str("name").ok() == Some(name))
            .expect("the column")
    }

    fn orders() -> Document {
        as_read(doc! {
            "name": "orders",
            "columns": [
                { "name": "id", "type": "BIGINT", "primaryKey": true, "autoIncrement": true, "nullable": false },
                { "name": "email", "type": "VARCHAR", "length": 100, "nullable": false, "unique": true, "uniqueName": "email", "uniqueKind": "index" },
                { "name": "note", "type": "TEXT" },
                { "name": "total", "type": "DECIMAL", "precision": 12, "scale": 2 },
                { "name": "customer_id", "type": "INT" },
            ],
            "indexes": [{ "name": "ix_total", "columns": [{ "name": "total" }] }],
            "foreignKeys": [{ "name": "fk_customer", "columns": ["customer_id"], "refTable": "customers", "refColumns": ["id"] }],
            "checks": [{ "name": "ck_total", "expression": "total >= 0" }],
            "options": { "engine": "InnoDB" },
        })
    }

    fn statements_of(altered: &Altered) -> Vec<String> {
        assert!(!has_errors(&altered.generated.issues), "{:?}", altered.generated.issues);
        altered.generated.statements.clone()
    }

    #[test]
    fn an_unchanged_design_changes_nothing() {
        for kind in [Kind::MySql, Kind::PostgreSql] {
            let mut design = orders();
            if !kind.is_mysql() {
                design.insert("options", Document::new());
            }
            let altered = table(kind, &design, &design, "shop");
            assert!(statements_of(&altered).is_empty(), "{kind:?} : {:?}", altered.generated.statements);
            assert!(altered.changes.is_empty(), "{kind:?} : {:?}", altered.changes);
        }
    }

    #[test]
    fn mysql_changes_a_table_in_one_statement_and_puts_columns_where_they_go() {
        let old = orders();
        let mut new = old.clone();
        new.insert("name", "purchases");
        // `note` goes, `email` is longer, `total` is renamed `amount`, `paid` comes after `email`, `customer_id` moves
        // first.
        {
            let columns = new.get_array_mut("columns").expect("columns");
            columns.remove(2);
            let customer = columns.remove(3);
            columns.insert(0, customer);
            columns.insert(3, Bson::Document(doc! { "name": "paid", "type": "BOOLEAN", "nullable": false, "default": { "kind": "value", "value": "0" } }));
        }
        column_at(&mut new, "email").insert("length", 255);
        column_at(&mut new, "total").insert("name", "amount");
        new.insert("indexes", vec![doc! { "name": "ix_amount", "columns": [{ "name": "amount", "order": "DESC" }], "originalName": "ix_total" }]);
        new.insert("checks", Vec::<Document>::new());
        let altered = table(Kind::MySql, &old, &new, "shop");
        let statements = statements_of(&altered);
        assert_eq!(
            statements,
            [
                "RENAME TABLE `orders` TO `purchases`".to_owned(),
                "ALTER TABLE `purchases`
    DROP CHECK `ck_total`,
    DROP INDEX `ix_total`,
    DROP COLUMN `note`,
    MODIFY COLUMN `customer_id` INT NULL FIRST,
    MODIFY COLUMN `email` VARCHAR(255) NOT NULL,
    ADD COLUMN `paid` BOOLEAN NOT NULL DEFAULT FALSE AFTER `email`,
    CHANGE COLUMN `total` `amount` DECIMAL(12, 2) NULL,
    ADD INDEX `ix_amount` (`amount` DESC)"
                    .to_owned(),
            ]
        );
        let actions: Vec<(&str, &str)> = altered.changes.iter().map(|change| (change.what, change.action)).collect();
        assert!(actions.contains(&("table", "rename")) && actions.contains(&("column", "drop")), "{actions:?}");
        assert!(
            altered.generated.issues.iter().any(|issue| issue.message.contains("'note'")),
            "{:?}",
            altered.generated.issues
        );
        // A column which can not be NULL and has a default can be added to a table with rows.
        assert!(!altered.generated.issues.iter().any(|issue| issue.path.ends_with(".nullable")));
    }

    #[test]
    fn mysql_drops_foreign_keys_first_and_adds_them_last() {
        let old = orders();
        let mut new = old.clone();
        new.insert("foreignKeys", vec![doc! { "name": "fk_customer", "columns": ["customer_id"], "refTable": "customers", "refColumns": ["id"], "onDelete": "CASCADE", "originalName": "fk_customer" }]);
        column_at(&mut new, "email").insert("unique", false);
        let statements = statements_of(&table(Kind::MariaDb, &old, &new, "shop"));
        assert_eq!(statements, [
            "ALTER TABLE `orders`\n    DROP FOREIGN KEY `fk_customer`".to_owned(),
            "ALTER TABLE `orders`\n    DROP INDEX `email`".to_owned(),
            "ALTER TABLE `orders`\n    ADD CONSTRAINT `fk_customer` FOREIGN KEY (`customer_id`) REFERENCES `customers` (`id`) ON DELETE CASCADE".to_owned(),
        ]);
    }

    fn pg_orders() -> Document {
        as_read(doc! {
            "name": "orders", "schema": "sales", "originalSchema": "sales", "primaryKeyName": "orders_pkey",
            "columns": [
                { "name": "id", "type": "bigint", "primaryKey": true, "autoIncrement": true, "nullable": false, "identity": { "always": false } },
                { "name": "email", "type": "character varying", "length": 100, "nullable": true, "unique": true, "uniqueName": "orders_email_key", "uniqueKind": "constraint", "comment": "Who" },
                { "name": "state", "type": "text", "default": { "kind": "value", "value": "new" } },
                { "name": "total", "type": "integer" },
            ],
            "indexes": [{ "name": "ix_state", "columns": [{ "name": "state" }] }],
            "options": {},
        })
    }

    #[test]
    fn postgresql_changes_a_table_statement_by_statement() {
        let old = pg_orders();
        let mut new = old.clone();
        new.insert("schema", "shop");
        column_at(&mut new, "email").insert("nullable", false);
        column_at(&mut new, "email").remove("comment");
        column_at(&mut new, "state").insert("default", doc! { "kind": "expression", "value": "'draft'" });
        column_at(&mut new, "state").insert("name", "status");
        column_at(&mut new, "total").insert("type", "numeric");
        column_at(&mut new, "total").insert("precision", 12);
        column_at(&mut new, "total").insert("scale", 2);
        new.insert(
            "indexes",
            vec![doc! { "name": "ix_status", "columns": [{ "name": "status" }], "originalName": "ix_state" }],
        );
        new.get_array_mut("columns")
            .expect("columns")
            .push(Bson::Document(doc! { "name": "at", "type": "timestamp with time zone", "comment": "When" }));
        new.insert("comment", "All orders");
        let statements = statements_of(&table(Kind::PostgreSql, &old, &new, "db"));
        assert_eq!(
            statements,
            [
                "ALTER TABLE sales.orders SET SCHEMA shop",
                "ALTER TABLE shop.orders RENAME COLUMN state TO status",
                "ALTER TABLE shop.orders ALTER COLUMN email SET NOT NULL",
                "COMMENT ON COLUMN shop.orders.email IS NULL",
                "ALTER TABLE shop.orders ALTER COLUMN status SET DEFAULT 'draft'",
                "ALTER TABLE shop.orders ALTER COLUMN total TYPE numeric(12, 2) USING total::numeric(12, 2)",
                "ALTER TABLE shop.orders ADD COLUMN at timestamp with time zone",
                "COMMENT ON COLUMN shop.orders.at IS 'When'",
                "ALTER INDEX shop.ix_state RENAME TO ix_status",
                "COMMENT ON TABLE shop.orders IS 'All orders'",
            ]
        );
    }

    #[test]
    fn postgresql_takes_keys_away_by_their_names_and_makes_them_again() {
        let old = pg_orders();
        let mut new = old.clone();
        column_at(&mut new, "email").insert("unique", false);
        column_at(&mut new, "id").insert("primaryKey", false);
        column_at(&mut new, "total").insert("primaryKey", true);
        column_at(&mut new, "total").insert("nullable", false);
        column_at(&mut new, "id").insert("identity", doc! { "always": true, "start": 100 });
        new.insert("indexes", Vec::<Document>::new());
        let altered = table(Kind::PostgreSql, &old, &new, "db");
        let statements = statements_of(&altered);
        assert_eq!(
            statements,
            [
                "DROP INDEX sales.ix_state",
                "ALTER TABLE sales.orders DROP CONSTRAINT orders_email_key",
                "ALTER TABLE sales.orders DROP CONSTRAINT orders_pkey",
                "ALTER TABLE sales.orders ALTER COLUMN id SET GENERATED ALWAYS RESTART WITH 100",
                "ALTER TABLE sales.orders ALTER COLUMN total SET NOT NULL",
                "ALTER TABLE sales.orders ADD CONSTRAINT orders_pkey PRIMARY KEY (total)",
            ]
        );
        assert!(altered.generated.issues.iter().any(|issue| issue.path == "columns[3].nullable"));
    }

    #[test]
    fn a_collection_is_changed_with_its_validator_its_indexes_and_its_documents() {
        let old = as_read(doc! {
            "name": "users",
            "columns": [
                { "name": "email", "type": "string", "nullable": false, "unique": true, "uniqueName": "email_1", "uniqueKind": "index" },
                { "name": "age", "type": "int" },
                { "name": "nick", "type": "string" },
            ],
            "indexes": [{ "name": "ix_age", "columns": [{ "name": "age" }] }],
            "options": { "strict": true },
        });
        let mut new = old.clone();
        new.insert("name", "people");
        column_at(&mut new, "age").insert("name", "years");
        new.get_array_mut("columns").expect("columns").remove(2);
        new.insert(
            "indexes",
            vec![doc! { "name": "ix_age", "columns": [{ "name": "years" }], "originalName": "ix_age" }],
        );
        let altered = table(Kind::MongoDb, &old, &new, "shop");
        let statements = statements_of(&altered);
        assert!(
            statements[0].starts_with("db.adminCommand({") && statements[0].contains(r#""to": "shop.people""#),
            "{}",
            statements[0]
        );
        assert_eq!(statements[1], r#"db.getCollection("people").dropIndex("ix_age");"#);
        assert!(statements[2].starts_with("db.runCommand({\n  \"collMod\": \"people\""), "{}", statements[2]);
        assert!(statements[3].contains("\"$rename\": { \"age\": \"years\" }"), "{}", statements[3]);
        assert!(statements[3].contains("\"$unset\": { \"nick\": \"\" }"), "{}", statements[3]);
        // The documents there are may not meet the new checks yet : the update does not run them.
        assert!(statements[3].contains("\"bypassDocumentValidation\": true"), "{}", statements[3]);
        assert_eq!(statements[4], r#"db.getCollection("people").createIndex({ "years": 1 }, { "name": "ix_age" });"#);
        // What the script says is what runs.
        let read = mongo::parse(&altered.generated.script).expect("the script");
        assert_eq!(read.len(), 5);
        assert_eq!(read[0].command.get_str("renameCollection").ok(), Some("shop.users"));
        assert_eq!(read[3].command.get_bool("bypassDocumentValidation").ok(), Some(true));
        let mut capped = old.clone();
        capped.insert("options", doc! { "strict": true, "capped": true, "size": 1000 });
        assert!(has_errors(&table(Kind::MongoDb, &old, &capped, "shop").generated.issues));
    }

    #[test]
    fn a_collection_whose_validator_is_kept_changes_no_field() {
        let read = existing::collection("logs", &doc! { "options": { "validator": { "level": { "$gte": 1 } } } }, &[]);
        let mut new = read.design.clone();
        new.get_array_mut("columns").expect("columns").push(Bson::Document(doc! { "name": "at", "type": "date" }));
        let altered = table(Kind::MongoDb, &read.design, &new, "shop");
        assert!(altered.generated.issues.iter().any(|issue| issue.is_error() && issue.path == "columns"));
        let mut indexed = read.design.clone();
        indexed.insert("indexes", vec![doc! { "columns": [{ "name": "level" }] }]);
        assert!(!has_errors(&table(Kind::MongoDb, &read.design, &indexed, "shop").generated.issues));
    }

    #[test]
    fn two_items_which_say_they_were_one_are_refused() {
        let old = orders();
        let mut new = old.clone();
        let copy = column_at(&mut new, "note").clone();
        let mut copy = copy;
        copy.insert("name", "note_2");
        new.get_array_mut("columns").expect("columns").push(Bson::Document(copy));
        let altered = table(Kind::MySql, &old, &new, "shop");
        assert!(altered.generated.issues.iter().any(|issue| issue.is_error() && issue.path == "columns[5]"));
    }

    #[test]
    fn a_table_is_removed_the_way_each_database_removes_one() {
        assert_eq!(
            drop_table(Kind::PostgreSql, Some("sales"), "Orders", true, true).script,
            "DROP TABLE IF EXISTS sales.\"Orders\" CASCADE;\n"
        );
        assert_eq!(drop_table(Kind::MySql, None, "o", false, false).statements, ["DROP TABLE `o`"]);
        assert_eq!(
            drop_table(Kind::MongoDb, None, "users", false, false).statements,
            [r#"db.getCollection("users").drop();"#]
        );
        assert!(has_errors(&drop_table(Kind::MySql, None, " ", false, false).issues));
    }

    #[test]
    fn a_computed_column_is_made_again_around_a_change_of_the_type_it_reads() {
        let old = as_read(doc! {
            "name": "orders", "schema": "public", "originalSchema": "public",
            "columns": [
                { "name": "total", "type": "numeric", "precision": 12, "scale": 2 },
                { "name": "twice", "type": "numeric", "computed": { "expression": "total * 2", "stored": true } },
                { "name": "subtotal", "type": "integer" },
            ],
            "options": {},
        });
        let mut new = old.clone();
        column_at(&mut new, "total").insert("precision", 14);
        let statements = statements_of(&table(Kind::PostgreSql, &old, &new, "db"));
        assert_eq!(
            statements,
            [
                "ALTER TABLE public.orders DROP COLUMN twice",
                "ALTER TABLE public.orders ALTER COLUMN total TYPE numeric(14, 2)",
                "ALTER TABLE public.orders ADD COLUMN twice numeric GENERATED ALWAYS AS (total * 2) STORED",
            ]
        );
        assert!(mentions(Kind::PostgreSql, "\"total\" * 2", "total"));
        assert!(!mentions(Kind::PostgreSql, "subtotal * 2", "total"));
    }

    #[test]
    fn an_expression_follows_the_columns_a_design_renames() {
        let renames = [("qty".to_owned(), "quantity".to_owned()), ("price".to_owned(), "unit price".to_owned())];
        // Any case, quoted or not; not in a text, nor a call of a function.
        assert_eq!(
            follow(Kind::MySql, "QTY >= 0 AND `qty` < price AND qty('x') AND note = 'qty' AND x = \"qty\"", &renames),
            "`quantity` >= 0 AND `quantity` < `unit price` AND qty('x') AND note = 'qty' AND x = \"qty\""
        );
        // PostgreSQL reads a bare name in small letters, a quoted one as it is; a type after `::` is no column.
        assert_eq!(
            follow(Kind::PostgreSql, "Qty > 0 AND \"qty\" > 0 AND \"Qty\" > 0 AND price > total::qty", &renames),
            "quantity > 0 AND \"quantity\" > 0 AND \"Qty\" > 0 AND \"unit price\" > total::qty"
        );
        // Two columns which swap their names swap in it; numbers stay.
        let swap = [("a".to_owned(), "b".to_owned()), ("b".to_owned(), "a".to_owned())];
        assert_eq!(follow(Kind::PostgreSql, "a < b + 1e5", &swap), "b < a + 1e5");
        assert_eq!(follow(Kind::PostgreSql, "a < b", &[]), "a < b");
    }

    /// A design for each kind : a key, a quantity a check reads, a price, and a total computed from both.
    fn items_of(kind: Kind) -> Document {
        let name = |name: &str| name.to_owned();
        let (int, decimal) = if kind.is_mysql() { ("INT", "DECIMAL") } else { ("integer", "numeric") };
        let total = doc! { "name": name("total"), "computed": { "expression": format!("{} * {}", name("qty"), name("price")), "stored": true }, "type": decimal, "precision": 20, "scale": 2 };
        let mut design = as_read(doc! {
            "name": name("items"),
            "columns": [
                { "name": name("id"), "type": int, "primaryKey": true, "nullable": false },
                { "name": name("qty"), "type": int },
                { "name": name("price"), "type": decimal, "precision": 10, "scale": 2 },
                total,
            ],
            "checks": [{ "name": name("ck_qty"), "expression": format!("{} >= 0", name("qty")) }],
            "options": {},
        });
        if let Some(schema) = kind.default_schema() {
            design.insert("schema", schema);
            design.insert("originalSchema", schema);
        }
        design
    }

    #[test]
    fn a_column_a_check_and_a_computed_column_read_is_renamed_the_way_each_database_takes_it() {
        for kind in [Kind::MySql, Kind::MariaDb, Kind::PostgreSql] {
            let name = |name: &str| name.to_owned();
            let old = items_of(kind);
            let mut new = old.clone();
            column_at(&mut new, &name("qty")).insert("name", name("quantity"));
            let statements = statements_of(&table(kind, &old, &new, "shop"));
            match kind {
                // MySQL renames no such column : the check and the computed column are written again, in the same
                // statement.
                Kind::MySql => assert_eq!(
                    statements,
                    [
                        "ALTER TABLE `items`\n    DROP CHECK `ck_qty`,\n    CHANGE COLUMN `qty` `quantity` INT NULL,\n    MODIFY COLUMN `total` DECIMAL(20, 2) GENERATED ALWAYS AS (`quantity` * price) STORED NULL,\n    ADD CONSTRAINT `ck_qty` CHECK (`quantity` >= 0)"
                    ]
                ),
                // The others follow the rename in what reads the column.
                _ => assert_eq!(statements.len(), 1, "{kind:?} : {statements:#?}"),
            }
            // The design says the new name in what reads the column, as the server will.
            let altered = table(kind, &old, &new, "shop");
            assert!(!altered.changes.iter().any(|change| change.what == "check"), "{kind:?} : {:?}", altered.changes);
        }
    }

    #[test]
    fn what_the_table_had_follows_a_rename_and_what_the_person_adds_does_not() {
        let old = items_of(Kind::PostgreSql);
        // `qty` and `price` swap their names; a column `qty2` and a check of it come.
        let mut new = old.clone();
        column_at(&mut new, "qty").insert("name", "swap");
        column_at(&mut new, "price").insert("name", "qty");
        column_at(&mut new, "swap").insert("name", "price");
        new.get_array_mut("columns").expect("columns").push(Bson::Document(doc! { "name": "qty2", "type": "integer" }));
        new.get_array_mut("checks")
            .expect("checks")
            .push(Bson::Document(doc! { "name": "ck_qty2", "expression": "qty > 0" }));
        let altered = table(Kind::PostgreSql, &old, &new, "db");
        let statements = statements_of(&altered);
        // The check of the table and the computed column follow their columns, as PostgreSQL does : nothing is made again.
        assert!(
            !statements.iter().any(|statement| statement.contains("ck_qty ") || statement.contains("DROP COLUMN")),
            "{statements:#?}"
        );
        // The new check says what the person wrote : `qty` is the column of that name in the new design.
        assert!(
            statements.iter().any(|statement| statement.ends_with("ADD CONSTRAINT ck_qty2 CHECK (qty > 0)")),
            "{statements:#?}"
        );
        let mysql = table(
            Kind::MySql,
            &items_of(Kind::MySql),
            &{
                let mut new = items_of(Kind::MySql);
                column_at(&mut new, "qty").insert("name", "swap");
                column_at(&mut new, "price").insert("name", "qty");
                column_at(&mut new, "swap").insert("name", "price");
                new
            },
            "db",
        );
        let statements = statements_of(&mysql);
        assert!(statements[0].contains("ADD CONSTRAINT `ck_qty` CHECK (`price` >= 0)"), "{statements:#?}");
        assert!(statements[0].contains("GENERATED ALWAYS AS (`price` * `qty`)"), "{statements:#?}");
    }

    #[test]
    fn columns_which_swap_their_names_or_take_the_next_one_are_renamed_in_an_order_which_works() {
        let old = as_read(doc! {
            "name": "t", "schema": "public", "originalSchema": "public",
            "columns": [
                { "name": "a", "type": "integer" }, { "name": "b", "type": "integer" },
                { "name": "c", "type": "integer" }, { "name": "d", "type": "integer" },
            ],
            "options": {},
        });
        let mut new = old.clone();
        // `a` and `b` swap their names; `c` takes the name of `d`, which becomes `e`.
        for (from, to) in [("a", "x"), ("b", "a"), ("x", "b"), ("c", "x"), ("d", "e"), ("x", "d")] {
            column_at(&mut new, from).insert("name", to);
        }
        assert_eq!(
            statements_of(&table(Kind::PostgreSql, &old, &new, "db")),
            [
                "ALTER TABLE public.t RENAME COLUMN d TO e",
                "ALTER TABLE public.t RENAME COLUMN c TO d",
                "ALTER TABLE public.t RENAME COLUMN a TO a_renaming",
                "ALTER TABLE public.t RENAME COLUMN b TO a",
                "ALTER TABLE public.t RENAME COLUMN a_renaming TO b",
            ]
        );
    }

    #[test]
    fn mysql_and_mariadb_rename_a_check_and_a_foreign_key_by_making_them_again() {
        let old = orders();
        let mut new = old.clone();
        new.insert(
            "checks",
            vec![doc! { "name": "ck_amount", "expression": "total >= 0", "originalName": "ck_total" }],
        );
        new.insert(
            "foreignKeys",
            vec![doc! { "name": "fk_buyer", "columns": ["customer_id"], "refTable": "customers", "refColumns": ["id"], "originalName": "fk_customer" }],
        );
        assert_eq!(
            statements_of(&table(Kind::MySql, &old, &new, "shop")),
            [
                "ALTER TABLE `orders`\n    DROP CHECK `ck_total`,\n    ADD CONSTRAINT `ck_amount` CHECK (total >= 0)",
                "ALTER TABLE `orders`\n    DROP FOREIGN KEY `fk_customer`,\n    ADD CONSTRAINT `fk_buyer` FOREIGN KEY (`customer_id`) REFERENCES `customers` (`id`)",
            ]
        );
        let maria = statements_of(&table(Kind::MariaDb, &old, &new, "shop"));
        assert!(
            maria[0].contains("DROP CONSTRAINT `ck_total`") && maria[1].contains("DROP FOREIGN KEY `fk_customer`"),
            "{maria:?}"
        );
    }

    #[test]
    fn a_collection_changes_the_checks_of_a_field_and_makes_an_index_renamed_again() {
        let old = as_read(doc! {
            "name": "users",
            "columns": [{ "name": "role", "type": "string", "values": ["a", "b"] }, { "name": "age", "type": "int", "minimum": 0 }],
            "indexes": [{ "name": "ix_age", "columns": [{ "name": "age" }] }],
            "options": {},
        });
        for (field, key, value) in [
            ("role", "values", Bson::from(vec!["a", "b", "c"])),
            ("role", "pattern", Bson::from("^[a-z]$")),
            ("role", "length", Bson::Int64(1)),
            ("age", "minimum", Bson::Int32(1)),
            ("age", "maximum", Bson::Int32(150)),
        ] {
            let mut new = old.clone();
            column_at(&mut new, field).insert(key, value);
            let altered = table(Kind::MongoDb, &old, &new, "db");
            let statements = statements_of(&altered);
            assert!(statements.len() == 1 && statements[0].contains("collMod"), "{key} : {statements:?}");
            assert!(
                altered.changes.iter().any(|change| change.detail.contains("checks")),
                "{key} : {:?}",
                altered.changes
            );
        }
        let mut renamed = old.clone();
        renamed.insert(
            "indexes",
            vec![doc! { "name": "ix_years", "columns": [{ "name": "age" }], "originalName": "ix_age" }],
        );
        assert_eq!(
            statements_of(&table(Kind::MongoDb, &old, &renamed, "db")),
            [
                "db.getCollection(\"users\").dropIndex(\"ix_age\");",
                "db.getCollection(\"users\").createIndex({ \"age\": 1 }, { \"name\": \"ix_years\" });",
            ]
        );
    }

    #[test]
    fn what_other_tables_refer_to_is_not_removed_and_changed_only_where_the_database_takes_it() {
        for kind in [Kind::MySql, Kind::MariaDb, Kind::PostgreSql] {
            let name = |name: &str| name.to_owned();
            let (int, big, text) =
                if kind.is_mysql() { ("INT", "BIGINT", "VARCHAR") } else { ("integer", "bigint", "character varying") };
            let mut old = as_read(doc! {
                "name": name("teams"),
                "columns": [
                    { "name": name("id"), "type": int, "precision": 10, "primaryKey": true, "nullable": false, "referredBy": [{ "table": name("players"), "name": name("fk_players_team") }] },
                    { "name": name("code"), "type": text, "length": 10, "unique": true, "uniqueName": name("uq_teams_code"), "uniqueKind": "constraint", "referredBy": [{ "table": name("games"), "name": name("fk_games_team") }] },
                    { "name": name("label"), "type": text, "length": 10, "nullable": false },
                ],
                "options": {},
            });
            column_at(&mut old, &name("id")).remove("precision");
            let issues = |change: &dyn Fn(&mut Document)| {
                let mut new = old.clone();
                change(&mut new);
                table(kind, &old, &new, "db").generated.issues
            };
            let refused = |found: &[Issue], path: &str| {
                found
                    .iter()
                    .any(|issue| issue.is_error() && issue.path == path && issue.message.contains("referred to"))
            };
            let removed = issues(&|new| {
                new.get_array_mut("columns").expect("columns").remove(0);
            });
            assert!(refused(&removed, "columns"), "{kind:?} : {removed:?}");
            let key_moved = issues(&|new| {
                column_at(new, &name("id")).insert("primaryKey", false);
                column_at(new, &name("label")).insert("primaryKey", true);
            });
            assert!(refused(&key_moved, "primaryKeyName"), "{kind:?} : {key_moved:?}");
            let not_unique = issues(&|new| {
                column_at(new, &name("code")).insert("unique", false);
            });
            assert!(refused(&not_unique, "columns[1].unique"), "{kind:?} : {not_unique:?}");
            let retyped = issues(&|new| {
                column_at(new, &name("id")).insert("type", big);
            });
            let said = retyped
                .iter()
                .find(|issue| issue.path == "columns[0].type" && issue.message.contains("referred to"))
                .map(|issue| issue.level);
            let wanted = match kind {
                Kind::MariaDb => Some(crate::Level::Error),
                Kind::MySql => Some(crate::Level::Warning),
                _ => None,
            };
            assert_eq!(said, wanted, "{kind:?} : {retyped:?}");
            // A rename is what every database does : the keys of the others follow.
            let renamed = issues(&|new| {
                column_at(new, &name("id")).insert("name", name("team_no"));
                new.insert("name", name("crews"));
            });
            assert!(!renamed.iter().any(|issue| issue.message.contains("referred to")), "{kind:?} : {renamed:?}");
        }
    }

    #[test]
    fn the_columns_which_keep_their_order_are_the_longest_run() {
        assert_eq!(kept_in_order(&[0, 1, 2]), [true, true, true]);
        assert_eq!(kept_in_order(&[3, 0, 1, 2]), [false, true, true, true]);
        assert_eq!(kept_in_order(&[]), Vec::<bool>::new());
    }
}
