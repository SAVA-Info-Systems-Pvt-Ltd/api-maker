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
//!
//! The statement is PostgREST's own, part by part in its order : where PostgreSQL refuses one (a name which is not there,
//! or not clear), it says the same of both.

use std::fmt::Write as _;

use super::build::{Statement, condition_sql, direction_sql, field_sql, path_sql};
use super::error::ApiError;
use super::schema::{Cardinality, Column, Relationship, SchemaCache, Table};
use super::{
    Aggregate, Condition, Embed, Field, Join, Logic, Operator, OrderTerm, Query, Range, SelectItem, Value, parse,
};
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
pub(super) struct Source<'a> {
    /// What its columns are reached by : `"public"."tasks"`, `"tasks_1"`.
    pub reference: String,
    /// What its whole row is named by : `"tasks"`, `"tasks_1"`.
    pub row: String,
    /// Its `FROM`.
    pub from: String,
    /// The table its rows are of.
    table: &'a Table,
    /// Whether that is one PostgREST knows the columns of. The rows a function names the columns of itself are not.
    known: bool,
    cache: &'a SchemaCache,
}

impl<'a> Source<'a> {
    /// A table under its own name.
    pub(super) fn of_table(cache: &'a SchemaCache, table: &'a Table) -> Self {
        let name = qualified(&table.schema, &table.name);
        Self { reference: name.clone(), row: quote(&table.name), from: name, table, known: true, cache }
    }

    /// Something which is read under a name (`pgrst_source AS "tasks"`), whose rows are of a table.
    pub(super) fn named(cache: &'a SchemaCache, from: &str, alias: &str, table: &'a Table) -> Self {
        let alias = quote(alias);
        let from = format!("{from} AS {alias}");
        Self { reference: alias.clone(), row: alias, from, table, known: true, cache }
    }

    /// Rows whose columns are not known.
    pub(super) const fn unknown(mut self) -> Self {
        self.known = false;
        self
    }

    /// A column of it, when it is known.
    pub(super) fn column(&self, name: &str) -> Option<&'a Column> {
        self.table.column(name).filter(|_| self.known)
    }

    /// The function the values of a column become JSON by, when its type has one of its own (`create cast (color as json)`).
    fn as_json(&self, name: &str) -> Option<&'a str> {
        self.cache.representation(self.column(name)?)?.to_json.as_deref()
    }

    /// The function a text of a request becomes a value of a column by, when its type has one of its own.
    pub(super) fn of_text(&self, name: &str) -> Option<&'a str> {
        self.cache.representation(self.column(name)?)?.from_text.as_deref()
    }

    /// Whether a column holds the words of a text already (`tsvector`, or a domain of it).
    pub(super) fn holds_words(&self, column: &Column) -> bool {
        let made_of = self.cache.type_of(column.type_oid).and_then(|known| known.made_of.as_deref());
        made_of.unwrap_or(&column.data_type) == "tsvector"
    }

    /// A value of a column as the answer shows it.
    fn shown(&self, field: &Field) -> String {
        let sql = field_sql(self, field);
        self.as_json(&field.name).map_or_else(|| sql.clone(), |function| format!("{function}({sql})"))
    }
}

/// What a request asks of the rows of one level.
#[derive(Debug, Clone, Default)]
pub(super) struct Level {
    /// The conditions on its rows, joined by `and`.
    pub filters: Vec<Logic>,
    /// Its order.
    pub order: Vec<OrderTerm>,
    /// The ones which are asked for.
    pub range: Range,
}

/// An embedded table of a `select`, what the request asks of it, and the ones it embeds.
///
/// Each parameter which names one puts it before the others beside it, and so the ones on the way to it : PostgREST keeps them that
/// way, and the answer names them in that order (`select=id,a(id),b(id)&b.id=eq.1` : `id`, `b`, `a`).
#[derive(Debug)]
struct Branch<'a> {
    embed: &'a Embed,
    level: Level,
    /// A parameter named it by its name although it has an alias : PostgREST warns of it.
    renamed: bool,
    below: Vec<Self>,
}

/// The embedded tables of a `select`.
fn branches(select: &[SelectItem]) -> Vec<Branch<'_>> {
    let embedded =
        select.iter().filter_map(|item| if let SelectItem::Embed(embed) = item { Some(embed) } else { None });
    embedded
        .map(|embed| Branch { embed, level: Level::default(), renamed: false, below: branches(&embed.select) })
        .collect()
}

