//! `SELECT` : the `$select` operator, with the helpers the backend uses in it.

use am_value::js::value::{as_number, is_truthy};
use bson::{Bson, Document};

use super::{
    Builder, Built, CATALOG, Dialect, Error, LongList, Options, Paging, Result, is_operator, is_primitive, message,
    mongo, number_text, refused,
};

/// What a condition on a column says.
pub(super) enum Compared {
    /// What follows the column : `> ?`, `IN (?, ?)`.
    After(String),
    /// The whole condition : it names the column itself, or needs none.
    Whole(String),
}

/// The key of an object which stands for a number a condition compares with, and which is written as a number of any size
/// and with any fraction, whatever type the column beside it has (`{ $gt: { $number: 1.5 } }`). Only the backend writes it,
/// for a server which would read the number as the type of the column ([`Dialect::reads_types`]).
pub const NUMBER: &str = "$number";

/// The `SELECT` statement for a query (`sql.$select(query)`).
///
/// # Errors
///
/// The message json-sql-builder2 throws for a query it refuses, or [`Error::Unsupported`].
pub fn select(dialect: Dialect, query: &Document, options: Options) -> Result<Built> {
    let mut builder = Builder::new(dialect, options);
    let sql = builder.select(query)?;
    Ok(builder.built(sql))
}

/// Whether a helper of `$select` is one of this dialect. `None` for a name which is no helper of `$select`.
fn helper_of(dialect: Dialect, key: &str) -> Option<bool> {
    Some(match key {
        "$distinct" | "$columns" | "$from" | "$where" | "$groupBy" | "$orderBy" => true,
        "$top" | "$ssFetch" => dialect.paging == Paging::TopAndFetch,
        "$orOffset" | "$orFetch" => dialect.paging == Paging::OffsetFetch,
        "$limit" | "$offset" => matches!(dialect.paging, Paging::LimitOffset { .. }),
        _ => return None,
    })
}

impl Builder {
    fn select(&mut self, query: &Document) -> Result<String> {
        // A key without a value is no key.
        let given = |name: &str| query.get(name).filter(|value| !matches!(value, Bson::Undefined));

        // Columns can be named next to the helpers (`count: { $count: '*' }`) instead of in `$columns`.
        let mut named = Document::new();
        let has_columns = query.get("$columns").is_some_and(is_truthy);
        for (key, value) in query {
            if is_operator(key) {
                // A helper of another dialect is refused, unless it comes without a value.
                match helper_of(self.dialect, key) {
                    Some(true) => {}
                    Some(false) if matches!(value, Bson::Undefined) => {}
                    _ => return Err(Error::Unsupported),
                }
            } else if has_columns {
                return Err(Error::Unsupported);
            } else {
                named.insert(key.clone(), value.clone());
            }
        }
        if self.dialect.paging == (Paging::LimitOffset { offset_needs_limit: true })
            && query.get("$offset").is_some_and(is_truthy)
            && !query.get("$limit").is_some_and(is_truthy)
        {
            return message("Error. Can't use '$offset' without '$limit'.");
        }

        let mut sql = String::from("SELECT");
        if let Some(top) = given("$top") {
            if as_number(top).is_none() {
                return Err(Error::Unsupported);
            }
            let place = self.add_value(top)?;
            sql.push_str(" TOP(");
            sql.push_str(&place);
            sql.push(')');
        }
        match given("$distinct") {
            None | Some(Bson::Boolean(false)) => {}
            Some(Bson::Boolean(true)) => sql.push_str(" DISTINCT"),
            Some(_) => return Err(Error::Unsupported),
        }

        let columns = if has_columns {
            match query.get("$columns") {
                Some(Bson::Document(columns)) => self.columns(columns)?,
                _ => return Err(Error::Unsupported),
            }
        } else if named.is_empty() {
            "*".to_owned()
        } else {
            self.columns(&named)?
        };
        push_part(&mut sql, "", &columns);

        match given("$from") {
            Some(Bson::String(table)) => push_part(&mut sql, "FROM ", &self.quote(table)?),
            _ => return Err(Error::Unsupported),
        }
        match given("$where") {
            None => {}
            Some(Bson::Document(conditions)) => {
                let conditions = self.conditions(conditions)?;
                push_part(&mut sql, "WHERE ", &conditions);
            }
            Some(_) => return Err(Error::Unsupported),
        }
        if let Some(group) = given("$groupBy") {
            let group = self.group_by(group)?;
            push_part(&mut sql, "GROUP BY ", &group);
        }
        if let Some(order) = given("$orderBy") {
            let order = self.order_by(order)?;
            push_part(&mut sql, "ORDER BY ", &order);
        }
        if let Some(fetch) = given("$ssFetch") {
            let Bson::Document(fetch) = fetch else { return Err(Error::Unsupported) };
            let skip = row_count(fetch.get("$skip"), "$skip")?;
            let rows = row_count(fetch.get("$fetch"), "$fetch")?;
            push_part(&mut sql, "", &format!("OFFSET {skip} ROWS FETCH FIRST {rows} ROWS ONLY"));
        }
        if let Some(offset) = given("$orOffset") {
            let rows = number_text(offset).ok_or(Error::Unsupported)?;
            push_part(&mut sql, "", &format!("OFFSET {rows} ROWS"));
        }
        if let Some(fetch) = given("$orFetch") {
            let rows = number_text(fetch).ok_or(Error::Unsupported)?;
            push_part(&mut sql, "", &format!("FETCH NEXT {rows} ROWS ONLY"));
        }
        for (name, keyword) in [("$limit", "LIMIT "), ("$offset", "OFFSET ")] {
            if let Some(rows) = given(name) {
                if as_number(rows).is_none() {
                    return Err(Error::Unsupported);
                }
                let place = self.add_value(rows)?;
                push_part(&mut sql, keyword, &place);
            }
        }
        Ok(sql)
    }

