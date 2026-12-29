//! What a channel asks for with a binding of `postgres_changes`, read as Realtime reads it : the event, the schema, the
//! table, the filters (`price=gt.10,status=in.(a,b),note=not.is.null`, all of which a row has to pass) and the columns
//! (`select`).

use serde_json::{Map, Value, json};

use super::refusals::{inspected, inspected_list, inspected_tuples, inspected_value};

/// The operators of a filter (`realtime.equality_op`).
const OPERATORS: [&str; 13] =
    ["eq", "neq", "lt", "lte", "gt", "gte", "in", "like", "ilike", "is", "match", "imatch", "isdistinct"];

/// One filter : `column=not.op.value`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Filter {
    pub column: String,
    pub operator: String,
    pub value: String,
    pub negated: bool,
}

/// What a binding asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Wanted {
    /// `*`, `INSERT`, `UPDATE`, `DELETE`.
    pub action: &'static str,
    pub schema: String,
    pub table: String,
    pub filters: Vec<Filter>,
    /// The columns it wants, none but the key when the list is empty. `None` : all.
    pub columns: Option<Vec<String>>,
}

impl Wanted {
    /// What the parameters of a binding ask for.
    ///
    /// # Errors
    ///
    /// Realtime's words for what they lack.
    pub(super) fn of(asked: &Map<String, Value>) -> Result<Self, String> {
        let action = match asked.get("event").and_then(Value::as_str).map(str::to_uppercase).as_deref() {
            Some("INSERT") => "INSERT",
            Some("UPDATE") => "UPDATE",
            Some("DELETE") => "DELETE",
            _ => "*",
        };
        let columns = match asked.get("select") {
            Some(Value::Array(columns)) => Some(columns.iter().filter_map(Value::as_str).map(str::to_owned).collect()),
            Some(Value::String(_)) => {
                return Err("Error parsing `select` params: expected a list of column name strings, e.g. select: [\"col1\", \"col2\"]".to_owned());
            }
            _ => None,
        };
        let text = |name: &str| asked.get(name).map(Value::as_str);
        let (schema, table, filters) = match (text("schema"), text("table"), text("filter")) {
            (Some(Some(schema)), Some(Some(table)), Some(Some(filter))) => {
                let filters = parsed(filter).map_err(|why| format!("Error parsing `filter` params: {why}"))?;
                (schema, table, filters)
            }
            (Some(Some(schema)), Some(Some(table)), None) => (schema, table, Vec::new()),
            (Some(Some(schema)), None, None) => (schema, "*", Vec::new()),
            (None, Some(Some(table)), None) => ("public", table, Vec::new()),
            _ => {
                let said = if asked.contains_key("user_token") || asked.contains_key("auth_token") {
                    "<redacted>".to_owned()
                } else {
                    inspected_value(&Value::Object(asked.clone()))
                };
                return Err(format!(
                    "No subscription params provided. Please provide at least a `schema` or `table` to subscribe to: {said}"
                ));
            }
        };
        if columns.is_some() && (schema == "*" || table == "*") {
            return Err("Column selection is not supported for wildcard subscriptions. Provide an explicit schema and table name.".to_owned());
        }
        Ok(Self { action, schema: schema.to_owned(), table: table.to_owned(), filters, columns })
    }

    /// The filters as the statement which subscribes takes them : `[[column, op, value, negated], …]`.
    pub(super) fn filters_json(&self) -> String {
        let one = |filter: &Filter| json!([filter.column, filter.operator, filter.value, filter.negated]);
        Value::Array(self.filters.iter().map(one).collect()).to_string()
    }

    /// The parameters as Realtime prints them in its refusals :
    /// `[event: INSERT, schema: public, table: activities, filters: [{"user_id", "eq", "undefined", false}], select: nil]`.
    pub(super) fn said(&self) -> String {
        let one = |filter: &Filter| {
            let texts = [&filter.column, &filter.operator, &filter.value].map(|text| inspected(text));
            texts.into_iter().chain([filter.negated.to_string()]).collect()
        };
        let filters = inspected_tuples(&self.filters.iter().map(one).collect::<Vec<_>>());
        let columns = self.columns.as_ref().map_or_else(
            || "nil".to_owned(),
            |columns| inspected_list(&columns.iter().map(|column| inspected(column)).collect::<Vec<_>>()),
        );
        let (event, schema, table) = (self.action, &self.schema, &self.table);
        format!("[event: {event}, schema: {schema}, table: {table}, filters: {filters}, select: {columns}]")
    }
}

