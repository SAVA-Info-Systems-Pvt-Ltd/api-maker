//! The query string of a request to `/rest/v1`, read as PostgREST reads it.
//!
//! `select=id,project:projects(name)&status=eq.todo&order=id.asc&projects.order=name.desc&or=(a.eq.1,b.gt.2)` : the
//! `select` is a tree, every other parameter is a filter of a table (`projects.status=eq.done` is one of the embedded
//! `projects`), a logic tree (`or`, `and`, `not.or`), an order, a range, or a parameter of PostgREST (`columns`,
//! `on_conflict`). In a call of a function by `GET`, a value which is no filter is an argument of the function.
//!
//! The grammar below is PostgREST's own (`QueryParams.hs`), rule by rule, on the same few parts its parser is made of
//! ([`super::reader`]) : what it takes is taken, and what it refuses is refused with its words.

use std::collections::BTreeMap;

use super::error::ApiError;
use super::reader::{Read, Reader, either, read};
use super::{
    Aggregate, Condition, Count, Embed, Field, Join, JsonKey, JsonStep, Logic, Nulls, Operator, OrderTerm, Path,
    Prefer, Quantifier, Query, Range, Resolution, Return, SelectItem, TextSearch, Value,
};

/// A part of a query string as it was written : `+` is a space, `%xx` the byte it names.
#[must_use]
pub fn decode(component: &str) -> String {
    let spaced = component.replace('+', " ");
    percent_encoding::percent_decode_str(&spaced).decode_utf8_lossy().into_owned()
}

/// The parameters of a query string, decoded, in the order they came.
#[must_use]
pub fn pairs(raw_query: &str) -> Vec<(String, String)> {
    raw_query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| match pair.split_once('=') {
            Some((name, value)) => (decode(name), decode(value)),
            None => (decode(pair), String::new()),
        })
        .collect()
}

/// What a query string is read for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Reading<'a> {
    /// The `Range` header of a `GET`. (PostgREST looks at the one of no other method, not even of `HEAD`.)
    pub range: Option<&'a str>,
    /// The request is a `PUT`, which has no range of rows.
    pub put: bool,
    /// The request calls a function by `GET` or `HEAD` : a value which is no filter is an argument.
    pub call: bool,
}

/// Reads the query string of a read of a table.
///
/// # Errors
///
/// As [`query_for`].
pub fn query(raw_query: &str) -> Result<Query, ApiError> {
    query_for(raw_query, Reading::default())
}

/// Reads the query string of a request.
///
/// # Errors
///
/// `PGRST100` for a part which can not be read, `PGRST103` for a range which can not be, `PGRST114` for the range of a `PUT`.
pub fn query_for(raw_query: &str, reading: Reading<'_>) -> Result<Query, ApiError> {
    // (As PostgREST's library takes them apart : `;` parts them too, and one without `=` says nothing.)
    let parameters: Vec<(String, Option<String>)> = raw_query
        .split(['&', ';'])
        .map(|part| match part.split_once('=') {
            Some((name, value)) => (decode(name), Some(decode(value))),
            None => (decode(part), None),
        })
        .collect();
    let named =
        |wanted: &str| parameters.iter().find(|(name, _)| name == wanted).and_then(|(_, value)| value.as_deref());
    let said = || parameters.iter().filter_map(|(name, value)| Some((name.as_str(), value.as_deref()?)));
    let ends_in = |name: &str, words: &[&str]| words.contains(&name.rsplit('.').next().unwrap_or_default());
    let ending_in = |words: &'static [&'static str]| said().filter(move |(name, _)| ends_in(name, words));
    let mut query = Query::default();
    // The parts are read in the order PostgREST reads them : of several which can not be read, the first one is said.
    for (name, value) in ending_in(&["order"]) {
        let (path, _) = tree_path(name)?;
        query.orders.push((path, read("order", value, value, Reader::order)?));
    }
    for (name, value) in ending_in(&["and", "or"]) {
        let (path, word) = read("logic path", name, name, Reader::logic_path)?;
        query.logic.push((path, read("logic tree", &format!("{word}{value}"), value, Reader::logic_tree)?));
    }
    if let Some(value) = named("columns") {
        let mut columns = read("columns parameter", value, value, Reader::columns)?;
        columns.sort_unstable();
        columns.dedup();
        query.columns = Some(columns);
    }
    query.select = select(named("select").unwrap_or("*"))?;
    let is_filter = |name: &str| {
        !ends_in(name, &["order", "limit", "offset", "and", "or"])
            && !matches!(name, "select" | "columns" | "on_conflict")
    };
    for (name, value) in said().filter(|(name, _)| is_filter(name)) {
        let (path, field) = tree_path(name)?;
        let test = read("filter", value, value, |it| {
            let test = |it: &mut Reader<'_>| it.test(Reader::whole_value).map(Some);
            if reading.call { it.or(test, |_| Ok(None)) } else { it.hand(test) }
        })?;
        match test {
            Some(test) => query.filters.push((path, test.on(field))),
            None => query.arguments.push((field.name, value.to_owned())),
        }
    }
    if let Some(value) = named("on_conflict") {
        query.on_conflict = Some(read("on_conflict parameter", value, value, Reader::columns)?);
    }
    let limits: BTreeMap<String, Bounds> = ending_in(&["limit"])
        .map(|(name, value)| {
            let bounds = number(value).map_or(Bounds::ALL, |limit| Bounds { from: 0, to: Some(limit - 1) });
            (name.to_owned(), bounds)
        })
        .collect();
    let mut ranges = limits.clone();
    for (name, value) in ending_in(&["offset"]) {
        let limit = format!("{}limit", &name[..name.len() - "offset".len()]);
        let from = number(value).unwrap_or(0);
        // (A limit which is no number leaves no rows beside an offset.)
        let to = limits.get(&limit).map(|bounds| from + bounds.rows().unwrap_or(0) - 1);
        ranges.insert(limit, Bounds { from, to });
    }
    query.range = own_range(ranges.remove("limit").unwrap_or(Bounds::ALL), reading)?;
    query.ranges = ranges.into_iter().map(|(name, bounds)| (name, bounds.range())).collect();
    Ok(query)
}

/// Rows from one to another one, both counted from 0. None at its end : all from the first one on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Bounds {
    from: i128,
    to: Option<i128>,
}

impl Bounds {
    const ALL: Self = Self { from: 0, to: None };

    fn is_empty(self) -> bool {
        self.to.is_some_and(|to| to < self.from)
    }

    /// `limit=0` alone is no range which can not be : it asks for no rows.
    fn is_limit_zero(self) -> bool {
        self.to == Some(-1)
    }

    /// How many rows it has, when it has an end.
    fn rows(self) -> Option<i128> {
        self.to.map(|to| 1 + to - self.from)
    }

    fn range(self) -> Range {
        Range { offset: self.from, limit: self.rows() }
    }
}

/// A number as PostgREST reads one : spaces around it, a minus before it, and digits.
fn number(text: &str) -> Option<i128> {
    let digits = text.trim();
    let of_digits = digits.strip_prefix('-').unwrap_or(digits);
    if of_digits.is_empty() || !of_digits.bytes().all(|digit| digit.is_ascii_digit()) {
        return None;
    }
    // (One of more digits than anybody counts rows with is the greatest one.)
    let most = i128::from(u64::MAX) * 1_000;
    Some(digits.parse().unwrap_or(if digits.starts_with('-') { -most } else { most }).clamp(-most, most))
}

