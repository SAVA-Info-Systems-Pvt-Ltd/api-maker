//! The body of a request, by its `Content-Type`, as PostgREST reads it : JSON, CSV or a form for a table and a function, and a text,
//! an XML document or bytes for a function of one argument without a name.

use std::borrow::Cow;
use std::fmt;

use serde::Deserialize;
use serde::de::{Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};

use super::error::ApiError;

/// What a body is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// `application/json`, or nothing said.
    Json,
    /// `text/csv`.
    Csv,
    /// `application/x-www-form-urlencoded`.
    Form,
    /// `text/plain`.
    Text,
    /// `text/xml`.
    Xml,
    /// `application/octet-stream`.
    Bytes,
    /// Another one.
    Other(String),
}

impl Kind {
    /// The kind a `Content-Type` says.
    #[must_use]
    pub fn of(content_type: Option<&str>) -> Self {
        let Some(said) = content_type.map(str::trim).filter(|said| !said.is_empty()) else { return Self::Json };
        match said.split(';').next().unwrap_or_default().trim().to_ascii_lowercase().as_str() {
            // (`application/vnd.pgrst.object+json` is what an answer is asked in ; older clients say it of their body.)
            "application/json" | "application/vnd.pgrst.array+json" | "application/vnd.pgrst.array" => Self::Json,
            "text/csv" => Self::Csv,
            "application/x-www-form-urlencoded" => Self::Form,
            "text/plain" => Self::Text,
            "text/xml" => Self::Xml,
            "application/octet-stream" => Self::Bytes,
            _ => Self::Other(said.to_owned()),
        }
    }

    /// Whether a body of this kind is one value, for a function of one argument without a name.
    #[must_use]
    pub const fn is_one_value(&self) -> bool {
        matches!(self, Self::Text | Self::Xml | Self::Bytes)
    }

    /// The refusal of a body nobody reads.
    #[must_use]
    pub fn refused(&self) -> ApiError {
        let said = match self {
            Self::Json => "application/json",
            Self::Csv => "text/csv",
            Self::Form => "application/x-www-form-urlencoded",
            Self::Text => "text/plain",
            Self::Xml => "text/xml",
            Self::Bytes => "application/octet-stream",
            Self::Other(said) => said,
        };
        ApiError::invalid_body(format!("Content-Type not acceptable: {said}"))
    }
}

/// What the body of a request gives a write or a function.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Payload {
    /// The body as JSON (or the one value of a function of one argument without a name).
    pub text: String,
    /// The columns or the arguments it gives, each once, in the order of their names.
    pub names: Vec<String>,
}

/// The names an object has, or the ones of the objects of a list, of a JSON text whose values are not read.
enum Named<'a> {
    Object(Vec<Cow<'a, str>>),
    /// The names of the first one ; `None` for an empty list. `alike` : each one is an object of the same names.
    List {
        first: Option<Vec<Cow<'a, str>>>,
        alike: bool,
    },
    /// A value which has no names.
    Value,
}

/// A name of an object, taken from the text where it stands as it is.
struct Name<'a>(Cow<'a, str>);

impl<'de: 'a, 'a> Deserialize<'de> for Name<'a> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Reads;
        impl<'de> Visitor<'de> for Reads {
            type Value = Name<'de>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a name")
            }

            fn visit_borrowed_str<E>(self, text: &'de str) -> Result<Self::Value, E> {
                Ok(Name(Cow::Borrowed(text)))
            }

            fn visit_str<E>(self, text: &str) -> Result<Self::Value, E> {
                Ok(Name(Cow::Owned(text.to_owned())))
            }
        }
        deserializer.deserialize_str(Reads)
    }
}