/// The branch a path names (it has one step at least) : the first one of each level with this alias or this name, put before
/// the others. `older` : one which has an alias may be named by its name.
fn reach<'t, 'a>(below: &'t mut Vec<Branch<'a>>, path: &[String], older: bool) -> Result<&'t mut Branch<'a>, ApiError> {
    let step = path.first().map_or("", String::as_str);
    let is_named = |one: &Branch<'_>| one.embed.alias.as_deref() == Some(step) || one.embed.name == step;
    let found = below.iter().position(|one| if older { is_named(one) } else { one.embed.output_name() == step });
    let Some(found) = found else {
        let behind = below.iter().find(|one| is_named(one)).and_then(|one| one.embed.alias.as_deref());
        return Err(
            behind.map_or_else(|| ApiError::not_embedded(step), |alias| ApiError::named_behind_an_alias(step, alias))
        );
    };
    let mut branch = below.remove(found);
    branch.renamed |= branch.embed.alias.as_deref().is_some_and(|alias| alias != step);
    below.insert(0, branch);
    let branch = &mut below[0];
    if path.len() > 1 { reach(&mut branch.below, &path[1..], older) } else { Ok(branch) }
}

/// The names which were deprecated ones, with the ones to use (name, alias).
fn renamed_in(below: &[Branch<'_>], renamed: &mut Vec<(String, String)>) {
    for branch in below {
        if let Some(alias) = branch.embed.alias.as_ref().filter(|_| branch.renamed) {
            renamed.push((branch.embed.name.clone(), alias.clone()));
        }
        renamed_in(&branch.below, renamed);
    }
}

/// What a request asks of its embedded tables, and of its own rows. A write has its own conditions in its statement, and no
/// range : the rows read back are the ones it wrote. `older` : as in [`reach`].
fn levels_of(query: &Query, writes: bool, older: bool) -> Result<(Level, Vec<Branch<'_>>), ApiError> {
    let mut own = Level::default();
    let mut below = branches(&query.select);
    // (PostgREST goes through each list from its end, and puts what it finds before what is there.)
    for (path, condition) in query.filters.iter().rev().filter(|(path, _)| !(writes && path.is_empty())) {
        let level = if path.is_empty() { &mut own } else { &mut reach(&mut below, path, older)?.level };
        level.filters.insert(0, Logic::Condition(condition.clone()));
    }
    for (path, order) in query.orders.iter().rev() {
        let level = if path.is_empty() { &mut own } else { &mut reach(&mut below, path, older)?.level };
        level.order.clone_from(order);
    }
    if !writes {
        own.range = query.range;
        for (name, range) in query.ranges.iter().rev() {
            let (path, _) = parse::tree_path(name)?;
            reach(&mut below, &path, older)?.level.range = *range;
        }
    }
    for (path, logic) in query.logic.iter().rev().filter(|(path, _)| !(writes && path.is_empty())) {
        let level = if path.is_empty() { &mut own } else { &mut reach(&mut below, path, older)?.level };
        level.filters.insert(0, logic.clone());
    }
    Ok((own, below))
}

/// An embedded table of a level.
struct Child<'a> {
    node: Node<'a>,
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
    /// How it is related to the level above.
    relationship: &'a Relationship,
}

/// A level of a read.
pub(super) struct Node<'a> {
    table: &'a Table,
    source: Source<'a>,
    place: Place,
    given: Vec<Given>,
    /// How many of `given` are of the level itself : the ones of its embedded tables follow them.
    own: usize,
    lifted: Vec<Lifted>,
    level: Level,
    children: Vec<Child<'a>>,
    /// Its order, each term as SQL : what is ordered, then its direction.
    order: Vec<(String, String)>,
}

/// The plan of a read, and the values of its statement.
pub(super) struct Planner<'a> {
    cache: &'a SchemaCache,
    schema: &'a str,
    /// What the request asks of its own rows.
    own: Level,
    /// Its embedded tables.
    below: Vec<Branch<'a>>,
    /// The most rows of each level.
    most: Option<u64>,
    /// Aggregate functions are allowed.
    aggregates: bool,
    /// An aggregate which can not be made : said once every name of the request was found, as PostgREST says it.
    refused: Option<ApiError>,
    pub statement: Statement,
}