    /// The columns of a `SELECT` : `{ name: 1, total: { $count: '*' }, id: 'alias' }`.
    fn columns(&mut self, columns: &Document) -> Result<String> {
        let mut parts: Vec<String> = Vec::with_capacity(columns.len());
        for (key, value) in columns {
            match value {
                Bson::Boolean(true) => parts.push(self.quote(key)?),
                Bson::Boolean(false) => {}
                Bson::String(alias) => parts.push(format!("{} AS {}", self.quote(key)?, self.quote(alias)?)),
                Bson::Document(expression) => {
                    // The one expression the backend selects : how many rows there are.
                    let is_count_of_all = expression.len() == 1 && expression.get_str("$count").ok() == Some("*");
                    if !is_count_of_all {
                        return Err(Error::Unsupported);
                    }
                    parts.push(format!("COUNT(*) AS {}", self.quote(key)?));
                }
                other => match as_number(other) {
                    Some(1.0) => parts.push(self.quote(key)?),
                    Some(0.0) => {}
                    _ => return Err(Error::Unsupported),
                },
            }
        }
        Ok(parts.join(", "))
    }

    /// `GROUP BY` : `'city'`, `['city', 'state']`, `{ city: 1, state: true }` (a column which is `0` or `false` is
    /// left out), and where the dialect takes them `{ name: { $rollup | $cube | $groupingSets: { ... } } }`.
    fn group_by(&mut self, group: &Bson) -> Result<String> {
        const NAME: &str = "$groupBy";
        match group {
            Bson::String(column) => self.quote(column),
            Bson::Array(columns) => {
                let mut parts = Vec::with_capacity(columns.len());
                for column in columns {
                    match column {
                        Bson::String(column) => parts.push(self.quote(column)?),
                        other => return refused_item(NAME, "Array", "String", other),
                    }
                }
                Ok(parts.join(", "))
            }
            Bson::Document(columns) => {
                let allowed = if self.dialect.grouping_sets { "Boolean, Number, Object" } else { "Boolean, Number" };
                let mut parts = Vec::new();
                for (key, value) in columns {
                    let part = match value {
                        Bson::Document(sets) if self.dialect.grouping_sets => self.grouping_sets(sets)?,
                        Bson::Boolean(true) => self.quote(key)?,
                        Bson::Boolean(false) => String::new(),
                        Bson::Null => return not_allowed(NAME, "Object->Boolean"),
                        other => match as_number(other) {
                            Some(1.0) => self.quote(key)?,
                            Some(0.0) => String::new(),
                            Some(_) => return not_allowed(NAME, "Object->Number"),
                            None => return refused_item(NAME, "Object", allowed, other),
                        },
                    };
                    if !part.is_empty() {
                        parts.push(part);
                    }
                }
                Ok(parts.join(", "))
            }
            // `null` passes for an object without columns.
            Bson::Null => Ok(String::new()),
            Bson::Boolean(_) | Bson::Int32(_) | Bson::Int64(_) | Bson::Double(_) => message(format!(
                "Using Helper '{NAME}' must be type of 'Object, Array, String', but got Type '{}' with value '{}'",
                type_name(group).unwrap_or("undefined"),
                am_value::json::to_string(group)
            )),
            _ => Err(Error::Unsupported),
        }
    }

    /// `ROLLUP (...)`, `CUBE (...)` and `GROUPING SETS (...)` of a `GROUP BY`.
    fn grouping_sets(&mut self, sets: &Document) -> Result<String> {
        const KEYWORDS: [(&str, &str); 3] =
            [("$rollup", "ROLLUP"), ("$cube", "CUBE"), ("$groupingSets", "GROUPING SETS")];
        // Every key has to be one of the three helpers. The message shows the object as `link` made it.
        for key in sets.keys() {
            let refusal = if !is_operator(key) {
                format!("Identifier with Name \"{key}\" detected. Please check your query.")
            } else if !KEYWORDS.iter().any(|(name, _)| name == key) {
                format!("the Helper with the Name \"{key}\" is not permitted by Syntax.")
            } else {
                continue;
            };
            let linked = am_value::json::to_string(&Bson::Document(linked_sets(sets)));
            return message(format!("Execute Query {linked} {refusal}"));
        }
        let mut sql = String::new();
        for (name, keyword) in KEYWORDS {
            match sets.get(name) {
                None | Some(Bson::Undefined | Bson::Null) => {}
                Some(Bson::Document(items)) => {
                    // No columns : nothing is written.
                    let items = self.grouping_items(name, items)?;
                    if !items.is_empty() {
                        sql.push_str(&format!("{keyword} ({items})"));
                    }
                }
                Some(other) => {
                    return message(format!(
                        "Using Helper '{name}' must be type of 'Object', but got Type '{}' with value '{}'",
                        type_name(other).ok_or(Error::Unsupported)?,
                        am_value::json::to_string(other)
                    ));
                }
            }
        }
        Ok(sql)
    }