impl<'de: 'a, 'a> Deserialize<'de> for Named<'a> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Reads;
        impl<'de> Visitor<'de> for Reads {
            type Value = Named<'de>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a JSON value")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut names: Vec<Cow<'de, str>> = Vec::with_capacity(map.size_hint().unwrap_or(8));
                while let Some((Name(name), IgnoredAny)) = map.next_entry()? {
                    names.push(name);
                }
                names.sort_unstable();
                names.dedup();
                Ok(Named::Object(names))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Self::Value, A::Error> {
                let (mut first, mut alike) = (None, true);
                while let Some(one) = list.next_element::<Named<'de>>()? {
                    match (one, &first) {
                        (Named::Object(names), None) => first = Some(names),
                        (Named::Object(names), Some(first)) => alike &= names == *first,
                        _ => {
                            alike = false;
                            first.get_or_insert_with(Vec::new);
                        }
                    }
                }
                Ok(Named::List { first, alike })
            }

            fn visit_bool<E>(self, _: bool) -> Result<Self::Value, E> {
                Ok(Named::Value)
            }

            fn visit_i64<E>(self, _: i64) -> Result<Self::Value, E> {
                Ok(Named::Value)
            }

            fn visit_u64<E>(self, _: u64) -> Result<Self::Value, E> {
                Ok(Named::Value)
            }

            fn visit_f64<E>(self, _: f64) -> Result<Self::Value, E> {
                Ok(Named::Value)
            }

            fn visit_str<E>(self, _: &str) -> Result<Self::Value, E> {
                Ok(Named::Value)
            }

            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(Named::Value)
            }
        }
        deserializer.deserialize_any(Reads)
    }
}

impl Payload {
    /// A JSON body : an object, or a list of objects which all have the same names. A value which is neither gives nothing, as an
    /// empty list. `columns` : the names the request says itself (`columns=`), then the body is the database's to read.
    /// `call` : a function may be called without a body.
    ///
    /// # Errors
    ///
    /// `PGRST102` for a text which is no JSON, or whose objects have not all the same names.
    pub fn of_json(text: String, columns: Option<&[String]>, call: bool) -> Result<Self, ApiError> {
        if let Some(columns) = columns {
            return Ok(Self { text, names: columns.to_vec() });
        }
        if text.is_empty() && call {
            return Ok(Self { text, names: Vec::new() });
        }
        let read = serde_json::from_str(&text).map_err(|_| ApiError::invalid_body("Empty or invalid json"))?;
        let names = match read {
            Named::Object(names) | Named::List { first: Some(names), alike: true } => names,
            Named::List { first: Some(_), alike: false } => {
                return Err(ApiError::invalid_body("All object keys must match"));
            }
            Named::List { first: None, .. } | Named::Value => {
                return Ok(Self { text: "[]".to_owned(), names: Vec::new() });
            }
        };
        let names = names.into_iter().map(Cow::into_owned).collect();
        Ok(Self { text, names })
    }

    /// The rows of a CSV as a JSON list of objects : the first line names the columns, `NULL` is null, every other value a text. A
    /// line with less fields gives the first ones only.
    ///
    /// # Errors
    ///
    /// `PGRST102` for a text which is no CSV, or whose lines have not all as many fields.
    pub fn of_csv(text: &str) -> Result<Self, ApiError> {
        let mut lines = csv_lines(text)?.into_iter();
        let names = lines.next().filter(|names| names.iter().any(|name| !name.is_empty()));
        let names = names.ok_or_else(|| ApiError::invalid_body("not enough input"))?;
        let value = |text: String| if text == "NULL" { Value::Null } else { Value::String(text) };
        let rows: Vec<Map<String, Value>> = lines
            .map(|line| names.iter().cloned().zip(line.into_iter().map(value)).collect::<Map<String, Value>>())
            .collect();
        let named = |row: &Map<String, Value>| {
            let mut names: Vec<String> = row.keys().cloned().collect();
            names.sort_unstable();
            names
        };
        let given = rows.first().map(named).unwrap_or_default();
        if rows.iter().any(|row| named(row) != given) {
            return Err(ApiError::invalid_body("All lines must have same number of fields"));
        }
        let text = serde_json::to_string(&rows).unwrap_or_default();
        Ok(Self { text, names: given })
    }

    /// The fields of a form as one row : each a text, the last one of a name counts.
    #[must_use]
    pub fn of_form(text: &str) -> Self {
        let fields: Map<String, Value> =
            fields_of_form(text).into_iter().map(|(name, value)| (name, Value::String(value))).collect();
        let mut names: Vec<String> = fields.keys().cloned().collect();
        names.sort_unstable();
        Self { text: Value::Object(fields).to_string(), names }
    }
}