/// The rows of the table of the request : what `limit` and `offset` say, and the `Range` header of a `GET`.
fn own_range(own: Bounds, reading: Reading<'_>) -> Result<Range, ApiError> {
    let digits = |text: &str| text.bytes().all(|digit| digit.is_ascii_digit());
    let header = reading
        .range
        .and_then(|range| range.split_once('-'))
        .filter(|(from, to)| !from.is_empty() && digits(from) && digits(to))
        .map_or(Bounds::ALL, |(from, to)| Bounds { from: number(from).unwrap_or(0), to: number(to) });
    let both = if own.is_limit_zero() {
        Bounds { from: 0, to: Some(-1) }
    } else {
        let to = match (header.to, own.to) {
            (Some(one), Some(other)) => Some(one.min(other)),
            (one, other) => one.or(other),
        };
        Bounds { from: header.from.max(own.from), to }
    };
    let is_empty = header.is_empty() || own.is_empty() || both.is_empty();
    if is_empty && !own.is_limit_zero() {
        return Err(ApiError::invalid_range(if header.is_empty() {
            "The lower boundary must be lower than or equal to the upper boundary in the Range header."
        } else {
            "Limit should be greater than or equal to zero."
        }));
    }
    if reading.put && both != Bounds::ALL {
        return Err(ApiError::put_range());
    }
    Ok(both.range())
}

/// The way to the embedded table a parameter is of, and the column of it which it names : `amount`, `projects.clients.name`,
/// `metadata->>label`. What follows it is left out, as PostgREST leaves it out : the libraries which write two filters of a
/// column as a list (`last_seen[0]=gte.…&last_seen[1]=lte.…`, react-admin's) count on it.
pub(super) fn tree_path(text: &str) -> Result<(Path, Field), ApiError> {
    read("tree path", text, text, Reader::tree_path)
}

/// `select=id,amount.sum(),project:projects(name),...spread(a)` : the tree of a `select`. What follows its last item is
/// left out, as PostgREST leaves it out ; so is a `select` which starts with no item.
///
/// # Errors
///
/// `PGRST100` for an item which can not be read.
pub fn select(text: &str) -> Result<Vec<SelectItem>, ApiError> {
    let items = read("select parameter", text, text, Reader::items)?;
    Ok(if items.is_empty() { vec![SelectItem::Star] } else { items })
}

/// What a filter asks of its column.
struct Test {
    negated: bool,
    operator: Operator,
    quantifier: Option<Quantifier>,
    value: Value,
}

impl Test {
    fn on(self, field: Field) -> Condition {
        let Self { negated, operator, quantifier, value } = self;
        Condition { negated, field, operator, quantifier, value }
    }
}

