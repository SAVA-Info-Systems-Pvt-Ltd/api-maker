//! `/rest/v1` : the requests of PostgREST, read ([`parse`]), checked against what the database holds ([`schema`]), and
//! made into the statement PostgREST runs for them ([`build`]), with PostgREST's errors ([`error`]).
//!
//! The statements are PostgREST's own shapes (a CTE `pgrst_source`, `json_agg` of the rows, lateral joins for the
//! embedded tables : [`plan`]), so the answer is the text PostgreSQL makes, as with PostgREST : the same numbers, dates
//! and ranges, byte for byte. They run as the role of the caller ([`build::settings`]), so the policies of the tables
//! decide which rows a caller sees and writes, as they decide them under PostgREST.

pub mod build;
pub mod error;
pub mod location;
pub mod openapi;
pub mod parse;
mod plan;
mod rule;
pub mod schema;
pub mod types_ts;

/// A name with what follows it to reach into a JSON column : `metadata->points`, `metadata->>label`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    /// The column.
    pub name: String,
    /// The steps into its JSON, in order.
    pub json_path: Vec<JsonStep>,
}

impl Field {
    /// A column without a path.
    #[must_use]
    pub fn named(name: &str) -> Self {
        Self { name: name.to_owned(), json_path: Vec::new() }
    }

    /// The name PostgREST gives a path into JSON when no alias names it : its last key, the places of a list left out
    /// (`data->tags->0` is `tags`), else the column. `None` for a column without a path.
    #[must_use]
    pub fn json_name(&self) -> Option<&str> {
        if self.json_path.is_empty() {
            return None;
        }
        let named = self.json_path.iter().rev().find_map(|step| match step {
            JsonStep::Arrow(key) | JsonStep::DoubleArrow(key) => key.parse::<i64>().is_err().then_some(key.as_str()),
        });
        Some(named.unwrap_or(&self.name))
    }
}

/// A step into a JSON value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JsonStep {
    /// `->key` : the value, as JSON.
    Arrow(String),
    /// `->>key` : the value, as text.
    DoubleArrow(String),
}

/// What a `select` asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectItem {
    /// `*` : every column.
    Star,
    /// A column, maybe renamed, cast or reached into.
    Column {
        /// The column, with its path into JSON.
        field: Field,
        /// `alias:column`.
        alias: Option<String>,
        /// `column::text`.
        cast: Option<String>,
    },
    /// An aggregate of the rows : `amount.sum()`, `total:amount::int.sum()::text`, `count()`.
    Aggregate {
        /// The function.
        function: Aggregate,
        /// What it is over ; `None` for `count()`, the number of rows.
        field: Option<Field>,
        /// `amount::int.sum()` : the cast of each value.
        cast: Option<String>,
        /// `amount.sum()::text` : the cast of the aggregate.
        answer_cast: Option<String>,
        /// `total:amount.sum()`.
        alias: Option<String>,
    },
    /// An embedded table : `projects(name)`.
    Embed(Embed),
}

/// An aggregate function of a `select`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aggregate {
    /// `sum()`.
    Sum,
    /// `avg()`.
    Avg,
    /// `count()`.
    Count,
    /// `max()`.
    Max,
    /// `min()`.
    Min,
}

impl Aggregate {
    /// Every one, in the order PostgREST names them.
    pub const ALL: [Self; 5] = [Self::Sum, Self::Avg, Self::Count, Self::Max, Self::Min];

    /// Its name in a `select`, and the key of the answer when no alias names it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Sum => "sum",
            Self::Avg => "avg",
            Self::Count => "count",
            Self::Max => "max",
            Self::Min => "min",
        }
    }

    /// Its name in SQL.
    #[must_use]
    pub const fn sql(self) -> &'static str {
        match self {
            Self::Sum => "SUM",
            Self::Avg => "AVG",
            Self::Count => "COUNT",
            Self::Max => "MAX",
            Self::Min => "MIN",
        }
    }
}