    /// The columns of a `ROLLUP`, a `CUBE` or `GROUPING SETS` : `{ state: 1, both: { state: 1, city: 1 }, also:
    /// ['state', 'city'] }` is `state, (state, city), (state, city)`.
    fn grouping_items(&mut self, name: &str, items: &Document) -> Result<String> {
        let mut parts = Vec::with_capacity(items.len());
        for (key, value) in items {
            match value {
                // An object of a column is the list of its columns which are a number or `true` (`link`).
                Bson::Document(columns) if !is_operator(key) => {
                    let mut grouped = Vec::with_capacity(columns.len());
                    for column in active_columns(columns) {
                        grouped.push(self.quote(column)?);
                    }
                    parts.push(format!("({})", grouped.join(", ")));
                }
                Bson::Array(columns) => {
                    let mut grouped = Vec::with_capacity(columns.len());
                    for column in columns {
                        let Bson::String(column) = column else { return Err(Error::Unsupported) };
                        grouped.push(self.quote(column)?);
                    }
                    parts.push(format!("({})", grouped.join(", ")));
                }
                Bson::Null => return not_allowed(name, "Object->Number"),
                Bson::Boolean(_) | Bson::String(_) => {
                    return refused_item(name, "Object", "Number, Array, Object", value);
                }
                other => match as_number(other) {
                    Some(1.0) => parts.push(self.quote(key)?),
                    Some(_) => return not_allowed(name, "Object->Number"),
                    None => return Err(Error::Unsupported),
                },
            }
        }
        Ok(parts.join(", "))
    }

    /// `ORDER BY` : `{ price: -1, name: 1 }`, `'name'`, `['name', 'id']`.
    fn order_by(&mut self, order: &Bson) -> Result<String> {
        match order {
            Bson::String(column) => Ok(format!("{} ASC", self.quote(column)?)),
            Bson::Array(columns) => {
                let mut parts = Vec::with_capacity(columns.len());
                for column in columns {
                    let Bson::String(column) = column else { return Err(Error::Unsupported) };
                    parts.push(format!("{} ASC", self.quote(column)?));
                }
                Ok(parts.join(", "))
            }
            Bson::Document(columns) => {
                let mut parts = Vec::with_capacity(columns.len());
                for (key, direction) in columns {
                    let direction = match direction {
                        Bson::Boolean(true) => "ASC",
                        Bson::Boolean(false) => "DESC",
                        Bson::String(direction) if direction == "ASC" || direction == "DESC" => direction.as_str(),
                        other => match as_number(other) {
                            Some(1.0) => "ASC",
                            Some(-1.0) => "DESC",
                            Some(0.0) => continue,
                            _ => return Err(Error::Unsupported),
                        },
                    };
                    parts.push(format!("{} {direction}", self.quote(key)?));
                }
                Ok(parts.join(", "))
            }
            _ => Err(Error::Unsupported),
        }
    }

    /// The conditions of `$where` : all of them have to hold (`conditionsAsAnd`).
    pub(super) fn conditions(&mut self, query: &Document) -> Result<String> {
        if query.keys().any(|key| mongo::is_condition(key)) {
            return self.conditions_of_mongodb(query);
        }
        let truthy = |name: &str| query.get(name).is_some_and(is_truthy);
        let has_columns = query.keys().any(|key| !is_operator(key));
        let (mut items, mut rest): (Vec<Bson>, Vec<(&String, &Bson)>) = (Vec::new(), Vec::new());

        // `$and` and `$or` without a value say nothing.
        let says_nothing =
            |key: &str, value: &Bson| (key == "$and" || key == "$or") && matches!(value, Bson::Null | Bson::Undefined);
        if !truthy("$and") && !truthy("$or") {
            if !has_columns {
                // Nothing to turn into conditions : helpers only, or nothing at all.
                return match query.iter().find(|(key, value)| !says_nothing(key, value)) {
                    None => Ok(String::new()),
                    Some((key, _)) => no_condition(key),
                };
            }
            for (key, value) in query {
                if is_operator(key) {
                    if !says_nothing(key, value) {
                        rest.push((key, value));
                    }
                } else {
                    items.push(Bson::Document(Document::from_iter([(key.clone(), value.clone())])));
                }
            }
        } else if !has_columns && !(truthy("$and") && truthy("$or")) {
            // Only `$and`, or only `$or` : built as it is.
            let mut lists = query.iter().filter(|(key, value)| !says_nothing(key, value));
            return match (lists.next(), lists.next()) {
                (Some((key, Bson::Array(list))), None) => self.all_or_any(list, key == "$or", false),
                (Some((key, _)), None) => no_condition(key),
                // (An operator which is none of the two is one of them.)
                (Some((one, _)), Some((other, _))) => {
                    no_condition(if matches!(one.as_str(), "$and" | "$or") { other } else { one })
                }
                (None, _) => Ok(String::new()),
            };
        } else {
            for (key, value) in query {
                if !is_operator(key) {
                    items.push(Bson::Document(Document::from_iter([(key.clone(), value.clone())])));
                } else if key == "$and" && is_truthy(value) {
                    match value {
                        // `a AND b AND ...` needs no brackets of its own.
                        Bson::Array(list) => items.extend(list.iter().cloned()),
                        _ => return no_condition(key),
                    }
                } else if key == "$or" && is_truthy(value) {
                    items.push(Bson::Document(Document::from_iter([(key.clone(), value.clone())])));
                } else if !says_nothing(key, value) {
                    rest.push((key, value));
                }
            }
        }
        if let Some((key, _)) = rest.first() {
            return no_condition(key);
        }
        self.all_or_any(&items, false, false)
    }

