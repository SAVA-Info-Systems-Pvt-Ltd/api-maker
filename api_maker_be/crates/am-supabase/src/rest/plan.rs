//! The plan of a read : the levels of a `select` (the table of the request, then each embedded table), checked as
//! PostgREST checks them, and the `SELECT` they make.
//!
//! A level gives its own columns first, then its embedded tables. An embedded table is a lateral join : the row of a
//! to-one relationship as an object, the rows of a to-many one as a list. A spread (`...projects(name)`) puts what it
//! gives into the level above : values for a to-one relationship, a list for each key for a to-many one.
//!
//! With an aggregate (`amount.sum()`), what else a level gives is what its rows are grouped by. The aggregate of a spread
//! to-one table is made by the level which spreads it, over the rows of that level (`done,...projects(budget.sum())` :
//! the budgets of the projects of the tasks, done or not).
//!
//! Every name a request gives (a filter, an order, a range of an embedded table) has to be one of its `select` : one
//! which is not is refused (`PGRST108`), never left out, for what it left out would be a filter of a `DELETE`.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::fmt::Write as _;

use super::build::{Statement, condition_sql, direction_sql, field_sql};
use super::error::ApiError;
use super::schema::{Cardinality, Relationship, SchemaCache, Table};
use super::{Aggregate, Condition, Embed, Field, Join, Level, Logic, Operator, OrderTerm, Query, SelectItem, Value};
use crate::ident::{qualified, quote};

/// How a level hands over what it gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// The table of the request.
    Root,
    /// An embedded table : one key of the level above holds its row or its rows.
    Embedded,
    /// `...projects(name)` of a to-one relationship : its keys are keys of the level above.
    SpreadOne,
    /// `...tasks(title)` of a to-many relationship : each of its keys is a list in the level above.
    SpreadMany,
}

/// What a key of a level is.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    /// A value : `group` stands for it in `GROUP BY`, when an aggregate stands beside it.
    Value { group: String },
    /// An aggregate of the rows of the level.
    Aggregate,
    /// The values of an aggregate a level above makes ([`Lifted`]).
    Lifted,
}

/// A key a level gives.
#[derive(Debug, Clone)]
struct Given {
    /// Its SQL.
    sql: String,
    /// What follows `AS` ; none when PostgreSQL gives it its name by itself.
    alias: Option<String>,
    /// Its name.
    name: String,
    kind: Kind,
}

/// An aggregate of a spread to-one table : the first level above which is no such spread makes it.
#[derive(Debug, Clone)]
struct Lifted {
    function: Aggregate,
    answer_cast: Option<String>,
    /// The key of its values in the level below, and of the aggregate in the level which makes it.
    name: String,
}

/// What a level is read from.
#[derive(Debug, Clone)]
pub(super) struct Source {
    /// What its columns are reached by : `"public"."tasks"`, `"tasks_1"`.
    pub reference: String,
    /// What its whole row is named by : `"tasks"`, `"tasks_1"`.
    pub row: String,
    /// Its `FROM`.
    pub from: String,
    /// Its columns which hold JSON.
    pub json: BTreeSet<String>,
}

/// The columns of a table which hold JSON.
fn json_columns(table: &Table) -> BTreeSet<String> {
    table
        .columns
        .iter()
        .filter(|column| matches!(column.data_type.as_str(), "json" | "jsonb"))
        .map(|column| column.name.clone())
        .collect()
}

impl Source {
    /// A table under its own name.
    pub(super) fn of_table(table: &Table) -> Self {
        let name = qualified(&table.schema, &table.name);
        Self { reference: name.clone(), row: quote(&table.name), from: name, json: json_columns(table) }
    }

    /// Something which is read under a name (`pgrst_source AS "tasks"`), whose rows are of a table.
    pub(super) fn named(from: &str, alias: &str, table: &Table) -> Self {
        let alias = quote(alias);
        Self {
            reference: alias.clone(),
            row: alias.clone(),
            from: format!("{from} AS {alias}"),
            json: json_columns(table),
        }
    }
}