/// How an embedded table is joined.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Join {
    /// `!inner` : rows without an embedded row go.
    Inner,
    /// `!left` : every row stays (the default).
    Left,
}

/// An embedded table of a `select`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Embed {
    /// The table, view or name of a relationship : `projects`, `profiles`.
    pub name: String,
    /// `project:projects(name)` : the key of the answer.
    pub alias: Option<String>,
    /// `profiles!tasks_assignee_id_fkey(...)` : the foreign key, a column, or the junction table which picks the
    /// relationship when there are several.
    pub hint: Option<String>,
    /// `!inner` or `!left`.
    pub join: Option<Join>,
    /// `...projects(name)` : its columns are put into the row which embeds it.
    pub spread: bool,
    /// What is selected of it. Nothing (`projects()`) : it is not in the answer, only its filters count.
    pub select: Vec<SelectItem>,
}

impl Embed {
    /// The key of the embedded rows in the answer.
    #[must_use]
    pub fn output_name(&self) -> &str {
        self.alias.as_deref().unwrap_or(&self.name)
    }
}

/// An operator of a filter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operator {
    /// `eq`.
    Eq,
    /// `neq`.
    Neq,
    /// `gt`.
    Gt,
    /// `gte`.
    Gte,
    /// `lt`.
    Lt,
    /// `lte`.
    Lte,
    /// `like` : `*` stands for `%`.
    Like,
    /// `ilike`.
    Ilike,
    /// `match` : a POSIX regular expression.
    Match,
    /// `imatch`.
    Imatch,
    /// `in.(a,b)`.
    In,
    /// `is.null`, `is.true`…
    Is,
    /// `isdistinct`.
    IsDistinct,
    /// `cs` : contains.
    Cs,
    /// `cd` : contained by.
    Cd,
    /// `ov` : overlaps.
    Ov,
    /// `sl` : strictly left of.
    Sl,
    /// `sr` : strictly right of.
    Sr,
    /// `nxr` : does not extend to the right of.
    Nxr,
    /// `nxl` : does not extend to the left of.
    Nxl,
    /// `adj` : adjacent to.
    Adj,
    /// A full-text search : `fts` (`to_tsquery`), `plfts`, `phfts`, `wfts`, with its configuration.
    Fts(TextSearch, Option<String>),
}

/// The function a full-text search makes its query with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextSearch {
    /// `fts` : `to_tsquery`.
    Plain,
    /// `plfts` : `plainto_tsquery`.
    PlainTo,
    /// `phfts` : `phraseto_tsquery`.
    Phrase,
    /// `wfts` : `websearch_to_tsquery`.
    Websearch,
}

/// `like(any)` : the operator holds for any (or all) of a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quantifier {
    /// `(any)`.
    Any,
    /// `(all)`.
    All,
}

/// One condition : `status=eq.todo`, `tags=not.cs.{urgent}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Condition {
    /// `not.` before the operator.
    pub negated: bool,
    /// The column it is on.
    pub field: Field,
    /// The operator.
    pub operator: Operator,
    /// `like(any)`.
    pub quantifier: Option<Quantifier>,
    /// The value as written (for `in` : the items, for `is` : `null`, `true`…).
    pub value: Value,
}

/// The value of a condition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// One value, as text.
    One(String),
    /// The items of `in.(…)`.
    List(Vec<String>),
}

/// Conditions joined by `and` and `or`, maybe negated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Logic {
    /// One condition.
    Condition(Condition),
    /// `and(…)` / `or(…)`, `not.and(…)`.
    Tree {
        /// `or` when true, `and` when false.
        or: bool,
        /// `not.` before it.
        negated: bool,
        /// What it joins.
        items: Vec<Logic>,
    },
}

/// Where nulls come in an order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nulls {
    /// `nullsfirst`.
    First,
    /// `nullslast`.
    Last,
}

/// One term of an `order`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderTerm {
    /// `projects(name)` : the embedded table whose column it is.
    pub relation: Option<String>,
    /// The column.
    pub field: Field,
    /// `desc` : true ; `asc` : false ; nothing said : `None`.
    pub descending: Option<bool>,
    /// `nullsfirst`, `nullslast`.
    pub nulls: Option<Nulls>,
}