    /// [`Builder::conditions`] for a filter with a condition json-sql-builder2 does not know (`$nor`, `$expr`,
    /// `$comment`) : every key is one condition, and all of them have to hold.
    fn conditions_of_mongodb(&mut self, query: &Document) -> Result<String> {
        let mut items: Vec<Bson> = Vec::with_capacity(query.len());
        for (key, value) in query {
            let one = || Bson::Document(Document::from_iter([(key.clone(), value.clone())]));
            if !is_operator(key) {
                items.push(one());
                continue;
            }
            match (key.as_str(), value) {
                // Without a value they say nothing.
                ("$and" | "$or" | "$nor" | "$comment", Bson::Null | Bson::Undefined) | ("$comment", _) => {}
                ("$and", Bson::Array(list)) => items.extend(list.iter().cloned()),
                ("$or" | "$nor", Bson::Array(_)) | ("$expr", _) => items.push(one()),
                (operator, _) if mongo::is_of_mongodb_alone(operator) => return mongo::unknown(operator),
                (operator, _) => return no_condition(operator),
            }
        }
        self.all_or_any(&items, false, false)
    }

    /// The items of `$and` or `$or`, joined. In another `$and` or `$or` they stand in brackets. Nothing, when none
    /// of them says anything : an empty object among conditions is left out. Any of no conditions is never true, as a
    /// value is never one of no values (`$in`), and all of none always are.
    fn all_or_any(&mut self, list: &[Bson], any: bool, nested: bool) -> Result<String> {
        if any && list.is_empty() {
            return Ok("1 = 0".to_owned());
        }
        let joiner = if any { " OR " } else { " AND " };
        let mut parts: Vec<String> = Vec::with_capacity(list.len());
        for item in list {
            match item {
                Bson::Document(item) => {
                    for condition in prepare(item, any)? {
                        let text = self.condition(&condition, joiner)?;
                        if !text.is_empty() {
                            parts.push(text);
                        }
                    }
                }
                Bson::String(text) => {
                    if !self.options.allow_inline_sql {
                        let name = if any { "$or" } else { "$and" };
                        return message(format!(
                            "Inline SQL is turned off for this builder (option allowInlineSql: false), so a String item of '{name}' can't be used."
                        ));
                    }
                    if !text.is_empty() {
                        parts.push(text.clone());
                    }
                }
                _ => {
                    let name = if any { "$or" } else { "$and" };
                    return refused(&format!("Every item of '{name}' is a condition : {{ \"a\": 1 }}."));
                }
            }
        }
        let joined = parts.join(joiner);
        Ok(if nested && !joined.is_empty() { format!("({joined})") } else { joined })
    }

    /// One item of `$and` or `$or` : `{ column: { $gt: 5 } }`, or another `$and` / `$or`.
    fn condition(&mut self, item: &Document, joiner: &str) -> Result<String> {
        let mut parts: Vec<String> = Vec::with_capacity(item.len());
        for (key, value) in item {
            if is_operator(key) {
                match (key.as_str(), value) {
                    ("$and" | "$or", Bson::Array(list)) => {
                        let joined = self.all_or_any(list, key == "$or", true)?;
                        if !joined.is_empty() {
                            parts.push(joined);
                        }
                    }
                    // None of the queries holds : `NOT (a OR b)`. None of no queries does, whatever the row holds.
                    ("$nor", Bson::Array(none)) if none.is_empty() => {}
                    ("$nor", Bson::Array(list)) => {
                        let any = self.all_or_any(list, true, true)?;
                        if !any.is_empty() {
                            parts.push(format!("NOT {any}"));
                        }
                    }
                    ("$expr", expression) => parts.push(self.expression(expression)?),
                    // Without a value they say nothing.
                    ("$and" | "$or" | "$nor", Bson::Null | Bson::Undefined) | ("$comment", _) => {}
                    (operator, _) if mongo::is_of_mongodb_alone(operator) => return mongo::unknown(operator),
                    (operator, _) => return no_condition(operator),
                }
                continue;
            }
            // The comparison is built before the name of the column is : an error in it comes first.
            let compared = match value {
                Bson::Document(operators) => {
                    let mut names = operators.iter();
                    match (names.next(), names.next()) {
                        (Some((operator, operand)), None) => self.comparison(key, operator, operand)?,
                        // Nothing to compare with : a column which stands alone is no condition, or one about
                        // whether it holds a number other than zero.
                        (None, _) => return nothing_asked(key),
                        // (Several operators are one condition each by now, see `prepare`.)
                        _ => match mongo::regex_and_options(operators) {
                            Some((pattern, options)) => self.regex(key, pattern, Some(options))?,
                            None => return Err(Error::Unsupported),
                        },
                    }
                }
                Bson::Array(list) if !list.is_empty() => {
                    // A list is read as an object whose keys are its positions.
                    return message("Error on building query. Unknown Operator '0' found.");
                }
                // A regular expression in the place of a value is what the column is matched against, as
                // MongoDB has it : `?name=/^a/i` of a query string.
                Bson::RegularExpression(_) => self.regex(key, value, None)?,
                Bson::Array(_) | Bson::Undefined => return nothing_asked(key),
                _ => return no_value("$eq", value),
            };
            match compared {
                Compared::After(comparison) => {
                    let column = self.quote(key)?;
                    parts.push(format!("{column} {comparison}"));
                }
                Compared::Whole(condition) => parts.push(condition),
            }
        }
        Ok(parts.join(joiner))
    }