/// An embedded table of a level.
struct Child {
    node: Node,
    /// The name of its join, not quoted.
    join: String,
    /// The name the filters and orders of the level above know it by : its alias, else its name.
    known_as: String,
    to_one: bool,
    /// `!inner` : a row without one of it goes.
    inner: bool,
    /// Nothing of it is asked for (`projects()`) : it is there for its filters.
    empty: bool,
    /// The conditions which tie its rows to a row of the level above.
    ties: Vec<String>,
}

/// A level of a read.
pub(super) struct Node {
    source: Source,
    place: Place,
    given: Vec<Given>,
    lifted: Vec<Lifted>,
    level: Level,
    children: Vec<Child>,
    /// Its order, each term as SQL : what is ordered, then its direction.
    order: Vec<(String, String)>,
}

/// The plan of a read, and the values of its statement.
pub(super) struct Planner<'a> {
    cache: &'a SchemaCache,
    schema: &'a str,
    /// The filters, order and range of each level, by the place of each embedded table among the items of its level.
    levels: Vec<(Vec<usize>, Level)>,
    /// Aggregate functions are allowed.
    aggregates: bool,
    /// An aggregate which can not be made : said once every name of the request was found, as PostgREST says it.
    refused: Option<ApiError>,
    pub statement: Statement,
}

/// The place of the embedded table a path names : the first one of each level with this alias or this name. One named
/// by its name while it has an alias is noted in `renamed` (name, alias) : PostgREST warns of it.
fn place_of(
    select: &[SelectItem],
    path: &[String],
    renamed: &mut Vec<(String, String)>,
) -> Result<Vec<usize>, ApiError> {
    let mut items = select;
    let mut places = Vec::with_capacity(path.len());
    for step in path {
        let found = items.iter().enumerate().find_map(|(at, item)| match item {
            SelectItem::Embed(embed) if embed.alias.as_ref() == Some(step) || embed.name == *step => Some((at, embed)),
            _ => None,
        });
        let Some((at, embed)) = found else { return Err(ApiError::not_embedded(step)) };
        if let Some(alias) = embed.alias.as_ref().filter(|alias| *alias != step) {
            renamed.push((step.clone(), alias.clone()));
        }
        places.push(at);
        items = &embed.select;
    }
    Ok(places)
}

/// Whether a `select` holds an aggregate, in any of its levels.
pub(super) fn has_aggregates(select: &[SelectItem]) -> bool {
    select.iter().any(|item| match item {
        SelectItem::Aggregate { .. } => true,
        SelectItem::Embed(embed) => has_aggregates(&embed.select),
        SelectItem::Star | SelectItem::Column { .. } => false,
    })
}

/// Whether nothing is asked of an embedded table, nor of the ones it embeds.
fn is_empty(embed: &Embed) -> bool {
    embed.select.iter().all(|item| matches!(item, SelectItem::Embed(inner) if is_empty(inner)))
}

/// A value with its cast. The cast is words only ([`super::parse`]).
fn cast_sql(sql: &str, cast: Option<&String>) -> String {
    cast.map_or_else(|| sql.to_owned(), |cast| format!("CAST( {sql} AS {cast} )"))
}

fn aggregate_sql(function: Aggregate, value: &str, answer_cast: Option<&String>) -> String {
    cast_sql(&format!("{}({value})", function.sql()), answer_cast)
}