/// An operator by its name.
type Named = (&'static str, fn() -> Operator);

/// The operators which take one value.
const SIMPLE: [Named; 9] = [
    ("neq", || Operator::Neq),
    ("cs", || Operator::Cs),
    ("cd", || Operator::Cd),
    ("ov", || Operator::Ov),
    ("sl", || Operator::Sl),
    ("sr", || Operator::Sr),
    ("nxr", || Operator::Nxr),
    ("nxl", || Operator::Nxl),
    ("adj", || Operator::Adj),
];
/// The ones which may stand for any or all of a list (`eq(any)`).
const OF_MANY: [Named; 9] = [
    ("eq", || Operator::Eq),
    ("gte", || Operator::Gte),
    ("gt", || Operator::Gt),
    ("lte", || Operator::Lte),
    ("lt", || Operator::Lt),
    ("like", || Operator::Like),
    ("ilike", || Operator::Ilike),
    ("match", || Operator::Match),
    ("imatch", || Operator::Imatch),
];
/// The full-text searches.
const SEARCHES: [(&str, TextSearch); 4] = [
    ("fts", TextSearch::Plain),
    ("plfts", TextSearch::PlainTo),
    ("phfts", TextSearch::Phrase),
    ("wfts", TextSearch::Websearch),
];

/// The grammar. Each function names the rule of PostgREST it is.
impl Reader<'_> {
    /// `pIdentifier` : letters, digits, `_`, `$` and spaces ; the ones around it are left out.
    fn identifier(&mut self) -> Read<String> {
        let read = self.run(true, &["letter", "digit"], |found| {
            found.is_alphabetic() || found.is_ascii_digit() || matches!(found, '_' | '$' | ' ')
        })?;
        Ok(read.trim().to_owned())
    }

    /// `sepByDash` : a `-` may stand between two parts of a name, unless it starts an arrow.
    fn by_dashes(&mut self, part: fn(&mut Self) -> Read<String>) -> Read<String> {
        let mut parts = self.some(part, |it| {
            it.attempt(|it| {
                it.one('-')?;
                it.not_before(Some('>'), |found| found == '>')
            })
        })?;
        Ok(if parts.len() == 1 { parts.remove(0) } else { parts.join("-") })
    }

    /// `pQuotedValue` : `"a name, with anything"`, `\` before a character which is meant as it is.
    fn quoted(&mut self) -> Read<String> {
        self.one('"')?;
        let mut read = String::new();
        loop {
            read.push_str(self.run(false, &[], |found| !matches!(found, '\\' | '"'))?);
            if self.maybe(|it| it.one('\\'))?.is_none() {
                break;
            }
            read.push(self.any_of(&[], |_| true)?);
        }
        self.one('"')?;
        Ok(read)
    }

    /// `pFieldName`.
    fn name(&mut self) -> Read<String> {
        self.named("field name (* or [a..z0..9_$])", |it| it.or(Self::quoted, |it| it.by_dashes(Self::identifier)))
    }

    /// `pDelimiter`.
    fn point(&mut self) -> Read<()> {
        self.named("delimiter (.)", |it| it.one('.'))
    }

    /// `pField` without the spaces around it : a column with its path into JSON.
    fn field(&mut self) -> Read<Field> {
        let name = self.name()?;
        let json_path = self.each(Self::json_step)?;
        Ok(Field { name, json_path })
    }

    /// `pJsonOperation` : `->key`, `->>key`, `->0`.
    fn json_step(&mut self) -> Read<JsonStep> {
        let as_text = self.one_of(&[("->>", true), ("->", false)])?;
        let key = self.or(|it| it.attempt(Self::json_place), |it| it.attempt(Self::json_name).map(JsonKey::Name))?;
        Ok(if as_text { JsonStep::DoubleArrow(key) } else { JsonStep::Arrow(key) })
    }

    /// `pJIdx` : digits up to what may follow a path (a `)` is none of it : there they are a name).
    fn json_place(&mut self) -> Read<JsonKey> {
        let minus = self.maybe(|it| it.one('-'))?.is_some();
        let digits = self.run(true, &["digit"], |found| found.is_ascii_digit())?;
        let place = format!("{}{digits}", if minus { "-" } else { "" });
        either!(
            self,
            |it| it.stands_before("->"),
            |it| it.stands_before("::"),
            |it| it.stands_before("."),
            |it| it.stands_before(","),
            |it| it.attempt(Self::end),
        )?;
        Ok(JsonKey::Place(place))
    }

    /// `pJsonKeyName`.
    fn json_name(&mut self) -> Read<String> {
        self.named("any non reserved character different from: .,>()", |it| {
            it.or(Self::quoted, |it| {
                it.by_dashes(|it| {
                    let read = it.run(true, &[], |found| !matches!(found, '(' | '-' | ':' | '.' | ',' | '>' | ')'))?;
                    Ok(read.trim().to_owned())
                })
            })
        })
    }

    /// `try (void $ lookAhead (string …))`.
    fn stands_before(&mut self, word: &str) -> Read<()> {
        self.attempt(|it| it.ahead(|it| it.word(word)))
    }

    /// `pTreePath`, and the path into the JSON of the column.
    fn tree_path(&mut self) -> Read<(Path, Field)> {
        let mut path = self.some(Self::name, Self::point)?;
        let json_path = self.each(Self::json_step)?;
        let name = path.pop().unwrap_or_default();
        Ok((path, Field { name, json_path }))
    }

    /// `pLogicPath` : the way to the embedded table, and the word of the tree (`or`, `not.and`).
    fn logic_path(&mut self) -> Read<(Path, String)> {
        let mut path = self.some(Self::name, Self::point)?;
        let is_negated = path.iter().any(|name| name == "not");
        let word = path.pop().unwrap_or_default();
        path.retain(|name| name != "not");
        Ok((path, if is_negated { format!("not.{word}") } else { word }))
    }

    /// `pColumns`.
    fn columns(&mut self) -> Read<Vec<String>> {
        self.some(Self::name, |it| it.spaced(|it| it.one(',')))
    }

    /// `optionMaybe (try (pFieldName <* aliasSeparator))` : `alias:` (a cast is `::`).
    fn alias(&mut self) -> Read<Option<String>> {
        self.maybe(|it| {
            it.attempt(|it| {
                let alias = it.name()?;
                it.one(':')?;
                it.not_before(Some(':'), |found| found == ':')?;
                Ok(alias)
            })
        })
    }

    /// `optionMaybe (string "::" *> pIdentifier)`.
    fn cast(&mut self) -> Read<Option<String>> {
        self.maybe(|it| {
            it.word("::")?;
            it.identifier()
        })
    }

    /// `pFieldForest` : the items of a `select`.
    fn items(&mut self) -> Read<Vec<SelectItem>> {
        let items = self.maybe(|it| it.some(Self::item, |it| it.spaced(|it| it.one(','))))?;
        Ok(items.unwrap_or_default())
    }

    /// `pFieldTree` : an embedded table, or a column.
    fn item(&mut self) -> Read<SelectItem> {
        let embedded = |it: &mut Self, start: fn(&mut Self) -> Read<Embed>| {
            let embed = it.attempt(start)?;
            it.one('(')?;
            let select = it.items()?;
            it.one(')')?;
            Ok(SelectItem::Embed(Embed { select, ..embed }))
        };
        either!(self, |it| embedded(it, Self::spread), |it| embedded(it, Self::relation), Self::column)
    }

    /// `pRelationSelect` : `project:projects!hint!inner` before its `(`.
    fn relation(&mut self) -> Read<Embed> {
        self.spaced(|it| {
            let alias = it.alias()?;
            let name = it.name()?;
            if name == "count" {
                return Self::nothing();
            }
            let (hint, join) = it.embed_parameters()?;
            it.stands_before("(")?;
            Ok(Embed { name, alias, hint, join, spread: false, select: Vec::new() })
        })
    }

    /// `pSpreadRelationSelect` : `...projects`.
    fn spread(&mut self) -> Read<Embed> {
        self.spaced(|it| {
            it.word("...")?;
            let name = it.name()?;
            let (hint, join) = it.embed_parameters()?;
            it.stands_before("(")?;
            Ok(Embed { name, alias: None, hint, join, spread: true, select: Vec::new() })
        })
    }

    /// `pEmbedParams` : two at most, a hint and a kind of join in any order. Of two hints the first one counts, of two joins
    /// too.
    fn embed_parameters(&mut self) -> Read<(Option<String>, Option<Join>)> {
        let mut read = (None, None);
        for _ in 0..2 {
            let parameter = self.maybe(|it| {
                it.one('!')?;
                either!(
                    it,
                    |it| it.one_of(&[("left", Join::Left), ("inner", Join::Inner)]).map(|join| (None, Some(join))),
                    |it| it.attempt(Self::name).map(|hint| (Some(hint), None)),
                )
            })?;
            if let Some((hint, join)) = parameter {
                read = (read.0.or(hint), read.1.or(join));
            }
        }
        Ok(read)
    }

    /// `pFieldSelect` : `*`, `count()`, or a column with its cast and its aggregate.
    fn column(&mut self) -> Read<SelectItem> {
        self.spaced(|it| {
            either!(
                it,
                |it| it.attempt(|it| {
                    it.word("*")?;
                    it.item_end()?;
                    Ok(SelectItem::Star)
                }),
                |it| it.attempt(|it| {
                    let alias = it.alias()?;
                    it.word("count()")?;
                    let answer_cast = it.cast()?;
                    it.item_end()?;
                    Ok(SelectItem::Aggregate {
                        function: Aggregate::Count,
                        field: None,
                        cast: None,
                        answer_cast,
                        alias,
                    })
                }),
                |it| {
                    let alias = it.alias()?;
                    let field = it.spaced(Self::field)?;
                    let cast = it.cast()?;
                    let function = it.maybe(|it| {
                        it.attempt(|it| {
                            it.one('.')?;
                            let function = it.aggregate()?;
                            it.word("()")?;
                            Ok(function)
                        })
                    })?;
                    let answer_cast = it.cast()?;
                    it.item_end()?;
                    Ok(match function {
                        Some(function) => {
                            SelectItem::Aggregate { function, field: Some(field), cast, answer_cast, alias }
                        }
                        // (A second cast of a column is read and says nothing.)
                        None => SelectItem::Column { field, alias, cast },
                    })
                },
            )
        })
    }

    /// `pAggregation`. (Only the last two are tried as a whole : both start with an `m`.)
    fn aggregate(&mut self) -> Read<Aggregate> {
        either!(
            self,
            |it| it.word("sum").map(|()| Aggregate::Sum),
            |it| it.word("avg").map(|()| Aggregate::Avg),
            |it| it.word("count").map(|()| Aggregate::Count),
            |it| it.one_of(&[("max", Aggregate::Max), ("min", Aggregate::Min)]),
        )
    }

    /// `pEnd` of `pFieldSelect` : an item ends before a `)`, a `,` or the end.
    fn item_end(&mut self) -> Read<()> {
        either!(self, |it| it.stands_before(")"), |it| it.stands_before(","), |it| it.attempt(Self::end))
    }

    /// `pOrder`.
    fn order(&mut self) -> Read<Vec<OrderTerm>> {
        self.some(
            |it| it.spaced(|it| it.or(|it| it.attempt(|it| it.order_term(true)), |it| it.order_term(false))),
            |it| it.one(','),
        )
    }

    /// `pOrderTerm`, or `pOrderRelationTerm` (`projects(name).desc`).
    fn order_term(&mut self, of_relation: bool) -> Read<OrderTerm> {
        let relation = if of_relation { Some(self.name()?) } else { None };
        if of_relation {
            self.one('(')?;
        }
        let field = self.spaced(Self::field)?;
        if of_relation {
            self.one(')')?;
        }
        let pointed = |it: &mut Self, word: &str| {
            it.attempt(|it| {
                it.point()?;
                it.word(word)
            })
        };
        let descending =
            self.maybe(|it| it.or(|it| pointed(it, "asc").map(|()| false), |it| pointed(it, "desc").map(|()| true)))?;
        let end = |it: &mut Self| it.or(|it| it.stands_before(","), |it| it.attempt(Self::end));
        let nulls = self.or(
            |it| {
                let nulls = it.maybe(|it| {
                    it.or(
                        |it| pointed(it, "nullsfirst").map(|()| Nulls::First),
                        |it| pointed(it, "nullslast").map(|()| Nulls::Last),
                    )
                })?;
                end(it)?;
                Ok(nulls)
            },
            |it| end(it).map(|()| None),
        )?;
        Ok(OrderTerm { relation, field, descending, nulls })
    }

    /// `pOpExpr` : `[not.]operator[(modifier)].value`. `value` reads one value.
    fn test(&mut self, value: fn(&mut Self) -> Read<String>) -> Read<Test> {
        let negated = self.or(
            |it| {
                it.attempt(|it| {
                    it.word("not")?;
                    it.point()?;
                    Ok(true)
                })
            },
            |_| Ok(false),
        )?;
        let one = |operator, quantifier, value| Test { negated, operator, quantifier, value: Value::One(value) };
        let start = |it: &mut Self, word: &str| {
            it.attempt(|it| {
                it.word(word)?;
                it.point()
            })
        };
        self.named("operator (eq, gt, ...)", |it| {
            either!(
                it,
                |it| {
                    start(it, "in")?;
                    let value = Value::List(it.list()?);
                    Ok(Test { negated, operator: Operator::In, quantifier: None, value })
                },
                |it| {
                    start(it, "is")?;
                    Ok(one(Operator::Is, None, it.state()?.to_owned()))
                },
                |it| {
                    start(it, "isdistinct")?;
                    Ok(one(Operator::IsDistinct, None, value(it)?))
                },
                |it| it.attempt(|it| {
                    let search = it.one_of(&SEARCHES)?;
                    let configuration = it.maybe(|it| {
                        it.attempt(|it| {
                            it.one('(')?;
                            let configuration = it.identifier()?;
                            it.one(')')?;
                            Ok(configuration)
                        })
                    })?;
                    it.point()?;
                    Ok(one(Operator::Fts(search, configuration), None, value(it)?))
                }),
                |it| it.attempt(|it| {
                    let operator = it.named("unknown single value operator", |it| it.one_of(&SIMPLE))?;
                    it.point()?;
                    Ok(one(operator(), None, value(it)?))
                }),
                |it| it.attempt(|it| {
                    let operator = it.named("unknown single value operator", |it| it.one_of(&OF_MANY))?;
                    let quantifier = it.maybe(|it| {
                        it.attempt(|it| {
                            it.one('(')?;
                            let quantifier = it.or(
                                |it| it.attempt(|it| it.word("any").map(|()| Quantifier::Any)),
                                |it| it.word("all").map(|()| Quantifier::All),
                            )?;
                            it.one(')')?;
                            Ok(quantifier)
                        })
                    })?;
                    it.point()?;
                    Ok(one(operator(), quantifier, value(it)?))
                }),
            )
        })
    }

    /// `pIsVal`, in any case of its letters.
    fn state(&mut self) -> Read<&'static str> {
        let word = |it: &mut Self, word: &'static str| {
            it.attempt(|it| {
                for letter in word.chars() {
                    it.or(|it| it.one(letter), |it| it.one(letter.to_ascii_uppercase()))?;
                }
                Ok(word)
            })
        };
        self.named("isVal: (null, not_null, true, false, unknown)", |it| {
            either!(
                it,
                |it| word(it, "null"),
                |it| word(it, "not_null"),
                |it| word(it, "true"),
                |it| word(it, "false"),
                |it| word(it, "unknown"),
            )
        })
    }

    /// `pSingleVal` : all of the rest.
    fn whole_value(&mut self) -> Read<String> {
        self.run(false, &[], |_| true).map(str::to_owned)
    }

    /// `pListVal` : `(a,"b,c",d)`.
    fn list(&mut self) -> Read<Vec<String>> {
        self.spaced(|it| it.one('('))?;
        let items = self.or(
            |it| it.ahead(|it| it.one(')')).map(|()| Vec::new()),
            |it| it.some(|it| it.or(Self::quoted_item, Self::plain_item), |it| it.one(',')),
        )?;
        self.spaced(|it| it.one(')'))?;
        Ok(items)
    }

    /// `try (pQuotedValue <* notFollowedBy (noneOf ",)"))` : a value between quotes, up to the `,` or the `)` after it.
    fn quoted_item(&mut self) -> Read<String> {
        self.attempt(|it| {
            let value = it.quoted()?;
            it.not_before(None, |found| !matches!(found, ',' | ')'))?;
            Ok(value)
        })
    }

    /// `many (noneOf ",)")`.
    fn plain_item(&mut self) -> Read<String> {
        self.run(false, &[], |found| !matches!(found, ',' | ')')).map(str::to_owned)
    }

    /// `pLogicSingleVal` : the braces of a list hold its commas.
    fn logic_value(&mut self) -> Read<String> {
        either!(
            self,
            Self::quoted_item,
            |it| it.attempt(|it| {
                it.word("{")?;
                let inside = it.run(false, &[], |found| !matches!(found, '{' | '}'))?;
                it.word("}")?;
                Ok(format!("{{{inside}}}"))
            }),
            Self::plain_item,
        )
    }

    /// `pLogicTree` : a condition, or `[not.]and(…)`, `[not.]or(…)`.
    fn logic_tree(&mut self) -> Read<Logic> {
        self.or(
            |it| {
                it.attempt(|it| {
                    let field = it.spaced(Self::field)?;
                    it.point()?;
                    Ok(Logic::Condition(it.test(Self::logic_value)?.on(field)))
                })
            },
            |it| {
                let negated = it.named("negation operator (not)", |it| {
                    it.or(
                        |it| {
                            it.attempt(|it| {
                                it.word("not")?;
                                it.point()?;
                                Ok(true)
                            })
                        },
                        |_| Ok(false),
                    )
                })?;
                let or = it.named("logic operator (and, or)", |it| {
                    it.or(|it| it.attempt(|it| it.word("and").map(|()| false)), |it| it.word("or").map(|()| true))
                })?;
                it.spaced(|it| it.one('('))?;
                let items = it.some(Self::logic_tree, |it| it.spaced(|it| it.one(',')))?;
                it.spaced(|it| it.one(')'))?;
                Ok(Logic::Tree { or, negated, items })
            },
        )
    }
}