/// The filters of a text : split at its commas, those between parentheses and in quotes left alone.
fn parsed(filter: &str) -> Result<Vec<Filter>, String> {
    let filter = filter.trim();
    if filter.is_empty() { Ok(Vec::new()) } else { split(filter).into_iter().map(one).collect() }
}

fn split(filter: &str) -> Vec<&str> {
    let bytes = filter.as_bytes();
    let (mut parts, mut from, mut depth, mut quoted, mut before, mut at) = (Vec::new(), 0, 0_usize, false, 0_u8, 0);
    while at < bytes.len() {
        let byte = bytes[at];
        match byte {
            b'\\' if quoted => {
                at += 1;
                before = bytes.get(at).copied().unwrap_or(0);
                at += 1;
                continue;
            }
            b'"' if quoted => quoted = false,
            _ if quoted => {}
            // (A quote opens a value : after the point of its operator, or in a list.)
            b'"' if matches!(before, b'.' | b'(' | b',') => quoted = true,
            b'(' => depth += 1,
            b')' => depth = depth.saturating_sub(1),
            b',' if depth == 0 => {
                parts.push(&filter[from..at]);
                at += 1;
                (from, before) = (at, 0);
                continue;
            }
            _ => {}
        }
        before = byte;
        at += 1;
    }
    parts.push(&filter[from..]);
    parts
}

fn one(part: &str) -> Result<Filter, String> {
    let part = part.trim();
    if part.is_empty() {
        return Err("filter must not contain empty segments (check for extra commas)".to_owned());
    }
    let (column, rest) = part.split_once('=').ok_or_else(|| inspected_list(&[inspected(part)]))?;
    let (negated, rest) = rest.strip_prefix("not.").map_or((false, rest), |rest| (true, rest));
    let (operator, value) = rest.split_once('.').ok_or_else(|| inspected_list(&[inspected(rest)]))?;
    if !OPERATORS.contains(&operator) {
        return Err(inspected_list(&[inspected(operator), inspected(value)]));
    }
    let value = if operator == "in" {
        let list = value.strip_prefix('(').and_then(|value| value.strip_suffix(')'));
        format!("{{{}}}", list.ok_or("`in` filter value must be wrapped by parentheses")?)
    } else {
        unquoted(value)
    };
    Ok(Filter { column: column.to_owned(), operator: operator.to_owned(), value, negated })
}