impl<'a> Planner<'a> {
    /// The plan of a request : each of its filters, orders and ranges is of a table it embeds.
    ///
    /// # Errors
    ///
    /// `PGRST108` for one which is not.
    pub(super) fn new(
        cache: &'a SchemaCache,
        schema: &'a str,
        query: &'a Query,
        aggregates: bool,
    ) -> Result<Self, ApiError> {
        let mut levels: Vec<(Vec<usize>, Level)> = Vec::with_capacity(query.levels.len());
        let mut renamed = Vec::new();
        for (path, level) in &query.levels {
            let place = place_of(&query.select, path, &mut renamed)?;
            // `projects.name=…` and `project.name=…` are the same level when `project` is an alias of `projects`.
            match levels.iter_mut().find(|(found, _)| *found == place) {
                Some((_, found)) => {
                    found.filters.extend(level.filters.iter().cloned());
                    found.order.extend(level.order.iter().cloned());
                    found.limit = level.limit.or(found.limit);
                    found.offset = level.offset.or(found.offset);
                }
                None => levels.push((place, level.clone())),
            }
        }
        let statement = Statement { renamed, ..Statement::default() };
        Ok(Self { cache, schema, levels, aggregates, refused: None, statement })
    }

    /// The level of a place.
    fn level_at(&self, place: &[usize]) -> Level {
        self.levels.iter().find(|(found, _)| found == place).map(|(_, level)| level.clone()).unwrap_or_default()
    }

    /// The level of the table of the request.
    pub(super) fn root_level(&self) -> Level {
        self.level_at(&[])
    }

    /// Plans the table of a request. `expand` : `*` is written column by column (what it is read from has more columns
    /// than the table).
    ///
    /// # Errors
    ///
    /// `PGRST200`, `PGRST201` for an embedded table which can not be joined, `PGRST108` and `PGRST118` for an order by
    /// one, `PGRST123` for an aggregate which is not allowed, `PGRST127` for one which is not done.
    pub(super) fn root(
        &mut self,
        table: &'a Table,
        source: Source,
        select: &'a [SelectItem],
        expand: bool,
    ) -> Result<Node, ApiError> {
        const ALL: &[SelectItem] = &[SelectItem::Star];
        let select = if select.is_empty() { ALL } else { select };
        let root = self.node(table, source, select, &[], Place::Root, expand)?;
        if !self.aggregates && has_aggregates(select) {
            return Err(ApiError::aggregates_not_allowed());
        }
        self.refused.take().map_or(Ok(root), Err)
    }

    /// Plans a level : its embedded tables, what it gives, its order.
    fn node(
        &mut self,
        table: &'a Table,
        source: Source,
        select: &'a [SelectItem],
        place: &[usize],
        kind: Place,
        expand: bool,
    ) -> Result<Node, ApiError> {
        let mut children = Vec::new();
        for (at, item) in select.iter().enumerate() {
            if let SelectItem::Embed(embed) = item {
                children.push(self.child(table, &source, embed, place, at)?);
            }
        }
        // The columns of `*` are named one by one where the row is not given as it is : grouped by, or spread.
        let expand = expand
            || !matches!(kind, Place::Root | Place::Embedded)
            || select.iter().any(|item| matches!(item, SelectItem::Aggregate { .. }))
            || children.iter().any(|child| !child.node.lifted.is_empty());
        let mut given = Vec::new();
        let mut lifted = Vec::new();
        for item in select {
            match item {
                SelectItem::Star if !expand => given.push(Given {
                    sql: format!("{}.*", source.reference),
                    alias: None,
                    name: "*".to_owned(),
                    kind: Kind::Value { group: format!("{}.*", source.reference) },
                }),
                SelectItem::Star => {
                    given.extend(table.columns.iter().map(|column| {
                        Given::value(field_sql(&source, &Field::named(&column.name)), None, &column.name)
                    }));
                }
                // A column the table does not have is PostgreSQL's to say (`column tasks.nope does not exist`, 42703), as
                // under PostgREST ; `count` alone is the number of rows the same way (`"tasks"."count"` is PostgreSQL's
                // own way to write `count("tasks")` when no column has that name).
                SelectItem::Column { field, alias, cast } => {
                    let sql = field_sql(&source, field);
                    let alias = alias.clone().or_else(|| field.json_name().map(str::to_owned));
                    let name = alias.clone().unwrap_or_else(|| field.name.clone());
                    let group = alias.as_ref().map_or_else(|| sql.clone(), |alias| quote(alias));
                    given.push(Given { sql: cast_sql(&sql, cast.as_ref()), alias, name, kind: Kind::Value { group } });
                }
                SelectItem::Aggregate { function, field, cast, answer_cast, alias } => {
                    let value = field.as_ref().map(|field| cast_sql(&field_sql(&source, field), cast.as_ref()));
                    let name = alias.clone().unwrap_or_else(|| function.name().to_owned());
                    match kind {
                        Place::Root | Place::Embedded => {
                            let value = value.unwrap_or_else(|| format!("{}.*", source.reference));
                            given.push(Given {
                                sql: aggregate_sql(*function, &value, answer_cast.as_ref()),
                                alias: alias.clone(),
                                name,
                                kind: Kind::Aggregate,
                            });
                        }
                        Place::SpreadOne => {
                            given.push(Given {
                                sql: value.unwrap_or_else(|| source.row.clone()),
                                alias: Some(name.clone()),
                                name: name.clone(),
                                kind: Kind::Lifted,
                            });
                            lifted.push(Lifted { function: *function, answer_cast: answer_cast.clone(), name });
                        }
                        Place::SpreadMany => self.refuse_spread_aggregate(),
                    }
                }
                SelectItem::Embed(_) => {}
            }
        }
        for child in &children {
            self.give_child(child, kind, &mut given, &mut lifted);
        }
        let level = self.level_at(place);
        let order = order_of(table, &source, &children, &level.order)?;
        Ok(Node { source, place: kind, given, lifted, level, children, order })
    }