    /// What an operator says about a column : `> ?`, `IN (?, ?)`, `LIKE ?` after it, or a condition which names
    /// the column (`key`) itself.
    fn comparison(&mut self, key: &str, operator: &str, operand: &Bson) -> Result<Compared> {
        if !CATALOG.operators.contains(operator) {
            // What MongoDB has and json-sql-builder2 does not.
            return match self.of_mongodb(key, operator, operand)? {
                Some(compared) => Ok(compared),
                None => mongo::unknown(operator),
            };
        }
        let after = |words: &str| Ok(Compared::After(words.to_owned()));
        let sign = match operator {
            // `NULL` is equal to nothing, itself included : SQL has words of its own to ask for it.
            "$eq" if self.is_null(operand) => return after("IS NULL"),
            "$ne" if self.is_null(operand) => return after("IS NOT NULL"),
            // An empty text comes before every other one. Where it is `NULL`, every text which is there is another one.
            "$gt" | "$gte" if self.is_empty_text(operand) => return after("IS NOT NULL"),
            "$lte" if self.is_empty_text(operand) => return after("IS NULL"),
            "$eq" => "=",
            "$ne" => "!=",
            "$gt" => ">",
            "$gte" => ">=",
            "$lt" => "<",
            "$lte" => "<=",
            "$in" | "$nin" => {
                let Bson::Array(list) = operand else {
                    return refused(&format!("'{operator}' takes a list of values : {{ \"{operator}\": [1, 2] }}."));
                };
                if let Some(compared) = self.long_list(key, operator == "$nin", list)? {
                    return Ok(compared);
                }
                // A comma goes before every item once something was written : an item which writes nothing
                // (`__:`) leaves its comma behind, unless it comes first.
                let mut places = String::new();
                let mut null = false;
                for value in list {
                    // `NULL` is in no list of SQL : it is asked for next to the list. (A list of JavaScript keeps the place
                    // of an item which is not there, and MongoDB reads `null` in it.)
                    if self.is_null(value) || matches!(value, Bson::Undefined) {
                        null = true;
                        continue;
                    }
                    let place = self.value(operator, value)?;
                    if !places.is_empty() {
                        places.push_str(", ");
                    }
                    places.push_str(&place);
                }
                let negated = operator == "$nin";
                let keyword = if negated { "NOT IN" } else { "IN" };
                if !null && !list.is_empty() {
                    return Ok(Compared::After(format!("{keyword} ({places})")));
                }
                // A list without values is no SQL : a value is never one of none, and always none of none.
                return Ok(match (places.is_empty(), null, negated) {
                    (true, false, false) => Compared::Whole("1 = 0".to_owned()),
                    (true, false, true) => Compared::Whole("1 = 1".to_owned()),
                    (true, true, false) => Compared::After("IS NULL".to_owned()),
                    (true, true, true) => Compared::After("IS NOT NULL".to_owned()),
                    (false, _, false) => {
                        let column = self.quote(key)?;
                        Compared::Whole(format!("({column} IN ({places}) OR {column} IS NULL)"))
                    }
                    // `NOT IN` is not true of a column which is `NULL` : nothing more to say.
                    (false, _, true) => Compared::After(format!("NOT IN ({places})")),
                });
            }
            "$like" | "$contains" | "$startsWith" | "$endsWith" => {
                return match operand {
                    Bson::String(text) => self.like(operator, text),
                    // A date counts as a text, and `null` as whatever is asked for : compared as they are.
                    Bson::DateTime(_) | Bson::Null => Ok(Compared::After(format!("LIKE {}", self.add_value(operand)?))),
                    _ => refused(&format!("'{operator}' takes a text : {{ \"{operator}\": \"Bob\" }}.")),
                };
            }
            "$not" => return self.negation(key, operand),
            "$between" => {
                let ends = operand.as_document().filter(|range| range.len() == 2);
                let ends = ends.and_then(|range| Some((range.get("$min")?, range.get("$max")?)));
                let Some((low, high)) = ends else {
                    return refused(
                        "'$between' takes both ends of a range : { \"$between\": { \"$min\": 1, \"$max\": 5 } }.",
                    );
                };
                let low = self.bound(low)?;
                return Ok(Compared::After(format!("BETWEEN {low} AND {}", self.bound(high)?)));
            }
            "$isNull" => {
                return match operand {
                    Bson::Boolean(true) => after("IS NULL"),
                    Bson::Boolean(false) => after("IS NOT NULL"),
                    _ => refused("'$isNull' takes true or false."),
                };
            }
            // A word of json-sql-builder2 which is no condition on a column (`$sum`, `$from`, `$and`).
            _ => return refused(&format!("Unknown Operator '{operator}' found.")),
        };
        Ok(Compared::After(format!("{sign} {}", self.value(operator, operand)?)))
    }

    /// `$in` and `$nin` of more values than the server takes one by one ([`Dialect::long_list`]) : they are one value. `None`
    /// for a shorter list, and for one whose values have no type in common.
    fn long_list(&mut self, key: &str, negated: bool, list: &[Bson]) -> Result<Option<Compared>> {
        let Some((most, form)) = self.dialect.long_list.filter(|(most, _)| list.len() > *most) else { return Ok(None) };
        if self.options.allow_inline_sql {
            return Ok(None);
        }
        let mut told = false;
        let (mut null, mut values) = (false, Vec::with_capacity(list.len()));
        for value in list {
            match value {
                Bson::Undefined => null = true,
                value if self.is_null(value) => null = true,
                Bson::Document(marked) if marked.len() == 1 && marked.contains_key(NUMBER) => {
                    told = true;
                    values.push(marked.get(NUMBER).cloned().unwrap_or(Bson::Null));
                }
                value if is_primitive(value) => values.push(value.clone()),
                _ => return Ok(None),
            }
        }
        if values.len() <= most {
            return Ok(None);
        }
        let among = if form == LongList::Array {
            let place = self.bind(Bson::Array(values));
            // (Numbers a column of whole numbers can not hold are among them.)
            let place = if told { format!("CAST({place} AS NUMERIC[])") } else { place };
            if negated { format!("!= ALL({place})") } else { format!("= ANY({place})") }
        } else {
            let Some(kind) = self.kind_in_json(form, &values) else { return Ok(None) };
            let name = self.quote("v")?;
            let list = Bson::Array(values);
            let source = if form == LongList::JsonTable {
                format!("JSON_TABLE({}, '$[*]' COLUMNS ({name} {kind} PATH '$'))", self.bind(list))
            } else {
                let json = am_value::json::to_string(&list);
                format!("OPENJSON({}) WITH ({name} {kind} '$')", self.bind(Bson::String(json)))
            };
            let keyword = if negated { "NOT IN" } else { "IN" };
            format!("{keyword} (SELECT {name} FROM {source})")
        };
        // `NOT IN` is not true of a column which is `NULL` : nothing more to say.
        if !null || negated {
            return Ok(Some(Compared::After(among)));
        }
        let column = self.quote(key)?;
        Ok(Some(Compared::Whole(format!("({column} {among} OR {column} IS NULL)"))))
    }