/// What a request is planned for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Purpose {
    /// A write : its own conditions are the ones of the write, and there is no range.
    pub writes: bool,
    /// Aggregate functions are allowed.
    pub aggregates: bool,
    /// The most rows of each level (`max_rows`), of a read and of a call.
    pub most: Option<u64>,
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
        purpose: Purpose,
    ) -> Result<Self, ApiError> {
        let older = cache.said_flag("url_use_legacy_target_names").unwrap_or(true);
        let (own, below) = levels_of(query, purpose.writes, older)?;
        let mut renamed = Vec::new();
        renamed_in(&below, &mut renamed);
        let statement = Statement { renamed, ..Statement::default() };
        let Purpose { aggregates, most, .. } = purpose;
        Ok(Self { cache, schema, own, below, most, aggregates, refused: None, statement })
    }

    /// What the request asks of its own rows.
    pub(super) const fn own(&self) -> &Level {
        &self.own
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
        source: Source<'a>,
        select: &'a [SelectItem],
        expand: bool,
    ) -> Result<Node<'a>, ApiError> {
        const ALL: &[SelectItem] = &[SelectItem::Star];
        let select = if select.is_empty() { ALL } else { select };
        let (own, below) = (std::mem::take(&mut self.own), std::mem::take(&mut self.below));
        let mut root = self.node(table, source, (select, own, below), (0, Place::Root), (expand, false))?;
        root.take_orders()?;
        if !self.aggregates && has_aggregates(select) {
            return Err(ApiError::aggregates_not_allowed());
        }
        self.refused.take().map_or(Ok(root), Err)
    }

    /// Plans a level : its embedded tables, then what it gives. `asked` : its part of the `select`, what is asked of its rows,
    /// and of its embedded tables. `expand` : the columns of `*` are named one by one here ; and whether they are because of
    /// an aggregate, then in the ones below too.
    fn node(
        &mut self,
        table: &'a Table,
        source: Source<'a>,
        (select, level, below): (&'a [SelectItem], Level, Vec<Branch<'a>>),
        (depth, kind): (usize, Place),
        (expand, grouped): (bool, bool),
    ) -> Result<Node<'a>, ApiError> {
        // The columns of `*` are named one by one where the row is not given as it is : grouped by, spread as lists, or shown
        // by a function of the project.
        let grouped = grouped
            || kind == Place::SpreadMany
            || select.iter().any(|item| matches!(item, SelectItem::Aggregate { .. }));
        let mut children = Vec::new();
        for branch in below {
            children.push(self.child(table, &source, branch, depth + 1, grouped)?);
        }
        let expand = expand
            || grouped
            || children.iter().any(|child| !child.node.lifted.is_empty())
            || (source.known && table.columns.iter().any(|column| source.as_json(&column.name).is_some()));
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
                        let sql = field_sql(&source, &Field::named(&column.name));
                        match source.as_json(&column.name) {
                            Some(function) => Given {
                                sql: format!("{function}({sql})"),
                                alias: Some(column.name.clone()),
                                name: column.name.clone(),
                                kind: Kind::Value { group: quote(&column.name) },
                            },
                            None => Given::value(sql, None, &column.name),
                        }
                    }));
                }
                // A column the table does not have is PostgreSQL's to say (`column tasks.nope does not exist`, 42703), as
                // under PostgREST ; `count` alone is the number of rows the same way (`"tasks"."count"` is PostgreSQL's
                // own way to write `count("tasks")` when no column has that name).
                SelectItem::Column { field, alias, cast } => {
                    let sql = source.shown(field);
                    let alias = alias.clone().or_else(|| field.json_name().map(str::to_owned));
                    let alias = alias.or_else(|| source.as_json(&field.name).map(|_| field.name.clone()));
                    let name = alias.clone().unwrap_or_else(|| field.name.clone());
                    let group = alias.as_ref().map_or_else(|| sql.clone(), |alias| quote(alias));
                    given.push(Given { sql: cast_sql(&sql, cast.as_ref()), alias, name, kind: Kind::Value { group } });
                }
                SelectItem::Aggregate { function, field, cast, answer_cast, alias } => {
                    let value = field.as_ref().map(|field| cast_sql(&source.shown(field), cast.as_ref()));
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
        let own = given.len();
        for child in &children {
            self.give_child(child, kind, &mut given, &mut lifted);
        }
        let mut level = level;
        level.range = restricted(level.range, self.most);
        Ok(Node { table, source, place: kind, given, own, lifted, level, children, order: Vec::new() })
    }

    /// What a level gives of one of its embedded tables.
    fn give_child(&mut self, child: &Child<'a>, kind: Place, given: &mut Vec<Given>, lifted: &mut Vec<Lifted>) {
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
                    let sql =
                        if key.name == "*" { format!("{join}.*") } else { format!("{join}.{}", quote(&key.name)) };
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
        source: &Source<'a>,
        branch: Branch<'a>,
        depth: usize,
        grouped: bool,
    ) -> Result<Child<'a>, ApiError> {
        let cache = self.cache;
        let Branch { embed, level, below, .. } = branch;
        let relationship = cache.relationship(self.schema, &table.name, &embed.name, embed.hint.as_deref())?;
        let (schema, name) = &relationship.foreign_table;
        let foreign = cache.table(schema, name).ok_or_else(|| ApiError::unknown_table(schema, name))?;
        let known_as = embed.alias.clone().unwrap_or_else(|| embed.name.clone());
        let join = format!("{}_{known_as}_{depth}", table.name);
        let (child_source, ties) = joined(cache, table, source, foreign, relationship, depth);
        let to_one = relationship.is_to_one();
        let kind = match (embed.spread, to_one) {
            (false, _) => Place::Embedded,
            (true, true) => Place::SpreadOne,
            (true, false) => Place::SpreadMany,
        };
        let node = self.node(foreign, child_source, (&embed.select, level, below), (depth, kind), (false, grouped))?;
        let inner = embed.join == Some(Join::Inner);
        Ok(Child { node, join, known_as, to_one, inner, empty: is_empty(embed), ties, relationship })
    }

    /// The `SELECT` of the table of a request.
    pub(super) fn render(&mut self, root: &Node<'a>) -> String {
        self.select_sql(root, &[], &[])
    }

    /// The `SELECT` of a level. `extra` : more keys, for the join around it.
    fn select_sql(&mut self, node: &Node<'a>, ties: &[String], extra: &[String]) -> String {
        let mut keys: Vec<String> = node.given[..node.own].iter().map(Given::written).collect();
        if node.given.is_empty() && node.children.is_empty() {
            keys.push(format!("{}.*", node.source.reference));
        }
        keys.extend_from_slice(extra);
        keys.extend(node.given[node.own..].iter().map(Given::written));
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
        sql.push_str(&range_sql(node.level.range));
        sql
    }

    /// The join of an embedded table : one row of it, or one row which holds all of them.
    fn join_sql(&mut self, child: &Child<'a>) -> String {
        let join = quote(&child.join);
        let kind = if child.inner { "INNER" } else { "LEFT" };
        if child.to_one {
            let rows = self.select_sql(&child.node, &child.ties, &[]);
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
        let rows = self.select_sql(&child.node, &child.ties, &extra);
        format!("{kind} JOIN LATERAL ( SELECT {keys} FROM ( {rows} ) AS {join} ) AS {join} ON {on}")
    }

    /// The conditions of a level : its filters, then what ties it to the level above. `counting` : for a level which is
    /// counted, where its embedded tables are not joined.
    fn conditions(&mut self, node: &Node<'a>, ties: &[String], counting: bool) -> Vec<String> {
        let filters = node.level.filters.iter();
        let mut conditions: Vec<String> =
            filters.map(|logic| self.logic(&node.source, &node.children, logic, counting)).collect();
        conditions.extend_from_slice(ties);
        conditions
    }

    /// A filter as SQL on `source`, whose embedded tables are `children`.
    fn logic(&mut self, source: &Source<'a>, children: &[Child<'a>], logic: &Logic, counting: bool) -> String {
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

    /// The conditions of a write, as SQL on what it writes : its own filters, then every logic tree of the request (the ones
    /// of its embedded tables too, as PostgREST does it).
    pub(super) fn write_conditions(&mut self, source: &Source<'a>, query: &Query) -> Vec<String> {
        let filters = query.own_filters().map(|condition| Logic::Condition(condition.clone()));
        let logic = query.logic.iter().map(|(_, logic)| logic.clone());
        filters.chain(logic).map(|logic| self.logic(source, &[], &logic, false)).collect()
    }

    /// The `SELECT` which gives one row for each row of the table of a request, its range and its embedded tables aside.
    pub(super) fn count(&mut self, root: &Node<'a>) -> String {
        self.count_sql(root, &[])
    }

    fn count_sql(&mut self, node: &Node<'a>, ties: &[String]) -> String {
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

/// The rows of a level which are asked for, `most` at most.
pub(super) fn restricted(range: Range, most: Option<u64>) -> Range {
    let Some(most) = most.map(i128::from) else { return range };
    Range { limit: Some(range.limit.map_or(most, |asked| asked.min(most))), ..range }
}

/// The range of a level as SQL. (A number the database has no type for is given as a text : it says so itself.)
pub(super) fn range_sql(range: Range) -> String {
    let number = |number: i128| {
        if i64::try_from(number).is_ok() { number.to_string() } else { format!("'{number}'") }
    };
    let limit = range.limit.map(|limit| format!(" LIMIT {}", number(limit))).unwrap_or_default();
    let offset = if range.offset == 0 { String::new() } else { format!(" OFFSET {}", number(range.offset)) };
    limit + &offset
}

impl<'a> Node<'a> {
    /// The orders of a level, then of the ones below it, as SQL : by its own columns, or by the ones of a to-one embedded
    /// table (`order=projects(name)`).
    fn take_orders(&mut self) -> Result<(), ApiError> {
        let terms = std::mem::take(&mut self.level.order);
        for term in &terms {
            let what = match &term.relation {
                None => field_sql(&self.source, &term.field),
                Some(relation) => {
                    let child = self.children.iter().find(|child| child.known_as == *relation);
                    let child = child.ok_or_else(|| ApiError::not_embedded(relation))?;
                    if !child.to_one {
                        return Err(ApiError::order_not_to_one(&self.table.name, relation));
                    }
                    path_sql(format!("{}.{}", quote(&child.join), quote(&term.field.name)), &term.field.json_path)
                }
            };
            self.order.push((what, direction_sql(term)));
        }
        self.level.order = terms;
        self.children.iter_mut().try_for_each(|child| child.node.take_orders())
    }

    /// The columns the embedded tables of the level are joined by. `None` : one of them is a function of the whole row.
    pub(super) fn joined_by(&self) -> Option<Vec<&'a str>> {
        let mut names = Vec::new();
        for child in &self.children {
            let pairs = match &child.relationship.cardinality {
                Cardinality::Computed { .. } => return None,
                Cardinality::ManyToMany(junction) => &junction.columns_source,
                Cardinality::ManyToOne | Cardinality::OneToMany | Cardinality::OneToOne { .. } => {
                    &child.relationship.columns
                }
            };
            names.extend(pairs.iter().map(|(own, _)| own.as_str()));
        }
        Some(names)
    }

    /// The rows in the order of a column of what they are read from.
    pub(super) fn ordered_by(mut self, column: &str) -> Self {
        self.order = vec![(format!("{}.{}", self.source.reference, quote(column)), String::new())];
        self
    }

    /// Whether a condition asks whether one of its embedded tables has rows (`projects=is.null`).
    pub(super) fn is_of_a_child(&self, condition: &Condition) -> bool {
        no_rows_of(&self.children, condition).is_some()
    }

    /// Whether a range is asked of its rows.
    pub(super) fn has_a_range(&self) -> bool {
        self.level.range != Range::default()
    }

    /// Every row, whatever the range : what it is read from has the range already.
    pub(super) fn of_every_row(mut self) -> Self {
        self.level.range = Range::default();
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
fn no_rows_of<'n, 'a>(children: &'n [Child<'a>], condition: &Condition) -> Option<&'n Child<'a>> {
    let asks = condition.field.json_path.is_empty()
        && condition.operator == Operator::Is
        && condition.value == Value::One("null".to_owned());
    if !asks {
        return None;
    }
    children.iter().find(|child| child.known_as == condition.field.name)
}

/// What an embedded table is read from, and the conditions which tie its rows to a row of the level above.
fn joined<'a>(
    cache: &'a SchemaCache,
    table: &'a Table,
    source: &Source<'a>,
    foreign: &'a Table,
    relationship: &Relationship,
    depth: usize,
) -> (Source<'a>, Vec<String>) {
    let alias = format!("{}_{depth}", foreign.name);
    let column = |reference: &str, name: &str| format!("{reference}.{}", quote(name));
    match &relationship.cardinality {
        Cardinality::ManyToMany(junction) => {
            let between = qualified(&junction.schema, &junction.name);
            // Under its own name, unless the level above is the same table.
            let mut own = if foreign.oid == table.oid {
                Source::named(cache, &qualified(&foreign.schema, &foreign.name), &alias, foreign)
            } else {
                Source::of_table(cache, foreign)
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
            (Source::named(cache, &from, &alias, foreign), Vec::new())
        }
        Cardinality::ManyToOne | Cardinality::OneToMany | Cardinality::OneToOne { .. } => {
            let own = Source::named(cache, &qualified(&foreign.schema, &foreign.name), &alias, foreign);
            let ties = relationship
                .columns
                .iter()
                .map(|(from, to)| format!("{} = {}", column(&own.reference, to), column(&source.reference, from)))
                .collect();
            (own, ties)
        }
    }
}