/// A value without the quotes around it (`"a,b"`, `\"` in it) ; one which is not in quotes as a whole stays as it is.
fn unquoted(value: &str) -> String {
    let Some(rest) = value.strip_prefix('"') else { return value.to_owned() };
    let (mut out, mut letters) = (String::with_capacity(rest.len()), rest.chars());
    while let Some(letter) = letters.next() {
        match letter {
            '"' => return if letters.next().is_none() { out } else { value.to_owned() },
            '\\' => match letters.next() {
                Some(escaped) => out.push(escaped),
                None => return value.to_owned(),
            },
            letter => out.push(letter),
        }
    }
    value.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(asked: &Value) -> Result<Wanted, String> {
        Wanted::of(asked.as_object().unwrap())
    }

    fn filters(filter: &str) -> Vec<(String, String, String, bool)> {
        let wanted = of(&json!({ "schema": "public", "table": "t", "filter": filter })).unwrap();
        wanted.filters.into_iter().map(|one| (one.column, one.operator, one.value, one.negated)).collect()
    }

    fn row(column: &str, operator: &str, value: &str, negated: bool) -> (String, String, String, bool) {
        (column.to_owned(), operator.to_owned(), value.to_owned(), negated)
    }

    /// The examples of Realtime's own source (`Subscriptions.parse_subscription_params`), and its quotes.
    #[test]
    fn filters_are_read_as_realtime_reads_them() {
        assert_eq!(filters("subject=eq.hey"), [row("subject", "eq", "hey", false)]);
        assert_eq!(filters("subject=in.(hidee,ho)"), [row("subject", "in", "{hidee,ho}", false)]);
        assert_eq!(filters("subject=not.like.hey%"), [row("subject", "like", "hey%", true)]);
        assert_eq!(filters("id=gt.0,id=lt.100"), [row("id", "gt", "0", false), row("id", "lt", "100", false)]);
        assert_eq!(filters(" a=eq.1 , b=is.null "), [row("a", "eq", "1", false), row("b", "is", "null", false)]);
        for none in ["", "   "] {
            assert_eq!(filters(none), []);
        }
        // A value may hold dots, an equals sign, and commas within quotes or parentheses.
        assert_eq!(filters("v=eq.1.5"), [row("v", "eq", "1.5", false)]);
        assert_eq!(filters("v=eq.a=b"), [row("v", "eq", "a=b", false)]);
        assert_eq!(
            filters(r#"v=eq."a,b",w=in.("x,1",y),z=neq.1"#),
            [row("v", "eq", "a,b", false), row("w", "in", r#"{"x,1",y}"#, false), row("z", "neq", "1", false)]
        );
        assert_eq!(filters(r#"v=eq."say \"hi\", please""#), [row("v", "eq", r#"say "hi", please"#, false)]);
        assert_eq!(filters(r#"v=eq.it"s,w=eq.1"#), [row("v", "eq", "it\"s", false), row("w", "eq", "1", false)]);
        assert_eq!(filters(r#"v=eq."a"b"#), [row("v", "eq", r#""a"b"#, false)], "no value in quotes as a whole");
        assert_eq!(filters("v=eq.é,w=eq.ü"), [row("v", "eq", "é", false), row("w", "eq", "ü", false)]);
    }

    #[test]
    fn what_can_not_be_read_is_said_in_realtime_s_words() {
        let refused = |filter: &str| of(&json!({ "schema": "public", "table": "t", "filter": filter })).unwrap_err();
        for (filter, why) in [
            ("undefined", r#"["undefined"]"#),
            ("subject=foo.hey", r#"["foo", "hey"]"#),
            ("subject=eq", r#"["eq"]"#),
            ("a=eq.1,,b=eq.2", "filter must not contain empty segments (check for extra commas)"),
            ("a=eq.1,", "filter must not contain empty segments (check for extra commas)"),
            ("a=in.1,b=eq.2", "`in` filter value must be wrapped by parentheses"),
        ] {
            assert_eq!(refused(filter), format!("Error parsing `filter` params: {why}"), "{filter}");
        }
        let nothing =
            "No subscription params provided. Please provide at least a `schema` or `table` to subscribe to: ";
        assert_eq!(of(&json!({})).unwrap_err(), format!("{nothing}%{{}}"));
        assert_eq!(
            of(&json!({ "event": "*", "filter": null, "schema": "public", "table": "t" })).unwrap_err(),
            format!(r#"{nothing}%{{"event" => "*", "filter" => nil, "schema" => "public", "table" => "t"}}"#)
        );
        assert!(
            of(&json!({ "schema": "public", "table": "t", "select": "a,b" }))
                .unwrap_err()
                .starts_with("Error parsing `select` params: ")
        );
        assert!(
            of(&json!({ "schema": "public", "select": ["a"] }))
                .unwrap_err()
                .starts_with("Column selection is not supported")
        );
    }

    #[test]
    fn a_binding_names_its_table_or_all_of_them() {
        let all = of(&json!({ "schema": "public" })).unwrap();
        assert_eq!((all.action, all.schema.as_str(), all.table.as_str(), all.columns), ("*", "public", "*", None));
        let table = of(&json!({ "table": "t", "event": "insert" })).unwrap();
        assert_eq!((table.action, table.schema.as_str()), ("INSERT", "public"));
        // An event nobody knows is any event, as on Supabase.
        let some = of(&json!({ "event": "TRUNCATE", "schema": "s", "table": "t", "select": ["a", 5, "b"] })).unwrap();
        assert_eq!((some.action, some.columns.clone()), ("*", Some(vec!["a".to_owned(), "b".to_owned()])));
        assert_eq!(some.said(), r#"[event: *, schema: s, table: t, filters: [], select: ["a", "b"]]"#);
        let filtered = of(
            &json!({ "event": "INSERT", "schema": "public", "table": "activities", "filter": "user_id=eq.undefined" }),
        )
        .unwrap();
        assert_eq!(
            filtered.said(),
            r#"[event: INSERT, schema: public, table: activities, filters: [{"user_id", "eq", "undefined", false}], select: nil]"#
        );
        assert_eq!(filtered.filters_json(), r#"[["user_id","eq","undefined",false]]"#);
    }
}