    /// What a level gives of one of its embedded tables.
    fn give_child(&mut self, child: &Child, kind: Place, given: &mut Vec<Given>, lifted: &mut Vec<Lifted>) {
        let join = quote(&child.join);
        match child.node.place {
            Place::Root | Place::Embedded => {
                if child.empty {
                    return;
                }
                let sql = if child.to_one {
                    format!("row_to_json({join}.*)::jsonb")
                } else {
                    format!("COALESCE( {join}.{join}, '[]')")
                };
                given.push(Given {
                    sql,
                    alias: Some(child.known_as.clone()),
                    name: child.known_as.clone(),
                    kind: Kind::Value { group: quote(&child.known_as) },
                });
            }
            Place::SpreadOne | Place::SpreadMany => {
                for key in &child.node.given {
                    let sql = format!("{join}.{}", quote(&key.name));
                    if key.kind != Kind::Lifted {
                        given.push(Given::value(sql, None, &key.name));
                        continue;
                    }
                    let Some(made) = child.node.lifted.iter().find(|made| made.name == key.name) else { continue };
                    match kind {
                        Place::Root | Place::Embedded => given.push(Given {
                            sql: aggregate_sql(made.function, &sql, made.answer_cast.as_ref()),
                            alias: Some(key.name.clone()),
                            name: key.name.clone(),
                            kind: Kind::Aggregate,
                        }),
                        Place::SpreadOne => {
                            given.push(Given { sql, alias: None, name: key.name.clone(), kind: Kind::Lifted });
                            lifted.push(made.clone());
                        }
                        Place::SpreadMany => self.refuse_spread_aggregate(),
                    }
                }
            }
        }
    }

    /// An aggregate in a spread of a to-many relationship : PostgREST does not do it either.
    fn refuse_spread_aggregate(&mut self) {
        self.refused.get_or_insert_with(|| {
            ApiError::not_implemented("Aggregates are not implemented for one-to-many or many-to-many spreads.")
        });
    }