    /// The type a server reads the values of a list of JSON as : numbers, or texts which are no longer than its texts are.
    fn kind_in_json(&self, form: LongList, values: &[Bson]) -> Option<&'static str> {
        const LONGEST: usize = 4000;
        let numbers: Option<Vec<f64>> = values.iter().map(as_number).collect();
        let texts = || values.iter().map(|value| value.as_str());
        match (form, numbers) {
            (_, Some(numbers)) if !numbers.iter().all(|number| number.is_finite()) => None,
            (LongList::JsonTable, Some(_)) => Some("NUMBER"),
            (_, Some(numbers)) => {
                let are_whole = numbers.iter().all(|number| number.fract() == 0.0 && number.abs() < 9.2e18);
                Some(if are_whole { "BIGINT" } else { "FLOAT" })
            }
            (LongList::JsonTable, None) => {
                texts().all(|text| text.is_some_and(|text| text.len() <= LONGEST)).then_some("VARCHAR2(4000)")
            }
            (_, None) => texts()
                .all(|text| text.is_some_and(|text| text.encode_utf16().count() <= LONGEST))
                .then_some("NVARCHAR(4000)"),
        }
    }

    /// The place of the value an operator compares a column with.
    fn value(&mut self, operator: &str, value: &Bson) -> Result<String> {
        match value {
            // Bytes and the id of a document : the driver of the database writes them.
            Bson::Binary(_) | Bson::ObjectId(_) => Ok(self.bind(value.clone())),
            Bson::Document(marked) if marked.len() == 1 && marked.contains_key(NUMBER) => {
                let Some(number) = marked.get(NUMBER).and_then(as_number) else { return no_value(operator, value) };
                let place = self.bind(marked.get(NUMBER).cloned().unwrap_or(Bson::Null));
                Ok(self.told(number, &place))
            }
            _ if is_primitive(value) => self.add_value(value),
            _ => no_value(operator, value),
        }
    }

    /// Whether a value is an empty text of a database which keeps none.
    pub(super) fn is_empty_text(&self, value: &Bson) -> bool {
        self.dialect.empty_text_is_null && matches!(value, Bson::String(text) if text.is_empty())
    }

    /// Whether a value is what the database calls `NULL`.
    pub(super) fn is_null(&self, value: &Bson) -> bool {
        matches!(value, Bson::Null) || self.is_empty_text(value)
    }

    /// `LIKE`, with the pattern of `$like` or with the text of `$contains`, `$startsWith` and `$endsWith`.
    ///
    /// In a pattern `%` is any text and `_` any one character, `\%`, `\_` and `\\` are the characters themselves, and
    /// every other character is itself. What the database reads otherwise ([`Dialect::like_reads`]) stands behind the
    /// character which says so (`ESCAPE '|'`), so that a filter gives the same rows in every database. A pattern
    /// without any of them goes as it is.
    pub(super) fn like(&mut self, operator: &str, text: &str) -> Result<Compared> {
        let stands_for_more = self.options.allow_inline_sql && (text.starts_with("__:") || text.starts_with("~~"));
        if operator == "$like" && stands_for_more {
            return Ok(Compared::After(format!("LIKE {}", self.add_value(&Bson::from(text))?)));
        }
        let pieces: Vec<Piece> = if operator == "$like" {
            pieces_of(text)
        } else {
            let before = (operator != "$startsWith").then_some(Piece::Any);
            let after = (operator != "$endsWith").then_some(Piece::Any);
            before.into_iter().chain(text.chars().map(Piece::Letter)).chain(after).collect()
        };
        // A pattern of nothing is an empty text.
        if pieces.is_empty() && self.dialect.empty_text_is_null {
            return Ok(Compared::After("IS NULL".to_owned()));
        }
        let reads = self.dialect.like_reads;
        let is_more = |letter: char| matches!(letter, '%' | '_') || reads.contains(letter);
        let marked = pieces.iter().any(|piece| matches!(piece, Piece::Letter(letter) if is_more(*letter)));
        let mut pattern = String::with_capacity(text.len() + 2);
        for piece in pieces {
            match piece {
                Piece::Any => pattern.push('%'),
                Piece::One => pattern.push('_'),
                Piece::Letter(letter) => {
                    if marked && (is_more(letter) || letter == '|') {
                        pattern.push('|');
                    }
                    pattern.push(letter);
                }
            }
        }
        let place = self.bind(Bson::String(pattern));
        Ok(Compared::After(if marked { format!("LIKE {place} ESCAPE '|'") } else { format!("LIKE {place}") }))
    }

    /// `$not` : what its operators say must not hold.
    ///
    /// `NOT IN`, `NOT LIKE` and `NOT BETWEEN` are words of SQL, and written as json-sql-builder2 writes them.
    /// Everything else is a condition of its own in brackets, with `NOT` before it : `NOT (a > ? AND a < ?)`.
    fn negation(&mut self, key: &str, operand: &Bson) -> Result<Compared> {
        let negated = match operand {
            Bson::Document(negated) => negated,
            // A regular expression which must not match.
            Bson::RegularExpression(_) => return self.not_all(key, std::iter::once(("$regex", operand))),
            _ => {
                return refused("'$not' takes operators, or a regular expression : { \"$not\": { \"$gt\": 5 } }.");
            }
        };
        let mut operators = negated.iter();
        match (operators.next(), operators.next()) {
            // Nothing to negate.
            (None, _) => nothing_asked(key),
            (Some((operator, operand)), None)
                if matches!(
                    operator.as_str(),
                    "$in" | "$like" | "$contains" | "$startsWith" | "$endsWith" | "$between"
                ) =>
            {
                match self.comparison(key, operator, operand) {
                    Ok(Compared::After(comparison)) => {
                        // (`$in` of `null` alone is `IS NULL`, whose `NOT` has another place.)
                        if ["IN (", "LIKE ", "BETWEEN "].iter().any(|word| comparison.starts_with(word)) {
                            return Ok(Compared::After(format!("NOT {comparison}")));
                        }
                        Ok(Compared::Whole(format!("NOT ({} {comparison})", self.quote(key)?)))
                    }
                    Ok(Compared::Whole(condition)) => Ok(Compared::Whole(format!("NOT ({condition})"))),
                    // (The builder of Node.js words its messages for `$not` here.)
                    Err(Error::Message(text)) => Err(Error::Refused(text)),
                    Err(refused) => Err(refused),
                }
            }
            _ => match mongo::regex_and_options(negated) {
                Some((pattern, options)) => match self.regex(key, pattern, Some(options))? {
                    Compared::After(comparison) => {
                        Ok(Compared::Whole(format!("NOT ({} {comparison})", self.quote(key)?)))
                    }
                    Compared::Whole(condition) => Ok(Compared::Whole(format!("NOT ({condition})"))),
                },
                None => self.not_all(key, negated.iter().map(|(operator, operand)| (operator.as_str(), operand))),
            },
        }
    }

    /// `NOT (...)` around the conditions some operators make of a column, all of which would have to hold.
    fn not_all<'a>(&mut self, key: &str, operators: impl Iterator<Item = (&'a str, &'a Bson)>) -> Result<Compared> {
        let mut conditions: Vec<String> = Vec::new();
        // The options of a regular expression are a part of it, wherever they stand.
        let (mut operators, mut options): (Vec<_>, Vec<_>) =
            operators.partition(|(operator, _)| *operator != "$options");
        if !operators.iter().any(|(operator, _)| *operator == "$regex") {
            operators.append(&mut options);
        }
        let options = options.first().map(|(_, options)| *options);
        for (operator, operand) in operators {
            let compared = match (operator, options) {
                ("$regex", Some(options)) => self.regex(key, operand, Some(options)),
                _ => self.comparison(key, operator, operand),
            };
            match compared? {
                Compared::After(comparison) => conditions.push(format!("{} {comparison}", self.quote(key)?)),
                Compared::Whole(condition) => conditions.push(condition),
            }
        }
        Ok(Compared::Whole(format!("NOT ({})", conditions.join(" AND "))))
    }
}