/// What a request asks of the rows of one level : the root, or an embedded table (its path from the root).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Level {
    /// The conditions on its rows, joined by `and`.
    pub filters: Vec<Logic>,
    /// Its order.
    pub order: Vec<OrderTerm>,
    /// `limit`.
    pub limit: Option<u64>,
    /// `offset`.
    pub offset: Option<u64>,
}

/// What the query of a request to `/rest/v1` asks : the `select`, and for each level (the root is the empty path) its
/// filters, order and range. What is not a parameter of PostgREST is kept for a call of a function by `GET`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    /// The `select`. Empty : `*`.
    pub select: Vec<SelectItem>,
    /// The filters, order and range of each level, by the path of the embedded table (`[]` is the root,
    /// `["projects"]` the embedded `projects`).
    pub levels: Vec<(Vec<String>, Level)>,
    /// `columns=` : the columns of the body of a write.
    pub columns: Option<Vec<String>>,
    /// `on_conflict=` : the columns an upsert is matched on.
    pub on_conflict: Option<Vec<String>>,
    /// The parameters which are no filter (`name=value` without an operator) : the arguments of a function called by
    /// `GET`, in the order they came.
    pub arguments: Vec<(String, String)>,
}

impl Query {
    /// The level of a path, made when it is missing.
    pub fn level_mut(&mut self, path: &[String]) -> &mut Level {
        if let Some(at) = self.levels.iter().position(|(found, _)| found == path) {
            return &mut self.levels[at].1;
        }
        self.levels.push((path.to_vec(), Level::default()));
        let last = self.levels.len() - 1;
        &mut self.levels[last].1
    }

    /// The level of a path, when the request says something of it.
    #[must_use]
    pub fn level(&self, path: &[String]) -> Option<&Level> {
        self.levels.iter().find(|(found, _)| found == path).map(|(_, level)| level)
    }
}

/// What `Prefer` asks for. Of the preferences of one name, the first one is followed, as PostgREST reads them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Prefer {
    /// `return=` : minimal, headers-only or representation.
    pub return_: Option<Return>,
    /// `count=` : exact, planned or estimated.
    pub count: Option<Count>,
    /// `resolution=` : merge-duplicates or ignore-duplicates.
    pub resolution: Option<Resolution>,
    /// `missing=default` : a key a row leaves out takes the default of its column.
    pub missing_default: bool,
    /// `missing=null` : what PostgREST does anyway, said.
    pub missing_null: bool,
    /// `handling=strict` : a preference which can not be followed is an error.
    pub strict: bool,
    /// `handling=lenient` : what PostgREST does anyway, said.
    pub lenient: bool,
    /// `tx=rollback` : the changes go back once answered.
    pub rollback: bool,
    /// `tx=commit` : what PostgREST does anyway, said.
    pub commit: bool,
    /// `timezone=` : the time zone of the transaction, as given (the database refuses one it does not know).
    pub timezone: Option<String>,
    /// `max-affected=n` : with `handling=strict` only, a write or a call of more rows is refused.
    pub max_affected: Option<u64>,
    /// What was asked and is not known : refused with `handling=strict`.
    pub unknown: Vec<String>,
}

/// What a request does : which of its preferences PostgREST says it followed ([`Prefer::applied`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// A read of a table or a view.
    Read,
    /// `POST` of rows.
    Insert,
    /// `PATCH`.
    Update,
    /// `PUT` of one row.
    Put,
    /// `DELETE`.
    Delete,
    /// A call of a function.
    Call,
}