    /// Plans an embedded table of a level.
    fn child(
        &mut self,
        table: &'a Table,
        source: &Source,
        embed: &'a Embed,
        place: &[usize],
        at: usize,
    ) -> Result<Child, ApiError> {
        let cache = self.cache;
        let relationship = cache.relationship(self.schema, &table.name, &embed.name, embed.hint.as_deref())?;
        let (schema, name) = &relationship.foreign_table;
        let foreign = cache.table(schema, name).ok_or_else(|| ApiError::unknown_table(schema, name))?;
        let depth = place.len() + 1;
        let known_as = embed.alias.clone().unwrap_or_else(|| embed.name.clone());
        let join = format!("{}_{known_as}_{depth}", table.name);
        let (child_source, ties) = joined(table, source, foreign, relationship, depth);
        let to_one = relationship.is_to_one();
        let kind = match (embed.spread, to_one) {
            (false, _) => Place::Embedded,
            (true, true) => Place::SpreadOne,
            (true, false) => Place::SpreadMany,
        };
        let mut deeper = place.to_vec();
        deeper.push(at);
        let node = self.node(foreign, child_source, &embed.select, &deeper, kind, false)?;
        Ok(Child { node, join, known_as, to_one, inner: embed.join == Some(Join::Inner), empty: is_empty(embed), ties })
    }

    /// The `SELECT` of the table of a request. `most` : the most rows of it.
    pub(super) fn render(&mut self, root: &Node, most: Option<u64>) -> String {
        self.select_sql(root, &[], limit_of(&root.level, most), &[])
    }

    /// The `SELECT` of a level. `extra` : more keys, for the join around it.
    fn select_sql(&mut self, node: &Node, ties: &[String], limit: Option<u64>, extra: &[String]) -> String {
        let mut keys: Vec<String> = node.given.iter().map(Given::written).collect();
        if keys.is_empty() && node.children.is_empty() {
            keys.push(format!("{}.*", node.source.reference));
        }
        keys.extend_from_slice(extra);
        let mut sql = format!("SELECT {} FROM {}", keys.join(", "), node.source.from);
        for child in &node.children {
            sql.push(' ');
            let join = self.join_sql(child);
            sql.push_str(&join);
        }
        let conditions = self.conditions(node, ties, false);
        if !conditions.is_empty() {
            let _ = write!(sql, " WHERE {}", conditions.join(" AND "));
        }
        if node.given.iter().any(|key| key.kind == Kind::Aggregate) {
            let groups: Vec<&str> = node
                .given
                .iter()
                .filter_map(|key| match &key.kind {
                    Kind::Value { group } => Some(group.as_str()),
                    Kind::Aggregate | Kind::Lifted => None,
                })
                .collect();
            if !groups.is_empty() {
                let _ = write!(sql, " GROUP BY {}", groups.join(", "));
            }
        }
        if !node.order.is_empty() {
            let terms: Vec<String> = node.order.iter().map(|(what, direction)| format!("{what}{direction}")).collect();
            let _ = write!(sql, " ORDER BY {}", terms.join(", "));
        }
        sql.push_str(&limit_offset(limit, node.level.offset));
        sql
    }

    /// The join of an embedded table : one row of it, or one row which holds all of them.
    fn join_sql(&mut self, child: &Child) -> String {
        let join = quote(&child.join);
        let kind = if child.inner { "INNER" } else { "LEFT" };
        if child.to_one {
            let rows = self.select_sql(&child.node, &child.ties, child.node.level.limit, &[]);
            return format!("{kind} JOIN LATERAL ( {rows} ) AS {join} ON TRUE");
        }
        let on = if child.inner { format!("{join} IS NOT NULL") } else { "TRUE".to_owned() };
        let mut keys = format!("json_agg({join})::jsonb AS {join}");
        let mut extra = Vec::new();
        if child.node.place == Place::SpreadMany {
            // Each key is a list of its own, in the order of the rows : what orders them goes along with them.
            let mut terms = Vec::new();
            for (at, (what, direction)) in child.node.order.iter().enumerate() {
                let name = quote(&format!("{}_order_{}", child.join, at + 1));
                extra.push(format!("{what} AS {name}"));
                terms.push(format!("{join}.{name}{direction}"));
            }
            let order = if terms.is_empty() { String::new() } else { format!(" ORDER BY {}", terms.join(", ")) };
            for key in &child.node.given {
                let name = quote(&key.name);
                let _ = write!(keys, ", COALESCE(json_agg({join}.{name}{order}), '[]')::jsonb AS {name}");
            }
        }
        let rows = self.select_sql(&child.node, &child.ties, child.node.level.limit, &extra);
        format!("{kind} JOIN LATERAL ( SELECT {keys} FROM ( {rows} ) AS {join} ) AS {join} ON {on}")
    }

