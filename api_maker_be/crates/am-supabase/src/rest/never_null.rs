//! Which columns of a view are never null, for `gen types`. PostgreSQL does not say : it is worked out from the query it keeps of
//! the view, by the rules of Supabase's own generator (`@supabase/postgrest-typegen`, `view-nullability.ts`). A column is never
//! null when it is a plain reference to one which is `NOT NULL`, followed through joins, subqueries, `WITH`, `GROUP BY` and other
//! views, and nothing on the way may leave it out (an outer join, `UNION`, grouping sets) ; so are a constant, a `count(…)`, a
//! `coalesce(…)` with one argument which is never null, and a cast of what is never null.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use super::rule::{Node, read};

/// A view : its rule, and the columns it reads which are `NOT NULL` (relation, number).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(super) struct View {
    view: i64,
    rule: String,
    never: Vec<(i64, i64)>,
}

/// The columns of these views which are never null : the view, the number of the column.
pub(super) fn columns_of(views: &[View]) -> BTreeSet<(i64, i64)> {
    let mut reader = Views {
        rules: views.iter().map(|view| (view.view, view.rule.as_str())).collect(),
        tables: views.iter().flat_map(|view| view.never.iter().copied()).collect(),
        known: BTreeMap::new(),
    };
    views.iter().flat_map(|view| reader.of_view(view.view).into_iter().map(|column| (view.view, column))).collect()
}

/// The kinds of an entry of the range table which lead further (`RTEKind`).
const RELATION: i64 = 0;
const SUBQUERY: i64 = 1;
const JOIN: i64 = 2;
const WITH: i64 = 6;
const GROUP: i64 = 9;
/// `count(…)` and `count(*)`, whose ids PostgreSQL never changes.
const COUNTS: [i64; 2] = [2147, 2803];
/// What an extension or a person makes has a higher id.
const FIRST_OF_A_PERSON: i64 = 16384;
/// The casts of PostgreSQL which may give null for a value : of an endless `timestamp` to a time of the day, of the `null` of JSON.
const CASTS_TO_NULL: [i64; 10] = [1316, 1388, 2019, 2580, 3449, 3450, 3451, 3452, 3453, 3556];
/// Deeper than any query goes.
const DEEPEST: usize = 500;

struct Views<'a> {
    rules: BTreeMap<i64, &'a str>,
    /// The columns of tables which are `NOT NULL`.
    tables: BTreeSet<(i64, i64)>,
    known: BTreeMap<i64, BTreeSet<i64>>,
}

/// A query, and the queries it is written in : a `WITH` of one of those may be read here.
struct Scope<'n, 'a> {
    query: &'n Node<'a>,
    /// The entries of its range table which an outer join may leave without a row.
    missing: BTreeSet<i64>,
    outer: Option<&'n Self>,
}

impl<'n, 'a> Scope<'n, 'a> {
    fn new(query: &'n Node<'a>, outer: Option<&'n Self>) -> Self {
        Self { query, missing: missing_of(query), outer }
    }
}