impl Builder {
    /// A bound of `$between` : a text, a number, a date or `null`.
    fn bound(&mut self, value: &Bson) -> Result<String> {
        match value {
            Bson::Boolean(flag) => message(format!(
                "Using Helper '$Expression' must be type of 'String, Number', but got Type 'Boolean' with value '{flag}'"
            )),
            other => self.value("$between", other),
        }
    }
}

/// A piece of a pattern of `LIKE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Piece {
    /// Any text : `%`.
    Any,
    /// Any one character : `_`.
    One,
    /// The character itself.
    Letter(char),
}

/// The pieces of a pattern : `\%`, `\_` and `\\` are the characters themselves, and a backslash before anything else is one.
pub(super) fn pieces_of(pattern: &str) -> Vec<Piece> {
    let mut letters = pattern.chars().peekable();
    let mut pieces = Vec::with_capacity(pattern.len());
    while let Some(letter) = letters.next() {
        pieces.push(match letter {
            '%' => Piece::Any,
            '_' => Piece::One,
            '\\' => Piece::Letter(letters.next_if(|next| matches!(next, '%' | '_' | '\\')).unwrap_or(letter)),
            other => Piece::Letter(other),
        });
    }
    pieces
}

/// A key of a filter which starts with `$` and is no condition : an operator of a column which stands where a column
/// does, a word nobody knows, or a list of conditions which is none.
fn no_condition<T>(operator: &str) -> Result<T> {
    if matches!(operator, "$and" | "$or" | "$nor") {
        return refused(&format!(
            "'{operator}' takes a list of conditions : {{ \"{operator}\": [{{ \"a\": 1 }}, {{ \"b\": 2 }}] }}."
        ));
    }
    refused(&format!("Unknown Operator '{operator}' found."))
}

/// A column which is given an object without operators, or a list without values : nothing is asked of it.
fn nothing_asked<T>(column: &str) -> Result<T> {
    refused(&format!("Nothing is asked of '{column}' : give it a value, or an operator ({{ \"$gt\": 5 }})."))
}

/// What is compared with a column and is no one value.
fn no_value<T>(operator: &str, value: &Bson) -> Result<T> {
    refused(&format!(
        "'{operator}' compares with one value (a text, a number, a boolean, a date or null) : {} is none.",
        am_value::json::to_string(value)
    ))
}

