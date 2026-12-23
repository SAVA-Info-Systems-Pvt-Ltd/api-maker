//! The query string of a request to `/rest/v1`, read as PostgREST reads it.
//!
//! `select=id,project:projects(name)&status=eq.todo&order=id.asc&projects.order=name.desc&or=(a.eq.1,b.gt.2)` : the
//! `select` is a tree ([`select`]), every other parameter is a filter of a level (`projects.status=eq.done` is one of
//! the embedded `projects`), a logic tree (`or`, `and`, `not.or`), an order, a range, or a parameter of PostgREST
//! (`columns`, `on_conflict`). What is none of them is an argument of a function called by `GET`.

use super::error::ApiError;
use super::{
    Aggregate, Condition, Count, Embed, Field, Join, JsonStep, Logic, Nulls, Operator, OrderTerm, Prefer, Quantifier,
    Query, Resolution, Return, SelectItem, TextSearch, Value,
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

/// The words of a level's own parameters.
const OWN: [&str; 5] = ["order", "limit", "offset", "or", "and"];

/// Reads the query string of a request.
///
/// # Errors
///
/// `PGRST100` for a part which can not be read, with what PostgREST says of it.
pub fn query(raw_query: &str) -> Result<Query, ApiError> {
    query_of(&pairs(raw_query))
}

/// [`query`] from the decoded parameters.
///
/// # Errors
///
/// As [`query`].
pub fn query_of(pairs: &[(String, String)]) -> Result<Query, ApiError> {
    query_for_function(pairs, &[])
}

/// [`query_of`] for a call of a function by `GET` : a parameter named as one of its `arguments` is an argument, every
/// other one is read as for a table (a filter of its rows).
///
/// # Errors
///
/// As [`query`].
pub fn query_for_function(pairs: &[(String, String)], arguments: &[&str]) -> Result<Query, ApiError> {
    let mut query = Query::default();
    for (name, value) in pairs {
        match name.as_str() {
            "select" => query.select = select(value)?,
            "columns" => query.columns = Some(columns(value)),
            "on_conflict" => query.on_conflict = Some(columns(value)),
            _ if arguments.contains(&name.as_str()) => query.arguments.push((name.clone(), value.clone())),
            _ => read_parameter(&mut query, name, value)?,
        }
    }
    Ok(query)
}

/// The names of the parameters of a query string which are none of PostgREST's own : the arguments a function called by
/// `GET` may have.
#[must_use]
pub fn plain_parameters(pairs: &[(String, String)]) -> Vec<&str> {
    pairs
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| {
            !matches!(*name, "select" | "columns" | "on_conflict" | "order" | "limit" | "offset" | "or" | "and")
        })
        .filter(|name| !name.contains('.'))
        .collect()
}

/// The parameters of a call of a function by `GET` which are its arguments, as PostgREST reads them : a plain parameter
/// ([`plain_parameters`]) named as an argument of one of the functions of that name (`known`), or whose value is no
/// filter (`eq.1`, `not.in.(1,2)`). PostgREST then looks for a function which takes them all : `PGRST202` when none
/// does, where reading such a value as a filter would answer `PGRST100`.
#[must_use]
pub fn arguments_by_get<'a>(pairs: &'a [(String, String)], known: &[&str]) -> Vec<&'a str> {
    let plain = plain_parameters(pairs);
    let mut arguments: Vec<&'a str> = Vec::new();
    for (name, value) in pairs {
        let name = name.as_str();
        if plain.contains(&name) && (known.contains(&name) || !is_filter(value)) && !arguments.contains(&name) {
            arguments.push(name);
        }
    }
    arguments
}

/// The operators of a filter : the words [`condition`] knows.
const OPERATORS: [&str; 25] = [
    "eq",
    "neq",
    "gt",
    "gte",
    "lt",
    "lte",
    "like",
    "ilike",
    "match",
    "imatch",
    "in",
    "is",
    "isdistinct",
    "cs",
    "cd",
    "ov",
    "sl",
    "sr",
    "nxr",
    "nxl",
    "adj",
    "fts",
    "plfts",
    "phfts",
    "wfts",
];

/// Whether a value starts as a filter does : `[not.]operator[(modifier)].`. PostgREST's parser commits to a filter after
/// `not.`, or after an operator and its dot ; in a call by `GET` any other value is an argument (its `NoOpExpr`).
fn is_filter(value: &str) -> bool {
    if value.starts_with("not.") {
        return true;
    }
    let word_end = value.find(|c: char| !c.is_ascii_lowercase()).unwrap_or(value.len());
    if !OPERATORS.contains(&&value[..word_end]) {
        return false;
    }
    let after = &value[word_end..];
    match after.strip_prefix('(') {
        Some(open) => open.find(')').is_some_and(|close| open[close + 1..].starts_with('.')),
        None => after.starts_with('.'),
    }
}