impl<'a> Views<'a> {
    fn of_view(&mut self, view: i64) -> BTreeSet<i64> {
        if let Some(known) = self.known.get(&view) {
            return known.clone();
        }
        // (A view which would read itself knows nothing of itself.)
        self.known.insert(view, BTreeSet::new());
        let found = self.rules.get(&view).copied().and_then(|rule: &'a str| {
            let tree = read(rule)?;
            let query = tree.items().first().unwrap_or(&tree);
            if !query.is("QUERY") || !says_what_it_gives(query) {
                return None;
            }
            let scope = Scope::new(query, None);
            let listed = query.field("targetList").map(Node::items).unwrap_or_default();
            let given = listed.iter().filter(|entry| entry.field("resjunk").and_then(Node::word) != Some("true"));
            let never = given.filter(|entry| entry.field("expr").is_some_and(|shown| self.is_set(shown, &scope, 0)));
            Some(never.filter_map(|entry| entry.number("resno")).collect::<BTreeSet<i64>>())
        });
        let found = found.unwrap_or_default();
        self.known.insert(view, found.clone());
        found
    }

    /// Whether an expression is never null.
    fn is_set(&mut self, shown: &Node<'_>, scope: &Scope<'_, '_>, depth: usize) -> bool {
        if depth > DEEPEST {
            return false;
        }
        let arguments = || shown.field("args").map(Node::items).unwrap_or_default();
        let is_count = |name: &str| shown.number(name).is_some_and(|function| COUNTS.contains(&function));
        match shown.tag() {
            "VAR" => self.is_column_set(shown, scope, depth),
            "CONST" => shown.field("constisnull").and_then(Node::word) == Some("false"),
            "AGGREF" => is_count("aggfnoid"),
            "WINDOWFUNC" => is_count("winfnoid"),
            "COALESCE" | "COALESCEEXPR" => arguments().iter().any(|one| self.is_set(one, scope, depth + 1)),
            "RELABELTYPE" | "COERCEVIAIO" | "COERCETODOMAIN" => {
                shown.field("arg").is_some_and(|one| self.is_set(one, scope, depth + 1))
            }
            // (`funcformat` : 1 and 2 are casts, written and not.)
            "FUNCEXPR" => {
                let function = shown.number("funcid").unwrap_or(FIRST_OF_A_PERSON);
                matches!(shown.number("funcformat"), Some(1 | 2))
                    && function < FIRST_OF_A_PERSON
                    && !CASTS_TO_NULL.contains(&function)
                    && arguments().first().is_some_and(|one| self.is_set(one, scope, depth + 1))
            }
            _ => false,
        }
    }

    fn is_column_set(&mut self, shown: &Node<'_>, scope: &Scope<'_, '_>, depth: usize) -> bool {
        if shown.number("varlevelsup") != Some(0) {
            return false;
        }
        let (Some(from), Some(column)) = (shown.number("varno"), shown.number("varattno")) else { return false };
        if column <= 0 || scope.missing.contains(&from) {
            return false;
        }
        let Some(entry) = scope.query.field("rtable").and_then(|table| table.at(from)) else { return false };
        let list = |name: &str| entry.field(name).and_then(|shown| shown.at(column));
        match entry.number("rtekind") {
            Some(RELATION) => entry.number("relid").is_some_and(|relation| {
                if self.rules.contains_key(&relation) {
                    self.of_view(relation).contains(&column)
                } else {
                    self.tables.contains(&(relation, column))
                }
            }),
            Some(SUBQUERY) => {
                entry.field("subquery").is_some_and(|query| self.is_output_set(query, column, scope, depth))
            }
            Some(JOIN) => list("joinaliasvars").is_some_and(|shown| self.is_set(shown, scope, depth + 1)),
            Some(GROUP) => list("groupexprs").is_some_and(|shown| self.is_set(shown, scope, depth + 1)),
            Some(WITH) => {
                let mut owner = Some(scope);
                for _ in 0..entry.number("ctelevelsup").unwrap_or(0) {
                    owner = owner.and_then(|scope| scope.outer);
                }
                let Some(owner) = owner else { return false };
                let name = entry.field("ctename").and_then(Node::word);
                let written = owner.query.field("cteList").map(Node::items).unwrap_or_default();
                let with = written.iter().find(|with| with.field("ctename").and_then(Node::word) == name);
                with.filter(|with| with.field("cterecursive").and_then(Node::word) != Some("true"))
                    .and_then(|with| with.field("ctequery"))
                    .is_some_and(|query| self.is_output_set(query, column, owner, depth))
            }
            _ => false,
        }
    }

    /// Whether a column a query within another one gives is never null.
    fn is_output_set(&mut self, query: &Node<'_>, column: i64, outer: &Scope<'_, '_>, depth: usize) -> bool {
        if !query.is("QUERY") || !says_what_it_gives(query) {
            return false;
        }
        let listed = query.field("targetList").map(Node::items).unwrap_or_default();
        let found = listed.iter().find(|target| target.number("resno") == Some(column));
        let inner = Scope::new(query, Some(outer));
        found.and_then(|target| target.field("expr")).is_some_and(|shown| self.is_set(shown, &inner, depth + 1))
    }
}

/// Whether the list of a query says what every row of it holds : a `SELECT`, without another one beside it (`UNION`…) and without
/// grouping sets, which leave columns out of some rows.
fn says_what_it_gives(query: &Node<'_>) -> bool {
    query.number("commandType") == Some(1)
        && query.field("setOperations").and_then(Node::word).is_none_or(|word| word == "<>")
        && query.field("setOperations").is_none_or(|field| field.tag().is_empty())
        && query.field("groupingSets").map(Node::items).unwrap_or_default().is_empty()
}

/// The entries of the range table of a query which its outer joins may leave without a row, the joins within them too.
fn missing_of(query: &Node<'_>) -> BTreeSet<i64> {
    fn walk(node: &Node<'_>, missing: bool, found: &mut BTreeSet<i64>) {
        match node.tag() {
            "RANGETBLREF" if missing => found.extend(node.number("rtindex")),
            "FROMEXPR" => {
                node.field("fromlist")
                    .map(Node::items)
                    .unwrap_or_default()
                    .iter()
                    .for_each(|item| walk(item, missing, found));
            }
            "JOINEXPR" => {
                if missing {
                    found.extend(node.number("rtindex"));
                }
                // `JoinType` : 0 inner, 1 left, 2 full, 3 right.
                let kind = node.number("jointype").unwrap_or(0);
                for (side, empty) in [("larg", !matches!(kind, 0 | 1)), ("rarg", !matches!(kind, 0 | 3))] {
                    if let Some(side) = node.field(side) {
                        walk(side, missing || empty, found);
                    }
                }
            }
            _ => {}
        }
    }
    let mut found = BTreeSet::new();
    if let Some(from) = query.field("jointree") {
        walk(from, false, &mut found);
    }
    found
}