impl Prefer {
    /// `Preference-Applied` : the preferences followed, as PostgREST 16.7 says them for what the request does, in its
    /// order. `None` when none was.
    #[must_use]
    pub fn applied(&self, act: Act) -> Option<String> {
        let writes = matches!(act, Act::Insert | Act::Update | Act::Put | Act::Delete);
        let mut said: Vec<String> = Vec::new();
        if act == Act::Insert
            && let Some(resolution) = self.resolution
        {
            said.push(format!("resolution={}", resolution.word()));
        }
        if matches!(act, Act::Insert | Act::Update) {
            if self.missing_default {
                said.push("missing=default".to_owned());
            } else if self.missing_null {
                said.push("missing=null".to_owned());
            }
        }
        if writes && let Some(answer) = self.return_ {
            said.push(format!("return={}", answer.word()));
        }
        if let Some(count) = self.count {
            said.push(format!("count={}", count.word()));
        }
        if self.rollback {
            said.push("tx=rollback".to_owned());
        } else if self.commit {
            said.push("tx=commit".to_owned());
        }
        if self.strict {
            said.push("handling=strict".to_owned());
        } else if self.lenient {
            said.push("handling=lenient".to_owned());
        }
        if let Some(zone) = &self.timezone {
            said.push(format!("timezone={zone}"));
        }
        if self.strict
            && matches!(act, Act::Update | Act::Delete | Act::Call)
            && let Some(most) = self.max_affected
        {
            said.push(format!("max-affected={most}"));
        }
        (!said.is_empty()).then(|| said.join(", "))
    }

    /// The most rows a write or a call may change : `max-affected`, followed with `handling=strict` only.
    #[must_use]
    pub const fn most_affected(&self) -> Option<u64> {
        if self.strict { self.max_affected } else { None }
    }
}

/// `return=` of `Prefer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Return {
    /// Nothing in the body.
    Minimal,
    /// The `Location` header only.
    HeadersOnly,
    /// The rows written.
    Representation,
}

impl Return {
    /// The word of `Prefer`.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Minimal => "minimal",
            Self::HeadersOnly => "headers-only",
            Self::Representation => "representation",
        }
    }
}

/// `count=` of `Prefer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Count {
    /// `count(*)`.
    Exact,
    /// What the planner thinks.
    Planned,
    /// Exact up to `max-rows`, planned above.
    Estimated,
}

impl Count {
    /// The word of `Prefer`.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Exact => "exact",
            Self::Planned => "planned",
            Self::Estimated => "estimated",
        }
    }
}

/// `resolution=` of `Prefer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    /// `ON CONFLICT … DO UPDATE`.
    MergeDuplicates,
    /// `ON CONFLICT … DO NOTHING`.
    IgnoreDuplicates,
}

impl Resolution {
    /// The word of `Prefer`.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::MergeDuplicates => "merge-duplicates",
            Self::IgnoreDuplicates => "ignore-duplicates",
        }
    }
}

/// What an answer is asked to be : `Accept`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Media {
    /// `application/json` : a list of rows.
    #[default]
    Json,
    /// `application/vnd.pgrst.object+json` : one row, an error when there is not exactly one.
    Object,
    /// `text/csv`.
    Csv,
    /// `application/geo+json` : not done yet.
    GeoJson,
}

impl Media {
    /// The media of an `Accept` header : the first one this server makes, `None` when it makes none of them.
    #[must_use]
    pub fn of_accept(accept: Option<&str>) -> Option<Self> {
        let Some(accept) = accept.map(str::trim).filter(|accept| !accept.is_empty()) else { return Some(Self::Json) };
        for part in accept.split(',') {
            let kind = part.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
            match kind.as_str() {
                "application/json" | "*/*" | "application/*" => return Some(Self::Json),
                "application/vnd.pgrst.object+json" | "application/vnd.pgrst.object" => return Some(Self::Object),
                "text/csv" => return Some(Self::Csv),
                "application/geo+json" => return Some(Self::GeoJson),
                _ => {}
            }
        }
        None
    }

    /// The `Content-Type` of an answer of this media.
    #[must_use]
    pub const fn content_type(self) -> &'static str {
        match self {
            Self::Json => "application/json; charset=utf-8",
            Self::Object => "application/vnd.pgrst.object+json; charset=utf-8",
            Self::Csv => "text/csv; charset=utf-8",
            Self::GeoJson => "application/geo+json; charset=utf-8",
        }
    }
}