    /// The conditions of a level : what ties it to the level above, then its filters. `counting` : for a level which is
    /// counted, where its embedded tables are not joined.
    fn conditions(&mut self, node: &Node, ties: &[String], counting: bool) -> Vec<String> {
        let mut conditions = ties.to_vec();
        for logic in &node.level.filters {
            conditions.push(self.logic(&node.source, &node.children, logic, counting));
        }
        conditions
    }

    /// A filter as SQL on `source`, whose embedded tables are `children`.
    fn logic(&mut self, source: &Source, children: &[Child], logic: &Logic, counting: bool) -> String {
        match logic {
            Logic::Condition(condition) => {
                if let Some(child) = no_rows_of(children, condition) {
                    return if counting {
                        let rows = self.count_sql(&child.node, &child.ties);
                        format!("{}EXISTS ( {rows} )", if condition.negated { "" } else { "NOT " })
                    } else {
                        let not = if condition.negated { "" } else { "NOT " };
                        format!("{} IS {not}DISTINCT FROM NULL", quote(&child.join))
                    };
                }
                condition_sql(&mut self.statement, source, condition)
            }
            Logic::Tree { or, negated, items } => {
                let parts: Vec<String> =
                    items.iter().map(|item| self.logic(source, children, item, counting)).collect();
                let joined = if parts.is_empty() {
                    if *or { "FALSE".to_owned() } else { "TRUE".to_owned() }
                } else {
                    parts.join(if *or { " OR " } else { " AND " })
                };
                format!("{}({joined})", if *negated { "NOT " } else { "" })
            }
        }
    }

    /// The filters of the table of a request, as SQL on it, for a statement which is no read (`DELETE FROM … WHERE`).
    pub(super) fn filters(&mut self, table: &Table) -> Vec<String> {
        let source = Source::of_table(table);
        let level = self.root_level();
        level.filters.iter().map(|logic| self.logic(&source, &[], logic, false)).collect()
    }

    /// The `SELECT` which gives one row for each row of the table of a request, its range and its embedded tables aside.
    pub(super) fn count(&mut self, root: &Node) -> String {
        self.count_sql(root, &[])
    }

    fn count_sql(&mut self, node: &Node, ties: &[String]) -> String {
        let mut conditions = self.conditions(node, ties, true);
        for child in node.children.iter().filter(|child| child.inner) {
            let rows = self.count_sql(&child.node, &child.ties);
            conditions.push(format!("EXISTS ( {rows} )"));
        }
        let mut sql = format!("SELECT 1 FROM {}", node.source.from);
        if !conditions.is_empty() {
            let _ = write!(sql, " WHERE {}", conditions.join(" AND "));
        }
        sql
    }
}

/// The most rows of a level : the ones asked for, `most` at most.
fn limit_of(level: &Level, most: Option<u64>) -> Option<u64> {
    match (level.limit, most) {
        (Some(asked), Some(most)) => Some(asked.min(most)),
        (asked, most) => asked.or(most),
    }
}

fn limit_offset(limit: Option<u64>, offset: Option<u64>) -> String {
    let limit = limit.map(|limit| format!(" LIMIT {limit}")).unwrap_or_default();
    let offset = offset.filter(|offset| *offset > 0).map(|offset| format!(" OFFSET {offset}")).unwrap_or_default();
    limit + &offset
}

/// The range of the table of a request as SQL. `most` : the most rows of it.
pub(super) fn range_sql(level: &Level, most: Option<u64>) -> String {
    limit_offset(limit_of(level, most), level.offset)
}

impl Node {
    /// The rows in the order of a column of what they are read from.
    pub(super) fn ordered_by(mut self, column: &str) -> Self {
        self.order = vec![(format!("{}.{}", self.source.reference, quote(column)), String::new())];
        self
    }