/// A parameter which is a filter, a logic tree, an order or a range of a level.
fn read_parameter(query: &mut Query, name: &str, value: &str) -> Result<(), ApiError> {
    let segments = split_outside_quotes(name, '.');
    let last = segments.last().map(String::as_str).unwrap_or_default();
    // `not.or=(…)`, `projects.not.and=(…)`.
    if segments.len() >= 2 && (last == "or" || last == "and") && segments[segments.len() - 2] == "not" {
        let path = segments[..segments.len() - 2].to_vec();
        let tree = logic_tree(last == "or", true, value, value, "not.".len() + last.len())?;
        query.level_mut(&path).filters.push(tree);
        return Ok(());
    }
    if OWN.contains(&last) {
        let path = segments[..segments.len() - 1].to_vec();
        match last {
            "order" => query.level_mut(&path).order = order(value)?,
            // A range which is no number is no range, as PostgREST reads it.
            "limit" => query.level_mut(&path).limit = value.trim().parse().ok(),
            "offset" => query.level_mut(&path).offset = value.trim().parse().ok(),
            _ => {
                let tree = logic_tree(last == "or", false, value, value, last.len())?;
                query.level_mut(&path).filters.push(tree);
            }
        }
        return Ok(());
    }
    let (path, field) = tree_path(name)?;
    let condition = condition(field, value, value)?;
    query.level_mut(&path).filters.push(Logic::Condition(condition));
    Ok(())
}

/// `"x"` for the character at `at`, or `end of input`.
fn unexpected(text: &str, at: usize) -> String {
    text[at.min(text.len())..].chars().next().map_or_else(|| "end of input".to_owned(), |found| format!("\"{found}\""))
}

/// `columns=` and `on_conflict=` : names, maybe between double quotes.
fn columns(text: &str) -> Vec<String> {
    split_outside_quotes(text, ',')
        .into_iter()
        .map(|name| unquote(name.trim()))
        .filter(|name| !name.is_empty())
        .collect()
}

/// A name without the double quotes around it.
fn unquote(name: &str) -> String {
    if name.len() >= 2 && name.starts_with('"') && name.ends_with('"') {
        name[1..name.len() - 1].replace("\\\"", "\"")
    } else {
        name.to_owned()
    }
}

/// Splits on `separator` where it is not between double quotes nor inside parentheses.
fn split_outside_quotes(text: &str, separator: char) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut depth = 0_usize;
    let mut escaped = false;
    for character in text.chars() {
        if escaped {
            current.push(character);
            escaped = false;
            continue;
        }
        match character {
            '\\' if quoted => {
                escaped = true;
                current.push(character);
            }
            '"' => {
                quoted = !quoted;
                current.push(character);
            }
            '(' if !quoted => {
                depth += 1;
                current.push(character);
            }
            ')' if !quoted => {
                depth = depth.saturating_sub(1);
                current.push(character);
            }
            found if found == separator && !quoted && depth == 0 => parts.push(std::mem::take(&mut current)),
            other => current.push(other),
        }
    }
    parts.push(current);
    parts
}

/// A column with its path into JSON : `metadata->points`, `metadata->>label`, `"odd name"`.
///
/// # Errors
///
/// `PGRST100` when it is no name.
pub fn field(text: &str) -> Result<Field, ApiError> {
    let mut reader = Reader::new(text);
    let read = reader.field().and_then(|field| if reader.done() { Ok(field) } else { Err(reader.fault(NAME)) });
    read.map_err(|fault| fault.of("field", text))
}

/// The column a filter is of, after the embedded tables on the way to it : `amount`, `projects.clients.name`,
/// `metadata->>label`. What follows it is left out, as PostgREST leaves it out : the libraries which write two filters
/// of a column as a list (`last_seen[0]=gte.…&last_seen[1]=lte.…`, react-admin's) count on it.
fn tree_path(text: &str) -> Result<(Vec<String>, Field), ApiError> {
    let mut reader = Reader::new(text);
    let mut path = Vec::new();
    loop {
        let field = reader.field().map_err(|fault| fault.of("tree path", text))?;
        if !field.json_path.is_empty() || !reader.eat('.') {
            return Ok((path, field));
        }
        path.push(field.name);
    }
}