/// An item of `$and` or `$or` as the conditions it stands for (`prepareItem`) : a plain value is compared with
/// `$eq`, and a column with several operators is one condition per operator.
fn prepare(item: &Document, any: bool) -> Result<Vec<Document>> {
    let mut prepared = Document::new();
    let mut several = false;
    for (key, value) in item {
        if is_operator(key) {
            prepared.insert(key.clone(), value.clone());
        } else if is_primitive(value) {
            prepared.insert(key.clone(), Document::from_iter([("$eq".to_owned(), value.clone())]));
        } else {
            several |= matches!(value, Bson::Document(operators) if operators.len() > 1);
            prepared.insert(key.clone(), value.clone());
        }
    }
    if !several && !(any && item.len() > 1) {
        return Ok(vec![prepared]);
    }

    let mut conditions: Vec<Bson> = Vec::new();
    for (key, value) in &prepared {
        match value {
            Bson::Document(operators) if !is_operator(key) && operators.len() > 1 => {
                // The options of a regular expression are a part of it, not a condition of their own.
                let options = operators.get("$options").filter(|_| operators.contains_key("$regex"));
                for (operator, operand) in operators {
                    if options.is_some() && operator == "$options" {
                        continue;
                    }
                    let mut one = Document::from_iter([(operator.clone(), operand.clone())]);
                    if let Some(options) = options.filter(|_| operator == "$regex") {
                        one.insert("$options", options.clone());
                    }
                    conditions.push(Bson::Document(Document::from_iter([(key.clone(), Bson::Document(one))])));
                }
            }
            _ => conditions.push(Bson::Document(Document::from_iter([(key.clone(), value.clone())]))),
        }
    }
    if any {
        // In an `$or`, the conditions of one item belong together.
        return Ok(vec![Document::from_iter([("$and".to_owned(), Bson::Array(conditions))])]);
    }
    Ok(conditions.into_iter().filter_map(|condition| condition.as_document().cloned()).collect())
}

/// The columns of an object of a grouping set which are a number other than zero or `true` (`link` of
/// `rollupHelper`).
fn active_columns(columns: &Document) -> impl Iterator<Item = &String> {
    columns.iter().filter_map(|(column, active)| {
        let active = match active {
            Bson::Boolean(flag) => *flag,
            other => as_number(other).is_some_and(|number| number != 0.0 && !number.is_nan()),
        };
        active.then_some(column)
    })
}

/// The object of grouping sets as `link` leaves it : in each helper, an object of a column is the list of its
/// active columns.
fn linked_sets(sets: &Document) -> Document {
    let mut linked = sets.clone();
    for name in ["$rollup", "$cube", "$groupingSets"] {
        let Some(Bson::Document(items)) = linked.get_mut(name) else { continue };
        for (key, value) in items.iter_mut() {
            if let Bson::Document(columns) = value
                && !is_operator(key)
            {
                let active: Vec<Bson> = active_columns(columns).map(|column| Bson::String(column.clone())).collect();
                *value = Bson::Array(active);
            }
        }
    }
    linked
}

/// The name json-sql-builder2 gives the type of a value in its messages (the last of `TYPES_ALL` lodash takes it
/// for). `None` for a value it has no name for.
fn type_name(value: &Bson) -> Option<&'static str> {
    Some(match value {
        Bson::String(_) => "String",
        Bson::Boolean(_) => "Boolean",
        Bson::Int32(_) | Bson::Int64(_) | Bson::Double(_) => "Number",
        Bson::Document(_) => "Object",
        Bson::Array(_) => "Array",
        _ => return None,
    })
}

/// The message for an item of an object or a list whose type the helper does not take.
fn refused_item<T>(helper: &str, parent: &str, allowed: &str, value: &Bson) -> Result<T> {
    let Some(kind) = type_name(value) else { return Err(Error::Unsupported) };
    let shown = match value {
        Bson::Document(_) => am_value::json::to_string(value),
        other => am_value::js::value::to_text(other),
    };
    message(format!(
        "Using Helper '{helper}' must be type of '{parent}->{allowed}', but got '{kind}' with value '{shown}'"
    ))
}

/// The message for a value of a type the helper takes, for which its syntax has nothing.
fn not_allowed<T>(helper: &str, kind: &str) -> Result<T> {
    message(format!("Error using '{helper}'. Type '{kind}' is not allowed by syntax. Please refer the Syntax."))
}

/// A part of a statement, after a space. An empty part is left out.
pub(super) fn push_part(sql: &mut String, keyword: &str, part: &str) {
    if part.is_empty() {
        return;
    }
    sql.push(' ');
    sql.push_str(keyword);
    sql.push_str(part);
}

/// A number of rows for `$ssFetch` : a whole number which is not negative, or the digits of one.
fn row_count(value: Option<&Bson>, name: &str) -> Result<String> {
    let shown = match value {
        Some(Bson::String(digits)) => {
            if !digits.is_empty() && digits.bytes().all(|digit| digit.is_ascii_digit()) {
                return Ok(digits.clone());
            }
            serde_json::Value::String(digits.clone()).to_string()
        }
        Some(other) => match as_number(other) {
            Some(number) if number >= 0.0 && number.fract() == 0.0 && number <= 9_007_199_254_740_991.0 => {
                return number_text(other).ok_or(Error::Unsupported);
            }
            Some(_) => number_text(other).unwrap_or_default(),
            None => match other {
                Bson::Null => "null".to_owned(),
                Bson::Undefined => "undefined".to_owned(),
                Bson::Boolean(flag) => flag.to_string(),
                _ => return Err(Error::Unsupported),
            },
        },
        None => "undefined".to_owned(),
    };
    message(format!("Using Helper '$ssFetch': '{name}' must be a whole number of rows (0 or more), but got {shown}."))
}