/// The lines of a CSV with their fields (RFC 4180) ; empty lines are left out.
fn csv_lines(text: &str) -> Result<Vec<Vec<String>>, ApiError> {
    let mut lines = Vec::new();
    let mut line: Vec<String> = Vec::new();
    let mut letters = text.chars().peekable();
    loop {
        let mut field = String::new();
        if letters.peek() == Some(&'"') {
            letters.next();
            loop {
                match letters.next() {
                    Some('"') if letters.peek() == Some(&'"') => {
                        letters.next();
                        field.push('"');
                    }
                    Some('"') => break,
                    Some(letter) => field.push(letter),
                    None => return Err(ApiError::invalid_body("not enough input")),
                }
            }
        } else {
            while let Some(letter) = letters.next_if(|letter| !matches!(letter, ',' | '\n' | '\r')) {
                field.push(letter);
            }
        }
        line.push(field);
        match letters.next() {
            Some(',') => continue,
            Some('\r') => drop(letters.next_if_eq(&'\n')),
            Some('\n') | None => {}
            Some(other) => {
                return Err(ApiError::invalid_body(format!("parse error (Failed reading: satisfy) at \"{other}\"")));
            }
        }
        if line != [""] {
            lines.push(std::mem::take(&mut line));
        }
        line.clear();
        if letters.peek().is_none() {
            return Ok(lines);
        }
    }
}

/// The fields of a form, in their order.
#[must_use]
pub fn fields_of_form(text: &str) -> Vec<(String, String)> {
    super::parse::pairs(text)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_body_is_what_its_type_says() {
        assert_eq!(Kind::of(None), Kind::Json);
        assert_eq!(Kind::of(Some("application/json; charset=utf-8")), Kind::Json);
        assert_eq!(Kind::of(Some("Text/CSV")), Kind::Csv);
        assert_eq!(Kind::of(Some("image/png")).refused().message, "Content-Type not acceptable: image/png");
    }

    fn read(payload: &Payload) -> (Value, Vec<&str>) {
        let names = payload.names.iter().map(String::as_str).collect();
        (serde_json::from_str(&payload.text).expect("JSON"), names)
    }

    #[test]
    fn a_csv_is_rows_of_texts() {
        let of_csv = |text: &str| Payload::of_csv(text);
        let rows =
            json!([{ "id": "1", "name": "Ann" }, { "id": "2", "name": "a \"b\", c" }, { "id": null, "name": "" }]);
        let csv = of_csv("id,name\r\n1,Ann\n2,\"a \"\"b\"\", c\"\nNULL,\n").expect("read");
        assert_eq!(read(&csv), (rows, vec!["id", "name"]));
        // A line which is short gives what it has, when they all are.
        assert_eq!(read(&of_csv("id,name\n1\n").expect("read")), (json!([{ "id": "1" }]), vec!["id"]));
        let said = |text: &str| of_csv(text).expect_err("refused").message;
        assert_eq!(said("id,name\n1,a\n2\n"), "All lines must have same number of fields");
        assert_eq!(said(""), "not enough input");
        assert_eq!(read(&of_csv("id\n").expect("read")), (json!([]), vec![]));
    }

    #[test]
    fn a_form_is_one_row() {
        let form = Payload::of_form("name=Ann+B&born=1990&name=Eve%20C");
        assert_eq!(read(&form), (json!({ "name": "Eve C", "born": "1990" }), vec!["born", "name"]));
    }

    #[test]
    fn a_json_body_gives_its_names() {
        let json = |text: &str| Payload::of_json(text.to_owned(), None, false);
        let names = |text: &str| json(text).expect("read").names;
        assert_eq!(names(r#"{"b":{"z":[1]},"a":null,"b":2}"#), ["a", "b"]);
        assert_eq!(names(r#"[{"b":1,"a":2},{"a":3,"b":[]}]"#), ["a", "b"]);
        assert_eq!(names(r#"{"\u0061\n":1}"#), ["a\n"]);
        let refused = |text: &str| json(text).expect_err(text).message;
        assert_eq!(refused(r#"[{"a":1},{"b":1}]"#), "All object keys must match");
        assert_eq!(refused(r#"[{"a":1},5]"#), "All object keys must match");
        assert_eq!(refused("[5]"), "All object keys must match");
        assert_eq!(refused(""), "Empty or invalid json");
        assert_eq!(refused(r#"{"a":1"#), "Empty or invalid json");
        // A value which is no object gives nothing.
        for text in ["5", "null", "true", "\"a\"", "1.5", "[]"] {
            assert_eq!(json(text).expect(text), Payload { text: "[]".to_owned(), names: Vec::new() });
        }
        // With `columns=`, the body is not looked at ; a function is called without one.
        let said = Payload::of_json("{".to_owned(), Some(&["a".to_owned()]), false).expect("read");
        assert_eq!((said.text.as_str(), said.names), ("{", vec!["a".to_owned()]));
        assert_eq!(Payload::of_json(String::new(), None, true).expect("read"), Payload::default());
    }
}