/// A condition : `[not.]operator[(modifier)].value`. `written` is the whole value, for the message of an error.
fn condition(field: Field, value: &str, written: &str) -> Result<Condition, ApiError> {
    let (negated, rest) = match value.strip_prefix("not.") {
        Some(rest) => (true, rest),
        None => (false, value),
    };
    let word_end = rest.find(|c: char| !c.is_ascii_lowercase()).unwrap_or(rest.len());
    let word = &rest[..word_end];
    let mut after = &rest[word_end..];
    let mut modifier: Option<String> = None;
    if let Some(open) = after.strip_prefix('(') {
        let Some(close) = open.find(')') else { return Err(operator_error(written)) };
        modifier = Some(open[..close].to_owned());
        after = &open[close + 1..];
    }
    let Some(operand) = after.strip_prefix('.') else { return Err(operator_error(written)) };
    let quantifier = match modifier.as_deref() {
        Some("any") => Some(Quantifier::Any),
        Some("all") => Some(Quantifier::All),
        _ => None,
    };
    let operator = match word {
        "eq" => Operator::Eq,
        "neq" => Operator::Neq,
        "gt" => Operator::Gt,
        "gte" => Operator::Gte,
        "lt" => Operator::Lt,
        "lte" => Operator::Lte,
        "like" => Operator::Like,
        "ilike" => Operator::Ilike,
        "match" => Operator::Match,
        "imatch" => Operator::Imatch,
        "in" => Operator::In,
        "is" => Operator::Is,
        "isdistinct" => Operator::IsDistinct,
        "cs" => Operator::Cs,
        "cd" => Operator::Cd,
        "ov" => Operator::Ov,
        "sl" => Operator::Sl,
        "sr" => Operator::Sr,
        "nxr" => Operator::Nxr,
        "nxl" => Operator::Nxl,
        "adj" => Operator::Adj,
        "fts" => Operator::Fts(TextSearch::Plain, modifier),
        "plfts" => Operator::Fts(TextSearch::PlainTo, modifier),
        "phfts" => Operator::Fts(TextSearch::Phrase, modifier),
        "wfts" => Operator::Fts(TextSearch::Websearch, modifier),
        _ => return Err(operator_error(written)),
    };
    // A quantifier is for the operators which compare one value : `eq(any)`, `like(all)`.
    if quantifier.is_some()
        && !matches!(
            operator,
            Operator::Eq
                | Operator::Neq
                | Operator::Gt
                | Operator::Gte
                | Operator::Lt
                | Operator::Lte
                | Operator::Like
                | Operator::Ilike
                | Operator::Match
                | Operator::Imatch
        )
    {
        return Err(operator_error(written));
    }
    let value = match operator {
        Operator::In => Value::List(in_list(operand, written)?),
        Operator::Is => {
            let lowered = operand.to_ascii_lowercase();
            if !matches!(lowered.as_str(), "null" | "not_null" | "true" | "false" | "unknown") {
                return Err(ApiError::parse(
                    "filter",
                    written,
                    1,
                    format!(
                        "unexpected {} expecting null or trilean value (unknown, true, false)",
                        unexpected(operand, 0)
                    ),
                ));
            }
            Value::One(lowered)
        }
        _ => Value::One(operand.to_owned()),
    };
    Ok(Condition { negated, field, operator, quantifier, value })
}

/// The error PostgREST gives a filter whose operator it does not know : its parser tries `not` first, so what is
/// unexpected is the first character which is not `not`.
fn operator_error(written: &str) -> ApiError {
    let at = written.bytes().zip("not".bytes()).take_while(|(found, wanted)| found == wanted).count();
    ApiError::parse(
        "filter",
        written,
        1,
        format!("unexpected {} expecting \"not\" or operator (eq, gt, ...)", unexpected(written, at)),
    )
}

/// The items of `in.(a,"b,c",d)`.
fn in_list(operand: &str, written: &str) -> Result<Vec<String>, ApiError> {
    let Some(inside) = operand.strip_prefix('(').and_then(|rest| rest.strip_suffix(')')) else {
        return Err(ApiError::parse(
            "filter",
            written,
            1,
            format!("unexpected {} expecting \"(\"", unexpected(operand, 0)),
        ));
    };
    if inside.is_empty() {
        return Ok(Vec::new());
    }
    Ok(split_outside_quotes(inside, ',').into_iter().map(|item| unquote_value(&item)).collect())
}