    /// The rows of a write read back : all of them, its filters and range are the ones of the write.
    pub(super) fn of_every_row(mut self) -> Self {
        self.level.filters.clear();
        self.level.limit = None;
        self.level.offset = None;
        self
    }
}

impl Given {
    /// A value which is grouped by what it is.
    fn value(sql: String, alias: Option<String>, name: &str) -> Self {
        Self { kind: Kind::Value { group: sql.clone() }, sql, alias, name: name.to_owned() }
    }

    /// It in a `SELECT`.
    fn written(&self) -> String {
        match &self.alias {
            Some(alias) => format!("{} AS {}", self.sql, quote(alias)),
            None => self.sql.clone(),
        }
    }
}

/// The embedded table whose rows a condition asks for or against : `projects=is.null`, `tasks=not.is.null`.
fn no_rows_of<'n>(children: &'n [Child], condition: &Condition) -> Option<&'n Child> {
    let asks = condition.field.json_path.is_empty()
        && condition.operator == Operator::Is
        && condition.value == Value::One("null".to_owned());
    if !asks {
        return None;
    }
    children.iter().find(|child| child.known_as == condition.field.name)
}

/// The order of a level : by its own columns, or by the ones of a to-one embedded table (`order=projects(name)`).
fn order_of(
    table: &Table,
    source: &Source,
    children: &[Child],
    order: &[OrderTerm],
) -> Result<Vec<(String, String)>, ApiError> {
    order
        .iter()
        .map(|term| {
            let source = match &term.relation {
                None => Cow::Borrowed(source),
                Some(relation) => {
                    let child = children
                        .iter()
                        .find(|child| child.known_as == *relation)
                        .ok_or_else(|| ApiError::not_embedded(relation))?;
                    if !child.to_one {
                        return Err(ApiError::order_not_to_one(&table.name, relation));
                    }
                    Cow::Owned(Source { reference: quote(&child.join), ..child.node.source.clone() })
                }
            };
            Ok((field_sql(&source, &term.field), direction_sql(term)))
        })
        .collect()
}

/// What an embedded table is read from, and the conditions which tie its rows to a row of the level above.
fn joined(
    table: &Table,
    source: &Source,
    foreign: &Table,
    relationship: &Relationship,
    depth: usize,
) -> (Source, Vec<String>) {
    let alias = format!("{}_{depth}", foreign.name);
    let column = |reference: &str, name: &str| format!("{reference}.{}", quote(name));
    match &relationship.cardinality {
        Cardinality::ManyToMany(junction) => {
            let between = qualified(&junction.schema, &junction.name);
            // Under its own name, unless the level above is the same table.
            let mut own = if foreign.oid == table.oid {
                Source::named(&qualified(&foreign.schema, &foreign.name), &alias, foreign)
            } else {
                Source::of_table(foreign)
            };
            own.from = format!("{}, {between}", own.from);
            let ties = junction
                .columns_target
                .iter()
                .map(|(target, through)| (own.reference.clone(), target, through))
                .chain(junction.columns_source.iter().map(|(from, through)| (source.reference.clone(), from, through)))
                .map(|(reference, name, through)| {
                    format!("{} = {}", column(&between, through), column(&reference, name))
                })
                .collect();
            (own, ties)
        }
        Cardinality::Computed { function, .. } => {
            // The function of the table takes the row of the level above, as a row of the table.
            let from = format!(
                "{}({}::{})",
                qualified(&function.0, &function.1),
                source.row,
                qualified(&table.schema, &table.name)
            );
            (Source::named(&from, &alias, foreign), Vec::new())
        }
        Cardinality::ManyToOne | Cardinality::OneToMany | Cardinality::OneToOne { .. } => {
            let own = Source::named(&qualified(&foreign.schema, &foreign.name), &alias, foreign);
            let ties = relationship
                .columns
                .iter()
                .map(|(from, to)| format!("{} = {}", column(&own.reference, to), column(&source.reference, from)))
                .collect();
            (own, ties)
        }
    }
}