/// What the `Prefer` headers of a request ask for, as PostgREST 16.7 reads them : several headers, and several
/// preferences in one, separated by commas, each one as it is written (`count = exact` and `Count=exact` are not known).
/// Of several of one name, the first one known is followed. What is not known (`params=single-object` too, which
/// PostgREST 16.7 no longer knows) is left out, and refused with `handling=strict`.
#[must_use]
pub fn prefer<'a>(headers: impl IntoIterator<Item = &'a str>) -> Prefer {
    let mut prefer = Prefer::default();
    let mut followed: Vec<&str> = Vec::new();
    for header in headers {
        for part in header.split(',') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            let name = part.split_once('=').map_or(part, |(name, _)| name);
            let known = matches!(
                part,
                "return=minimal"
                    | "return=headers-only"
                    | "return=representation"
                    | "count=exact"
                    | "count=planned"
                    | "count=estimated"
                    | "resolution=merge-duplicates"
                    | "resolution=ignore-duplicates"
                    | "missing=default"
                    | "missing=null"
                    | "handling=strict"
                    | "handling=lenient"
                    | "tx=commit"
                    | "tx=rollback"
            ) || part.starts_with("timezone=")
                || part.strip_prefix("max-affected=").is_some_and(|number| number.parse::<u64>().is_ok());
            if !known {
                prefer.unknown.push(part.to_owned());
                continue;
            }
            if followed.contains(&name) {
                continue;
            }
            followed.push(name);
            let value = part.split_once('=').map_or("", |(_, value)| value);
            match name {
                "return" => {
                    prefer.return_ = Some(match value {
                        "minimal" => Return::Minimal,
                        "headers-only" => Return::HeadersOnly,
                        _ => Return::Representation,
                    });
                }
                "count" => {
                    prefer.count = Some(match value {
                        "exact" => Count::Exact,
                        "planned" => Count::Planned,
                        _ => Count::Estimated,
                    });
                }
                "resolution" => {
                    prefer.resolution = Some(if value == "merge-duplicates" {
                        Resolution::MergeDuplicates
                    } else {
                        Resolution::IgnoreDuplicates
                    });
                }
                "missing" => {
                    prefer.missing_default = value == "default";
                    prefer.missing_null = value == "null";
                }
                "handling" => {
                    prefer.strict = value == "strict";
                    prefer.lenient = value == "lenient";
                }
                "tx" => {
                    prefer.rollback = value == "rollback";
                    prefer.commit = value == "commit";
                }
                "timezone" => prefer.timezone = Some(value.to_owned()),
                _ => prefer.max_affected = value.parse::<u64>().ok(),
            }
        }
    }
    prefer
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(name: &str) -> SelectItem {
        SelectItem::Column { field: Field::named(name), alias: None, cast: None }
    }

    fn arrow(name: &str) -> JsonStep {
        JsonStep::Arrow(JsonKey::Name(name.to_owned()))
    }

    fn as_text(name: &str) -> JsonStep {
        JsonStep::DoubleArrow(JsonKey::Name(name.to_owned()))
    }

    fn order(text: &str) -> Result<Vec<OrderTerm>, ApiError> {
        query(&format!("order={text}")).map(|mut query| query.orders.remove(0).1)
    }

    /// The conditions on the table of the request itself.
    fn own(query: &Query) -> Vec<&Condition> {
        query.own_filters().collect()
    }

    fn path(name: &str) -> Path {
        name.split('.').filter(|step| !step.is_empty()).map(str::to_owned).collect()
    }

    #[test]
    fn query_strings_are_decoded_as_postgrest_decodes_them() {
        assert_eq!(decode("a+b%20c%2Cd"), "a b c,d");
        assert_eq!(
            pairs("select=id%2Ctitle&status=eq.todo&flag"),
            [
                ("select".to_owned(), "id,title".to_owned()),
                ("status".to_owned(), "eq.todo".to_owned()),
                ("flag".to_owned(), String::new()),
            ]
        );
    }

    #[test]
    fn selects_of_the_suite_are_read() {
        assert_eq!(select("*").expect("read"), [SelectItem::Star]);
        assert_eq!(select("").expect("read"), [SelectItem::Star]);
        let read =
            select("id, name:title, priority_text:priority::text, points:metadata->points, label:metadata->>label")
                .expect("read");
        assert_eq!(read[0], column("id"));
        assert_eq!(
            read[1],
            SelectItem::Column { field: Field::named("title"), alias: Some("name".to_owned()), cast: None }
        );
        assert_eq!(
            read[2],
            SelectItem::Column {
                field: Field::named("priority"),
                alias: Some("priority_text".to_owned()),
                cast: Some("text".to_owned())
            }
        );
        assert_eq!(
            read[3],
            SelectItem::Column {
                field: Field { name: "metadata".to_owned(), json_path: vec![arrow("points")] },
                alias: Some("points".to_owned()),
                cast: None
            }
        );
        assert_eq!(
            read[4],
            SelectItem::Column {
                field: Field { name: "metadata".to_owned(), json_path: vec![as_text("label")] },
                alias: Some("label".to_owned()),
                cast: None
            }
        );

        let embedded = select("id, title, project:projects(name)").expect("read");
        assert_eq!(
            embedded[2],
            SelectItem::Embed(Embed {
                name: "projects".to_owned(),
                alias: Some("project".to_owned()),
                hint: None,
                join: None,
                spread: false,
                select: vec![column("name")],
            })
        );
        let counted = select("name, tasks(count)").expect("read");
        assert_eq!(
            counted[1],
            SelectItem::Embed(Embed {
                name: "tasks".to_owned(),
                alias: None,
                hint: None,
                join: None,
                spread: false,
                select: vec![column("count")],
            })
        );
        let hinted = select(
            "title, assignee:profiles!tasks_assignee_id_fkey(username), creator:profiles!tasks_created_by_fkey(username)",
        )
        .expect("read");
        let SelectItem::Embed(assignee) = &hinted[1] else { panic!("an embed : {hinted:?}") };
        assert_eq!(assignee.hint.as_deref(), Some("tasks_assignee_id_fkey"));
        assert_eq!(assignee.alias.as_deref(), Some("assignee"));
        let inner = select("title, projects!inner(name)").expect("read");
        let SelectItem::Embed(projects) = &inner[1] else { panic!("an embed") };
        assert_eq!(projects.join, Some(Join::Inner));
        assert_eq!(projects.hint, None);
        let spread = select("title, ...projects(project_name:name)").expect("read");
        let SelectItem::Embed(spread) = &spread[1] else { panic!("an embed") };
        assert!(spread.spread);
        assert_eq!(
            spread.select,
            [SelectItem::Column { field: Field::named("name"), alias: Some("project_name".to_owned()), cast: None }]
        );
        let board = select(
            "id, title, status, priority, project:projects(name), assignee:profiles!tasks_assignee_id_fkey(username), labels(name)",
        )
        .expect("read");
        assert_eq!(board.len(), 7);
        let members = select("role, teams(name), profiles(username)").expect("read");
        assert_eq!(members.len(), 3);
        let nested = select("name, slug, team_members(user_id, role)").expect("read");
        let SelectItem::Embed(team_members) = &nested[2] else { panic!("an embed") };
        assert_eq!(team_members.select, [column("user_id"), column("role")]);
        assert_eq!(select("\"odd name\"").expect("read"), [column("odd name")]);
        assert_eq!(select("odd name , id").expect("read"), [column("odd name"), column("id")]);
    }

    /// An aggregate : its function, its column, its casts, its alias.
    fn aggregate(
        function: Aggregate,
        field: Option<&str>,
        cast: Option<&str>,
        answer_cast: Option<&str>,
        alias: Option<&str>,
    ) -> SelectItem {
        SelectItem::Aggregate {
            function,
            field: field.map(Field::named),
            cast: cast.map(str::to_owned),
            answer_cast: answer_cast.map(str::to_owned),
            alias: alias.map(str::to_owned),
        }
    }

    #[test]
    fn aggregates_are_read() {
        assert_eq!(select("count()").expect("read"), [aggregate(Aggregate::Count, None, None, None, None)]);
        assert_eq!(
            select("total:count()::text").expect("read"),
            [aggregate(Aggregate::Count, None, None, Some("text"), Some("total"))]
        );
        assert_eq!(
            select("done, estimate.sum(), low:points.min(), points.max(), points.avg()::double precision, id.count()")
                .expect("read"),
            [
                column("done"),
                aggregate(Aggregate::Sum, Some("estimate"), None, None, None),
                aggregate(Aggregate::Min, Some("points"), None, None, Some("low")),
                aggregate(Aggregate::Max, Some("points"), None, None, None),
                aggregate(Aggregate::Avg, Some("points"), None, Some("double precision"), None),
                aggregate(Aggregate::Count, Some("id"), None, None, None),
            ]
        );
        assert_eq!(
            select("total:meta->>score::int.sum()::text").expect("read"),
            [SelectItem::Aggregate {
                function: Aggregate::Sum,
                field: Some(Field { name: "meta".to_owned(), json_path: vec![as_text("score")] }),
                cast: Some("int".to_owned()),
                answer_cast: Some("text".to_owned()),
                alias: Some("total".to_owned()),
            }]
        );
        // `count` alone is a column (PostgreSQL makes it the number of rows), `sum()` alone an embedded table.
        assert_eq!(select("count").expect("read"), [column("count")]);
        let embedded = select("sum()").expect("read");
        let SelectItem::Embed(embed) = &embedded[0] else { panic!("an embed : {embedded:?}") };
        assert_eq!((embed.name.as_str(), embed.select.len()), ("sum", 0));
        // Nothing asked of an embedded table is nothing, `*` is everything.
        let SelectItem::Embed(all) = &select("projects(*)").expect("read")[0] else { panic!("an embed") };
        assert_eq!(all.select, [SelectItem::Star]);
    }

    /// What PostgREST 16.7 (Supabase) says of a `select` it can not read, recorded on 16 Dec 2026 : the text, the column,
    /// the details.
    #[test]
    fn a_select_which_can_not_be_read_is_said_as_postgrest_says_it() {
        const START: &str = "\"...\", field name (* or [a..z0..9_$]), \"*\" or \"count()\"";
        let cases = [
            ("id,", 4, format!("unexpected end of input expecting {START}")),
            ("id,,title", 4, format!("unexpected \",\" expecting {START}")),
            (
                "projects(name",
                14,
                "unexpected end of input expecting letter, digit, \"-\", \"->>\", \"->\", \"::\", \".\", \")\", \",\" or end of input"
                    .to_owned(),
            ),
            (
                "estimate.median()",
                10,
                "unexpected \"m\" expecting \"sum\", \"avg\", \"count\", \"max\" or \"min\"".to_owned(),
            ),
            ("estimate.sum(", 13, "unexpected end of input expecting \"()\"".to_owned()),
            ("estimate.sum", 13, "unexpected end of input expecting \"()\"".to_owned()),
            ("estimate.sum(1)", 13, "unexpected \"1\" expecting \"()\"".to_owned()),
            ("estimate.sum()::", 17, "unexpected end of input expecting letter or digit".to_owned()),
        ];
        for (text, at, details) in cases {
            let error = select(text).expect_err(text);
            assert_eq!(
                (error.code.as_str(), error.message),
                ("PGRST100", format!("\"failed to parse select parameter ({text})\" (line 1, column {at})"))
            );
            assert_eq!(*error.details, serde_json::json!(details), "{text}");
        }
        let chained = select("estimate.sum().avg()").expect_err("refused");
        assert_eq!(chained.message, "\"failed to parse select parameter (estimate.sum().avg())\" (line 1, column 15)");
        assert_eq!(
            *chained.details,
            serde_json::json!("unexpected '.' expecting \"::\", \")\", \",\" or end of input")
        );
        // A cast is words : nothing else of it reaches the statement.
        assert!(select("id::text[]").is_err());
        assert!(select("id::\"text); drop table x; --\"").is_err());
        assert!(select("id::text;drop").is_err());
        // What follows the last item is left out, as is a select which starts with none.
        assert_eq!(select("id)").expect("read"), [column("id")]);
        assert_eq!(select("*.count()").expect("read"), [SelectItem::Star]);
        assert_eq!(select("(id)").expect("read"), [SelectItem::Star]);
    }

    #[test]
    fn filters_of_the_suite_are_read() {
        let read = query("select=id,title&priority=gte.2&priority=lt.5&status=neq.done&order=id.asc").expect("read");
        assert_eq!(own(&read).len(), 3);
        assert_eq!(own(&read)[0].operator, Operator::Gte);
        assert_eq!(own(&read)[0].value, Value::One("2".to_owned()));
        let by_id = OrderTerm { relation: None, field: Field::named("id"), descending: Some(false), nulls: None };
        assert_eq!(read.orders, [(Path::new(), vec![by_id])]);

        let read = query("title=like(any).%7B%25pad%25,%25mirror%25%7D").expect("read");
        assert_eq!(own(&read)[0].quantifier, Some(Quantifier::Any));
        assert_eq!(own(&read)[0].value, Value::One("{%pad%,%mirror%}".to_owned()));

        let read = query("status=in.(todo,doing)&assignee_id=is.null&tags=not.cs.%7Burgent%7D").expect("read");
        let [listed, null, not] = own(&read)[..] else { panic!("three conditions") };
        assert_eq!(listed.value, Value::List(vec!["todo".to_owned(), "doing".to_owned()]));
        assert_eq!((null.operator.clone(), null.value.clone()), (Operator::Is, Value::One("null".to_owned())));
        assert!(not.negated);
        assert_eq!(not.operator, Operator::Cs);

        let read = query("search=wfts(english).launch%20pad&metadata->>label=eq.hot").expect("read");
        let [search, json] = own(&read)[..] else { panic!("two conditions") };
        assert_eq!(search.operator, Operator::Fts(TextSearch::Websearch, Some("english".to_owned())));
        assert_eq!(search.value, Value::One("launch pad".to_owned()));
        assert_eq!(json.field.json_path, [as_text("label")]);

        let read = query("projects.name=eq.Telescope&tasks.order=title.desc&tasks.limit=1").expect("read");
        assert_eq!((read.filters.len(), &read.filters[0].0), (1, &path("projects")));
        assert_eq!((&read.orders[0].0, read.orders[0].1[0].descending), (&path("tasks"), Some(true)));
        assert_eq!(read.ranges, [("tasks.limit".to_owned(), Range { offset: 0, limit: Some(1) })]);
    }

    #[test]
    fn a_filter_is_of_the_column_its_name_starts_with() {
        let filters = |text: &str| query(text).expect(text).filters;
        assert_eq!(filters("seen[0]=gte.1&seen[1]=lte.2"), filters("seen=gte.1&seen=lte.2"));
        assert_eq!(filters("seen%5B%5D=eq.1"), filters("seen=eq.1"));
        let error = query("[0]=eq.1").expect_err("no name");
        assert_eq!(error.message, "\"failed to parse tree path ([0])\" (line 1, column 1)");
        let error = query("tasks.=eq.1").expect_err("no name");
        assert_eq!(error.message, "\"failed to parse tree path (tasks.)\" (line 1, column 7)");
    }

    #[test]
    fn logic_trees_nest() {
        let read = query("or=(and(status.eq.todo,priority.gte.3),title.ilike.*mirror*)").expect("read");
        let (_, Logic::Tree { or: true, negated: false, items }) = &read.logic[0] else { panic!("a tree : {read:?}") };
        let [Logic::Tree { or: false, items: inner, .. }, Logic::Condition(like)] = &items[..] else {
            panic!("a tree and a condition : {items:?}")
        };
        assert_eq!(inner.len(), 2);
        assert_eq!(like.value, Value::One("*mirror*".to_owned()));

        let read = query("not.or=(a.eq.%22x,y%22,b.in.(1,2),c.eq(any).{1,2})").expect("read");
        let (_, Logic::Tree { negated: true, items, .. }) = &read.logic[0] else { panic!("a tree : {read:?}") };
        let [Logic::Condition(quoted), Logic::Condition(listed), Logic::Condition(braces)] = &items[..] else {
            panic!("three conditions : {items:?}")
        };
        assert_eq!(quoted.value, Value::One("x,y".to_owned()));
        assert_eq!(listed.value, Value::List(vec!["1".to_owned(), "2".to_owned()]));
        assert_eq!(braces.value, Value::One("{1,2}".to_owned()), "its commas are its own");
        let read = query("a.not.b.and=(id.eq.1)").expect("read");
        let (of, Logic::Tree { negated, .. }) = &read.logic[0] else { panic!("a tree : {read:?}") };
        assert_eq!((of, *negated), (&path("a.b"), true));
    }

    #[test]
    fn an_unknown_operator_is_said_as_postgrest_says_it() {
        let error = query("priority=nope.1").expect_err("refused");
        assert_eq!(error.message, "\"failed to parse filter (nope.1)\" (line 1, column 1)");
        assert_eq!(*error.details, serde_json::json!("unexpected \"p\" expecting \"not\" or operator (eq, gt, ...)"));
        let error = query("priority=foo.1").expect_err("refused");
        assert_eq!(*error.details, serde_json::json!("unexpected \"f\" expecting \"not\" or operator (eq, gt, ...)"));
    }

    #[test]
    fn a_value_which_is_no_filter_is_an_argument_of_a_call_by_get() {
        let called = |text: &str| query_for(text, Reading { call: true, ..Reading::default() });
        let read = called("a=40&b=2&select=title&title=eq.x&order=title&c.d=5").expect("read");
        let given: Vec<(&str, &str)> =
            read.arguments.iter().map(|(name, value)| (name.as_str(), value.as_str())).collect();
        assert_eq!(given, [("a", "40"), ("b", "2"), ("d", "5")]);
        assert_eq!((read.select, read.filters.len(), read.orders.len()), (vec![column("title")], 1, 1));
        // For a table, a parameter without an operator is a filter which can not be read.
        assert_eq!(query("status=todo").map_err(|error| error.code), Err("PGRST100".to_owned()));
        for value in ["1", "{ __typename }", "eq", "nope.1", "EQ.1", "nothing", "fts(english)", "x.y", "", "eq1", "is"]
        {
            let read = called(&format!("a={value}")).expect(value);
            assert_eq!((read.arguments.len(), read.filters.len()), (1, 0), "{value}");
        }
        for value in ["eq.1", "not.eq.1", "in.(1,2)", "is.null", "fts(english).cat", "eq(any).{1,2}", "adj.[1,2)"] {
            let read = called(&format!("a={value}")).expect(value);
            assert_eq!((read.arguments.len(), read.filters.len()), (0, 1), "{value}");
        }
        // What starts as a filter and goes on as none is refused.
        for value in ["not.x", "in.1", "is.x"] {
            assert_eq!(
                called(&format!("a={value}")).map_err(|error| error.code),
                Err("PGRST100".to_owned()),
                "{value}"
            );
        }
    }

    /// Recorded on PostgREST 16.8 (29 Dec 2026).
    #[test]
    fn ranges_are_read_as_postgrest_reads_them() {
        let read = |text: &str, reading: Reading<'_>| {
            query_for(text, reading).map(|query| (query.range.offset, query.range.limit)).map_err(|error| error.code)
        };
        let plain = |text: &str| read(text, Reading::default());
        let header = |range: &str, text: &str| read(text, Reading { range: Some(range), ..Reading::default() });
        let refused = Err("PGRST103".to_owned());
        assert_eq!(plain(""), Ok((0, None)));
        assert_eq!(plain("limit=2&offset=1"), Ok((1, Some(2))));
        assert_eq!(plain("limit=1&limit=2"), Ok((0, Some(2))));
        assert_eq!(plain("limit=x"), Ok((0, None)));
        assert_eq!(plain("limit=0"), Ok((0, Some(0))));
        assert_eq!(plain("offset=-1"), Ok((0, None)));
        assert_eq!(plain("limit=-1"), refused);
        assert_eq!(header("0-1", ""), Ok((0, Some(2))));
        assert_eq!(header("1-", "limit=1"), refused);
        assert_eq!(header("0-", "limit=1"), Ok((0, Some(1))));
        assert_eq!(header("2-1", ""), refused);
        for other in ["items=0-1", "bytes=0-0", "-2", "x", "0-1,3-4", ""] {
            assert_eq!(header(other, ""), Ok((0, None)), "{other}");
        }
        assert_eq!(read("limit=1", Reading { put: true, ..Reading::default() }), Err("PGRST114".to_owned()));
        assert_eq!(read("", Reading { put: true, ..Reading::default() }), Ok((0, None)));
    }

    /// The first one of `select`, `columns` and `on_conflict` counts, of the orders of one table too ; one without a value says
    /// nothing, and `;` parts the parameters as `&` does.
    #[test]
    fn a_parameter_which_is_there_twice() {
        assert_eq!(query("select=id&select=name").expect("read").select, [column("id")]);
        assert_eq!(query("select&select=name").expect("read").select, [SelectItem::Star]);
        assert_eq!(query("id&flag").expect("read"), query("").expect("read"));
        assert_eq!(query("select=id;order=id").expect("read"), query("select=id&order=id").expect("read"));
        assert_eq!(query("columns=b,a,b").expect("read").columns, Some(vec!["a".to_owned(), "b".to_owned()]));
        assert_eq!(query("on_conflict=b,a").expect("read").on_conflict, Some(vec!["b".to_owned(), "a".to_owned()]));
        assert!(query("columns=").is_err());
    }

    #[test]
    fn orders_take_their_directions_and_nulls() {
        let terms = order("due_on.asc.nullsfirst,id.desc").expect("read");
        assert_eq!(terms[0].nulls, Some(Nulls::First));
        assert_eq!(terms[0].descending, Some(false));
        assert_eq!(terms[1].descending, Some(true));
        // By a column of an embedded table, its path into JSON with it.
        let terms = order("projects(name).desc.nullslast, project(meta->>tier),id").expect("read");
        assert_eq!(terms[0].relation.as_deref(), Some("projects"));
        assert_eq!((terms[0].descending, terms[0].nulls), (Some(true), Some(Nulls::Last)));
        assert_eq!(terms[1].relation.as_deref(), Some("project"));
        assert_eq!(terms[1].field.json_path, [as_text("tier")]);
        assert_eq!((terms[2].relation.clone(), terms[2].field.name.as_str()), (None, "id"));
    }

    /// Recorded on PostgREST 16.7 (16 Dec 2026), as the ones of a `select`.
    #[test]
    fn an_order_which_can_not_be_read_is_said_as_postgrest_says_it() {
        let cases = [
            ("id.up", 4, "unexpected \"u\" expecting \"asc\", \"desc\", \"nullsfirst\" or \"nullslast\""),
            ("", 1, "unexpected end of input expecting field name (* or [a..z0..9_$])"),
            ("id,", 4, "unexpected end of input expecting field name (* or [a..z0..9_$])"),
            ("id.desc.up", 9, "unexpected \"u\" expecting \"nullsfirst\" or \"nullslast\""),
            ("id.desc.nullslast.x", 18, "unexpected '.' expecting \",\" or end of input"),
            (
                "estimate.sum().desc",
                10,
                "unexpected \"s\" expecting \"asc\", \"desc\", \"nullsfirst\" or \"nullslast\"",
            ),
        ];
        for (text, at, details) in cases {
            let error = order(text).expect_err(text);
            assert_eq!(error.message, format!("\"failed to parse order ({text})\" (line 1, column {at})"));
            assert_eq!(*error.details, serde_json::json!(details), "{text}");
        }
    }

    #[test]
    fn a_path_into_json_is_named_by_its_last_key() {
        let named = |text: &str| {
            let SelectItem::Column { field, .. } = select(text).expect("read").remove(0) else { panic!("a column") };
            field.json_name().map(str::to_owned)
        };
        assert_eq!(named("meta->points").as_deref(), Some("points"));
        assert_eq!(named("meta->>label").as_deref(), Some("label"));
        assert_eq!(named("meta->tags->0").as_deref(), Some("tags"));
        assert_eq!(named("meta->0").as_deref(), Some("meta"));
        assert_eq!(named("meta->\"0\"").as_deref(), Some("0"), "a name between quotes is no place");
        assert_eq!(named("meta"), None);
    }

    #[test]
    fn preferences_are_read_from_every_header() {
        let read = prefer(["count=exact, return=representation", "resolution=merge-duplicates", "nothing=here"]);
        assert_eq!(read.count, Some(Count::Exact));
        assert_eq!(read.return_, Some(Return::Representation));
        assert_eq!(read.resolution, Some(Resolution::MergeDuplicates));
        assert_eq!(read.unknown, ["nothing=here"]);
        assert!(prefer(["return=minimal,tx=rollback"]).rollback);
        // As PostgREST 16.7 reads them (17 Dec 2026) : the first of one name, each part as it is written.
        assert_eq!(prefer(["count=exact, count=planned"]).count, Some(Count::Exact));
        assert_eq!(prefer(["count=bogus, count=planned"]).count, Some(Count::Planned), "the first one known");
        let lenient = prefer(["handling=lenient", "handling=strict"]);
        assert!(lenient.lenient && !lenient.strict);
        assert_eq!(prefer(["count = exact", "Count=exact"]).unknown, ["count = exact", "Count=exact"]);
        assert_eq!(prefer(["handling=strict,  count=exact ,bogus"]).unknown, ["bogus"]);
        assert_eq!(prefer(["params=single-object"]).unknown, ["params=single-object"]);
        assert_eq!(prefer(["max-affected=abc"]).unknown, ["max-affected=abc"]);
        assert_eq!(prefer(["timezone="]).timezone.as_deref(), Some(""), "the database refuses it");
        assert!(prefer(["missing=null"]).missing_null);
        assert_eq!(prefer(["max-affected=5"]).most_affected(), None, "without handling=strict");
        assert_eq!(prefer(["max-affected=5, handling=strict"]).most_affected(), Some(5));
    }

    /// `Preference-Applied` as PostgREST 16.7 said it (17 Dec 2026), for each thing a request does. `tx` is said as with
    /// `db-tx-end = commit-allow-override`, which the engine follows.
    #[test]
    fn preference_applied_is_said_as_postgrest_says_it() {
        use crate::rest::Act;
        let applied = |header: &str, act: Act| prefer([header]).applied(act);
        for (header, act, said) in [
            (
                "tx=rollback, count=exact, handling=strict, timezone=UTC",
                Act::Read,
                Some("count=exact, tx=rollback, handling=strict, timezone=UTC"),
            ),
            ("timezone=UTC, count=exact", Act::Read, Some("count=exact, timezone=UTC")),
            ("bogus=1, count=exact", Act::Read, Some("count=exact")),
            ("handling=lenient", Act::Read, Some("handling=lenient")),
            ("handling=strict, max-affected=1", Act::Read, Some("handling=strict")),
            ("return=representation", Act::Read, None),
            ("missing=default", Act::Read, None),
            ("max-affected=5", Act::Read, None),
            (
                "tx=rollback, return=representation, count=exact, handling=strict, missing=default, resolution=merge-duplicates, timezone=UTC, max-affected=5",
                Act::Insert,
                Some(
                    "resolution=merge-duplicates, missing=default, return=representation, count=exact, tx=rollback, handling=strict, timezone=UTC",
                ),
            ),
            ("return=minimal, max-affected=1, handling=strict", Act::Insert, Some("return=minimal, handling=strict")),
            ("missing=null, handling=strict", Act::Insert, Some("missing=null, handling=strict")),
            (
                "max-affected=5, handling=strict, tx=rollback, return=representation, count=exact, timezone=UTC",
                Act::Update,
                Some("return=representation, count=exact, tx=rollback, handling=strict, timezone=UTC, max-affected=5"),
            ),
            (
                "missing=default, resolution=merge-duplicates, return=minimal",
                Act::Update,
                Some("missing=default, return=minimal"),
            ),
            ("max-affected=1", Act::Update, None),
            (
                "tx=rollback, count=exact, return=representation, handling=strict, max-affected=5",
                Act::Delete,
                Some("return=representation, count=exact, tx=rollback, handling=strict, max-affected=5"),
            ),
            ("missing=default, resolution=merge-duplicates, return=minimal", Act::Delete, Some("return=minimal")),
            (
                "tx=rollback, return=representation, handling=strict",
                Act::Put,
                Some("return=representation, tx=rollback, handling=strict"),
            ),
            (
                "missing=default, resolution=merge-duplicates, return=minimal, max-affected=1, handling=strict",
                Act::Put,
                Some("return=minimal, handling=strict"),
            ),
            ("timezone=Asia/Kolkata, count=exact", Act::Put, Some("count=exact, timezone=Asia/Kolkata")),
            (
                "handling=strict, max-affected=5, count=exact",
                Act::Call,
                Some("count=exact, handling=strict, max-affected=5"),
            ),
            ("return=minimal, missing=default, resolution=merge-duplicates", Act::Call, None),
            ("params=single-object, tx=rollback", Act::Call, Some("tx=rollback")),
            ("timezone=Asia/Kolkata, return=headers-only", Act::Call, Some("timezone=Asia/Kolkata")),
        ] {
            assert_eq!(applied(header, act).as_deref(), said, "{header} ({act:?})");
        }
    }

    #[test]
    fn columns_and_conflicts_lose_their_quotes() {
        let read = query("columns=%22name%22,%22color%22&on_conflict=name").expect("read");
        assert_eq!(read.columns, Some(vec!["color".to_owned(), "name".to_owned()]), "in the order of their names");
        assert_eq!(read.on_conflict, Some(vec!["name".to_owned()]));
    }
}