/// A value which may stand between double quotes (inside `in.(…)` and the logic trees).
fn unquote_value(item: &str) -> String {
    if item.len() >= 2 && item.starts_with('"') && item.ends_with('"') {
        let inside = &item[1..item.len() - 1];
        let mut out = String::with_capacity(inside.len());
        let mut characters = inside.chars();
        while let Some(character) = characters.next() {
            if character == '\\' {
                if let Some(next) = characters.next() {
                    out.push(next);
                }
            } else {
                out.push(character);
            }
        }
        out
    } else {
        item.to_owned()
    }
}

/// `or=(a.eq.1,and(b.gt.2,c.lt.3))` : a tree of conditions. `name` is the parameter, for the message of an error.
///
/// `whole` is the value of the parameter, for the message of an error, and `before` how many characters PostgREST read
/// before this tree : it reads the parameter's own word and its value as one text (`and(id.eq.1)`).
fn logic_tree(or: bool, negated: bool, value: &str, whole: &str, before: usize) -> Result<Logic, ApiError> {
    let Some(inside) = value.strip_prefix('(').and_then(|rest| rest.strip_suffix(')')) else {
        return Err(ApiError::parse(
            "logic tree",
            whole,
            before + 1,
            format!("unexpected {} expecting \"(\"", unexpected(value, 0)),
        ));
    };
    let mut items = Vec::new();
    let mut before = before + 1;
    for item in split_outside_quotes(inside, ',') {
        items.push(logic_item(&item, whole, before)?);
        before += item.chars().count() + 1;
    }
    Ok(Logic::Tree { or, negated, items })
}

/// One item of a logic tree : a tree of its own, or `field.op.value`.
fn logic_item(item: &str, whole: &str, before: usize) -> Result<Logic, ApiError> {
    for (prefix, or, negated) in
        [("not.or(", true, true), ("not.and(", false, true), ("or(", true, false), ("and(", false, false)]
    {
        if let Some(rest) = item.strip_prefix(prefix) {
            let opened = format!("({rest}");
            return logic_tree(or, negated, &opened, whole, before + prefix.len() - 1);
        }
    }
    let mut reader = Reader::new(item);
    let refused = |fault: Fault| ApiError::parse("logic tree", whole, before + fault.at + 1, fault.details);
    let field = reader.field().map_err(|fault| refused(if fault.at == 0 { no_item(item) } else { fault }))?;
    if !reader.eat('.') {
        return Err(refused(reader.fault("letter, digit, \"-\", \"->>\", \"->\" or delimiter (.)")));
    }
    let rest = reader.rest();
    let mut condition = condition(field, rest, rest)?;
    if let Value::One(value) = &mut condition.value {
        *value = unquote_value(value);
    }
    Ok(Logic::Condition(condition))
}

/// What PostgREST says of an item of a logic tree which starts with no name.
fn no_item(item: &str) -> Fault {
    Reader::new(item).fault(&format!("{NAME}, negation operator (not) or logic operator (and, or)"))
}

/// `order=col.desc.nullslast,projects(name)` : the terms of an order, by a column or by one of an embedded table.
///
/// # Errors
///
/// `PGRST100` for a term which can not be read.
pub fn order(text: &str) -> Result<Vec<OrderTerm>, ApiError> {
    let mut reader = Reader::new(text);
    let mut terms = Vec::new();
    loop {
        terms.push(reader.order_term().map_err(|fault| fault.of("order", text))?);
        if !reader.eat(',') {
            return Ok(terms);
        }
    }
}

/// `select=id,amount.sum(),project:projects(name),...spread(a)` : the tree of a `select`. What follows its last item is
/// left out, as PostgREST leaves it out ; so is a `select` which starts with no item.
///
/// # Errors
///
/// `PGRST100` for an item which can not be read.
pub fn select(text: &str) -> Result<Vec<SelectItem>, ApiError> {
    let items = Reader::new(text).items().map_err(|fault| fault.of("select parameter", text))?;
    Ok(if items.is_empty() { vec![SelectItem::Star] } else { items })
}

/// What may start a name.
const NAME: &str = "field name (* or [a..z0..9_$])";
/// What may start an item of a `select`.
const ITEM: &str = "\"...\", field name (* or [a..z0..9_$]), \"*\" or \"count()\"";
/// What may follow a column of a `select`.
const AFTER_COLUMN: &str = "letter, digit, \"-\", \"->>\", \"->\", \"::\", \".\", \")\", \",\" or end of input";

/// Where a part could not be read, and what PostgREST says of it.
#[derive(Debug, PartialEq, Eq)]
struct Fault {
    /// The characters before it.
    at: usize,
    details: String,
}

impl Fault {
    /// The error of a part (`select parameter`, `order`), whose whole text is `text`.
    fn of(self, what: &str, text: &str) -> ApiError {
        ApiError::parse(what, text, self.at + 1, self.details)
    }
}

/// A reader of a piece of the grammar.
struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Reader<'a> {
    fn new(text: &'a str) -> Self {
        Self { text, at: 0 }
    }

    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn done(&self) -> bool {
        self.at >= self.text.len()
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn eat(&mut self, wanted: char) -> bool {
        if self.peek() == Some(wanted) {
            self.at += wanted.len_utf8();
            true
        } else {
            false
        }
    }

    fn eat_text(&mut self, wanted: &str) -> bool {
        if self.rest().starts_with(wanted) {
            self.at += wanted.len();
            true
        } else {
            false
        }
    }

    /// Spaces, which may stand around every item.
    fn spaces(&mut self) {
        self.at += self.rest().len() - self.rest().trim_start().len();
    }

    /// What is at the reader is none of `expected`.
    fn fault(&self, expected: &str) -> Fault {
        Fault {
            at: self.text[..self.at].chars().count(),
            details: format!("unexpected {} expecting {expected}", unexpected(self.text, self.at)),
        }
    }

    /// A letter, a digit, `_`, `$` or a space : what a name is made of.
    const fn is_of_name(character: char) -> bool {
        matches!(character, '_' | '$' | ' ')
    }

    /// A name : between double quotes, or letters, digits, `_`, `$`, spaces inside it, and a `-` which no `>` follows.
    fn name(&mut self) -> Option<String> {
        if self.peek() == Some('"') {
            let mut name = String::new();
            let mut characters = self.rest().char_indices().skip(1);
            while let Some((at, character)) = characters.next() {
                match character {
                    '\\' => {
                        if let Some((_, next)) = characters.next() {
                            name.push(next);
                        }
                    }
                    '"' => {
                        self.at += at + 1;
                        return Some(name);
                    }
                    other => name.push(other),
                }
            }
            return None;
        }
        let rest = self.rest();
        let mut end = 0;
        let bytes = rest.as_bytes();
        for (at, character) in rest.char_indices() {
            let allowed = character.is_alphanumeric()
                || Self::is_of_name(character)
                || (character == '-' && bytes.get(at + 1) != Some(&b'>'));
            if !allowed {
                break;
            }
            end = at + character.len_utf8();
        }
        let name = rest[..end].trim();
        if name.is_empty() {
            return None;
        }
        self.at += end;
        Some(name.to_owned())
    }

    /// A column with its path into JSON.
    fn field(&mut self) -> Result<Field, Fault> {
        let Some(name) = self.name() else { return Err(self.fault(NAME)) };
        let mut json_path = Vec::new();
        loop {
            let double = if self.eat_text("->>") {
                true
            } else if self.eat_text("->") {
                false
            } else {
                break;
            };
            let Some(key) = self.name() else { return Err(self.fault(NAME)) };
            json_path.push(if double { JsonStep::DoubleArrow(key) } else { JsonStep::Arrow(key) });
        }
        Ok(Field { name, json_path })
    }

    /// A type after `::`, when one follows : words of letters, digits and `_`.
    fn cast(&mut self) -> Result<Option<String>, Fault> {
        if !self.eat_text("::") {
            return Ok(None);
        }
        let start = self.at;
        match self.name() {
            Some(cast) if cast.chars().all(|found| found.is_ascii_alphanumeric() || matches!(found, '_' | ' ')) => {
                Ok(Some(cast))
            }
            _ => {
                self.at = start;
                Err(self.fault("letter or digit"))
            }
        }
    }

    /// The items of a `select`, up to its end or a `)` : none when what is there starts no item.
    fn items(&mut self) -> Result<Vec<SelectItem>, Fault> {
        let mut items = Vec::new();
        let starts = self.rest().trim_start();
        let first = starts.chars().next();
        if !starts.starts_with("...") && !first.is_some_and(|found| found.is_alphanumeric() || "*\"_$-".contains(found))
        {
            return Ok(items);
        }
        loop {
            items.push(self.item()?);
            self.spaces();
            if !self.eat(',') {
                return Ok(items);
            }
        }
    }

    /// One item of a `select`.
    fn item(&mut self) -> Result<SelectItem, Fault> {
        self.spaces();
        if self.eat_text("...") {
            let Some(name) = self.name() else { return Err(self.fault(NAME)) };
            return Ok(SelectItem::Embed(Embed { spread: true, ..self.embed(name, None)? }));
        }
        if self.eat('*') {
            return Ok(SelectItem::Star);
        }
        let start = self.at;
        let Some(first) = self.name() else { return Err(self.fault(ITEM)) };
        // `alias:thing` : a single `:` (a cast is `::`).
        let alias = if self.peek() == Some(':') && !self.rest().starts_with("::") {
            self.at += 1;
            Some(first)
        } else {
            self.at = start;
            None
        };
        if self.rest().trim_start().starts_with("count()") {
            self.spaces();
            self.at += "count()".len();
            let answer_cast = self.cast()?;
            self.ends("\"::\", \")\", \",\" or end of input")?;
            return Ok(SelectItem::Aggregate {
                function: Aggregate::Count,
                field: None,
                cast: None,
                answer_cast,
                alias,
            });
        }
        let field = self.field()?;
        // A name with parentheses is an embedded table, whatever the name : `sum()` is one too.
        if field.json_path.is_empty() && matches!(self.peek(), Some('(' | '!')) {
            return Ok(SelectItem::Embed(self.embed(field.name, alias)?));
        }
        let cast = self.cast()?;
        if !self.eat('.') {
            self.ends(if cast.is_some() {
                "letter, digit, \".\", \")\", \",\" or end of input"
            } else {
                AFTER_COLUMN
            })?;
            return Ok(SelectItem::Column { field, alias, cast });
        }
        let Some(function) = Aggregate::ALL.into_iter().find(|function| self.eat_text(function.name())) else {
            return Err(self.fault("\"sum\", \"avg\", \"count\", \"max\" or \"min\""));
        };
        if !self.eat_text("()") {
            // What stands after the `(` is what is unexpected, at the place of the parentheses.
            let fault = self.fault("\"()\"");
            let inside = self.at + usize::from(self.peek() == Some('('));
            return Err(Fault {
                details: format!("unexpected {} expecting \"()\"", unexpected(self.text, inside)),
                ..fault
            });
        }
        let answer_cast = self.cast()?;
        self.ends("\"::\", \")\", \",\" or end of input")?;
        Ok(SelectItem::Aggregate { function, field: Some(field), cast, answer_cast, alias })
    }

    /// An item ends here : `,`, `)` or the end.
    fn ends(&self, expected: &str) -> Result<(), Fault> {
        match self.peek() {
            None | Some(',' | ')') => Ok(()),
            Some(found) => Err(self.fault_of(found, expected)),
        }
    }

    /// A character stands where a piece has to end : PostgREST names it between single quotes there.
    fn fault_of(&self, found: char, expected: &str) -> Fault {
        Fault { details: format!("unexpected '{found}' expecting {expected}"), ..self.fault(expected) }
    }

    /// `!hint!inner(items)`, after the name of an embedded table.
    fn embed(&mut self, name: String, alias: Option<String>) -> Result<Embed, Fault> {
        let mut hint = None;
        let mut join = None;
        while self.eat('!') {
            let Some(word) = self.name() else { return Err(self.fault(NAME)) };
            match word.as_str() {
                "inner" => join = Some(Join::Inner),
                "left" => join = Some(Join::Left),
                _ => hint = Some(word),
            }
        }
        if !self.eat('(') {
            return Err(self.fault("letter, digit, \"-\", \"!\" or \"(\""));
        }
        let select = self.items()?;
        self.spaces();
        if !self.eat(')') {
            return Err(self.fault(AFTER_COLUMN));
        }
        Ok(Embed { name, alias, hint, join, spread: false, select })
    }

    /// One term of an order : `col.desc.nullslast`, `projects(name).desc`.
    fn order_term(&mut self) -> Result<OrderTerm, Fault> {
        const DIRECTIONS: [(&str, bool); 2] = [(".asc", false), (".desc", true)];
        const NULLS: [(&str, Nulls); 2] = [(".nullsfirst", Nulls::First), (".nullslast", Nulls::Last)];
        self.spaces();
        let first = self.field()?;
        let (relation, field) = if first.json_path.is_empty() && self.eat('(') {
            let field = self.field()?;
            if !self.eat(')') {
                return Err(self.fault("letter, digit, \"-\", \"->>\", \"->\" or \")\""));
            }
            (Some(first.name), field)
        } else {
            (None, first)
        };
        let descending = DIRECTIONS.into_iter().find(|(word, _)| self.eat_text(word)).map(|(_, descending)| descending);
        let nulls = NULLS.into_iter().find(|(word, _)| self.eat_text(word)).map(|(_, nulls)| nulls);
        self.spaces();
        if self.done() || self.peek() == Some(',') {
            return Ok(OrderTerm { relation, field, descending, nulls });
        }
        if nulls.is_none() && self.eat('.') {
            return Err(self.fault(if descending.is_some() {
                "\"nullsfirst\" or \"nullslast\""
            } else {
                "\"asc\", \"desc\", \"nullsfirst\" or \"nullslast\""
            }));
        }
        Err(self.fault_of(self.peek().unwrap_or(' '), "\",\" or end of input"))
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
                field: Field { name: "metadata".to_owned(), json_path: vec![JsonStep::Arrow("points".to_owned())] },
                alias: Some("points".to_owned()),
                cast: None
            }
        );
        assert_eq!(
            read[4],
            SelectItem::Column {
                field: Field {
                    name: "metadata".to_owned(),
                    json_path: vec![JsonStep::DoubleArrow("label".to_owned())]
                },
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
                field: Some(Field {
                    name: "meta".to_owned(),
                    json_path: vec![JsonStep::DoubleArrow("score".to_owned())]
                }),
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
        // What follows the last item is left out, as is a select which starts with none.
        assert_eq!(select("id)").expect("read"), [column("id")]);
        assert_eq!(select("*.count()").expect("read"), [SelectItem::Star]);
        assert_eq!(select("(id)").expect("read"), [SelectItem::Star]);
    }

    #[test]
    fn filters_of_the_suite_are_read() {
        let read = query("select=id,title&priority=gte.2&priority=lt.5&status=neq.done&order=id.asc").expect("read");
        let root = read.level(&[]).expect("the root");
        assert_eq!(root.filters.len(), 3);
        let Logic::Condition(first) = &root.filters[0] else { panic!("a condition") };
        assert_eq!(first.operator, Operator::Gte);
        assert_eq!(first.value, Value::One("2".to_owned()));
        assert_eq!(
            root.order,
            [OrderTerm { relation: None, field: Field::named("id"), descending: Some(false), nulls: None }]
        );

        let read = query("title=like(any).%7B%25pad%25,%25mirror%25%7D").expect("read");
        let Logic::Condition(like) = &read.level(&[]).expect("root").filters[0] else { panic!("a condition") };
        assert_eq!(like.quantifier, Some(Quantifier::Any));
        assert_eq!(like.value, Value::One("{%pad%,%mirror%}".to_owned()));

        let read = query("status=in.(todo,doing)&assignee_id=is.null&tags=not.cs.%7Burgent%7D").expect("read");
        let filters = &read.level(&[]).expect("root").filters;
        let Logic::Condition(listed) = &filters[0] else { panic!("a condition") };
        assert_eq!(listed.value, Value::List(vec!["todo".to_owned(), "doing".to_owned()]));
        let Logic::Condition(null) = &filters[1] else { panic!("a condition") };
        assert_eq!((null.operator.clone(), null.value.clone()), (Operator::Is, Value::One("null".to_owned())));
        let Logic::Condition(not) = &filters[2] else { panic!("a condition") };
        assert!(not.negated);
        assert_eq!(not.operator, Operator::Cs);

        let read = query("search=wfts(english).launch%20pad&metadata->>label=eq.hot").expect("read");
        let filters = &read.level(&[]).expect("root").filters;
        let Logic::Condition(search) = &filters[0] else { panic!("a condition") };
        assert_eq!(search.operator, Operator::Fts(TextSearch::Websearch, Some("english".to_owned())));
        assert_eq!(search.value, Value::One("launch pad".to_owned()));
        let Logic::Condition(json) = &filters[1] else { panic!("a condition") };
        assert_eq!(json.field.json_path, [JsonStep::DoubleArrow("label".to_owned())]);

        let read = query("projects.name=eq.Telescope&tasks.order=title.desc&tasks.limit=1").expect("read");
        assert_eq!(read.level(&["projects".to_owned()]).expect("projects").filters.len(), 1);
        let tasks = read.level(&["tasks".to_owned()]).expect("tasks");
        assert_eq!(tasks.limit, Some(1));
        assert_eq!(tasks.order[0].descending, Some(true));
    }

    #[test]
    fn a_filter_is_of_the_column_its_name_starts_with() {
        let filters = |text: &str| {
            let query = query(text).expect(text);
            query.level(&[]).map(|level| level.filters.clone()).unwrap_or_default()
        };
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
        let Logic::Tree { or, negated, items } = &read.level(&[]).expect("root").filters[0] else { panic!("a tree") };
        assert!(*or && !*negated);
        assert_eq!(items.len(), 2);
        let Logic::Tree { or: inner_or, items: inner, .. } = &items[0] else { panic!("a tree") };
        assert!(!*inner_or);
        assert_eq!(inner.len(), 2);
        let Logic::Condition(like) = &items[1] else { panic!("a condition") };
        assert_eq!(like.value, Value::One("*mirror*".to_owned()));

        let read = query("not.or=(a.eq.%22x,y%22,b.in.(1,2))").expect("read");
        let Logic::Tree { negated, items, .. } = &read.level(&[]).expect("root").filters[0] else { panic!("a tree") };
        assert!(*negated);
        let Logic::Condition(quoted) = &items[0] else { panic!("a condition") };
        assert_eq!(quoted.value, Value::One("x,y".to_owned()));
        let Logic::Condition(listed) = &items[1] else { panic!("a condition") };
        assert_eq!(listed.value, Value::List(vec!["1".to_owned(), "2".to_owned()]));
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
    fn the_arguments_of_a_function_are_its_own_names() {
        let asked = pairs("a=40&b=2&select=title&title=eq.x&order=title");
        assert_eq!(plain_parameters(&asked), ["a", "b", "title"]);
        let read = query_for_function(&asked, &["a", "b"]).expect("read");
        assert_eq!(read.arguments, [("a".to_owned(), "40".to_owned()), ("b".to_owned(), "2".to_owned())]);
        assert_eq!(read.select, [column("title")]);
        assert_eq!(read.level(&[]).expect("root").filters.len(), 1);
        // For a table, a parameter without an operator is a filter which can not be read.
        assert_eq!(query("status=todo").map_err(|error| error.code), Err("PGRST100".to_owned()));
    }

    #[test]
    fn a_value_which_is_no_filter_is_an_argument_of_a_call_by_get() {
        // `/graphql/v1` asked by GET : PostgREST looks for a function `graphql(query)`, it reads no filter.
        let asked = pairs("query=%7B%20__typename%20%7D");
        assert_eq!(arguments_by_get(&asked, &[]), ["query"]);
        let read = query_for_function(&asked, &arguments_by_get(&asked, &[])).expect("read");
        assert_eq!(read.arguments, [("query".to_owned(), "{ __typename }".to_owned())]);

        let asked = pairs(
            "a=40&extra=1&title=eq.x&state=not.is.null&id=in.(1,2)&body=fts(english).cat&word=eq&flag=EQ.1&select=title&\
             order=title&limit=2&projects.name=eq.y&a=41",
        );
        // `a` is a name the function takes ; `extra`, `word` and `flag` hold no filter.
        assert_eq!(arguments_by_get(&asked, &["a", "b"]), ["a", "extra", "word", "flag"]);
        // A name the function takes stays an argument, whatever its value.
        assert_eq!(arguments_by_get(&pairs("a=eq.1&b=lt.2"), &["a"]), ["a"]);
        assert!(
            ["eq.1", "not.eq.1", "not.x", "in.(1,2)", "is.null", "fts(english).cat", "eq(any).{1,2}", "adj.[1,2)"]
                .iter()
                .all(|value| is_filter(value))
        );
        assert!(
            !["1", "{ __typename }", "eq", "nope.1", "EQ.1", "nothing", "fts(english)", "x.y", ""]
                .iter()
                .any(|value| is_filter(value))
        );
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
        assert_eq!(terms[1].field.json_path, [JsonStep::DoubleArrow("tier".to_owned())]);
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
        // A range which is no number is no range.
        let read = query("limit=x&offset=2").expect("read");
        let root = read.level(&[]).expect("the root");
        assert_eq!((root.limit, root.offset), (None, Some(2)));
    }

    #[test]
    fn a_path_into_json_is_named_by_its_last_key() {
        let named = |text: &str| field(text).expect("read").json_name().map(str::to_owned);
        assert_eq!(named("meta->points").as_deref(), Some("points"));
        assert_eq!(named("meta->>label").as_deref(), Some("label"));
        assert_eq!(named("meta->tags->0").as_deref(), Some("tags"));
        assert_eq!(named("meta->0").as_deref(), Some("meta"));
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
        assert_eq!(read.columns, Some(vec!["name".to_owned(), "color".to_owned()]));
        assert_eq!(read.on_conflict, Some(vec!["name".to_owned()]));
    }
}
