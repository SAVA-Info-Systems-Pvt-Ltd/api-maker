//! Command line arguments : `--am.port=38246`, `--am__port=38246`, `--default`.

use std::collections::BTreeMap;

use am_value::js::number::string_to_number;
use serde_json::Value;

/// The arguments of the process by name, each converted to the value it reads as.
///
/// `--name=value` gives `true`, `false` and `null` for those words (in any case), a number for numeric text, and the
/// text itself otherwise. A bare `--name` is `true`. Leading dashes are not part of the name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Args(BTreeMap<String, Value>);

impl Args {
    /// Parses the arguments which follow the program name.
    ///
    /// A value is everything after the first `=`, so values with `=` in them (connection strings) are taken as they
    /// are.
    pub fn parse<I, S>(arguments: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut parsed = BTreeMap::new();
        for argument in arguments {
            let argument = argument.as_ref();
            let (name, value) = match argument.split_once('=') {
                Some((name, value)) => (name, convert_value(value)),
                None => (argument, Value::Bool(true)),
            };
            parsed.insert(name.trim_start_matches('-').to_owned(), value);
        }
        Self(parsed)
    }

    /// The value of an argument, when it was passed.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.0.get(name)
    }

    /// The text of an argument : its string, or the number printed. `None` for flags, `null` and missing arguments.
    #[must_use]
    pub fn get_string(&self, name: &str) -> Option<String> {
        match self.0.get(name)? {
            Value::String(text) => Some(text.clone()),
            Value::Number(number) => Some(number.to_string()),
            _ => None,
        }
    }

    /// Names of the arguments, sorted.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    /// `true` when no argument was passed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

fn convert_value(text: &str) -> Value {
    let trimmed = text.trim();
    if trimmed.eq_ignore_ascii_case("true") {
        return Value::Bool(true);
    }
    if trimmed.eq_ignore_ascii_case("false") {
        return Value::Bool(false);
    }
    if trimmed.eq_ignore_ascii_case("null") {
        return Value::Null;
    }
    let number = string_to_number(text);
    if number.is_nan() {
        return Value::String(text.to_owned());
    }
    number_value(number).unwrap_or_else(|| Value::String(text.to_owned()))
}

/// A float as a JSON number : an integer when it is one (ports, counts), `None` for the infinities.
pub(crate) fn number_value(number: f64) -> Option<Value> {
    const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;
    if number.fract() == 0.0 && number.abs() <= MAX_SAFE_INTEGER {
        #[expect(clippy::cast_possible_truncation, reason = "an integer within the 53 bits a float holds exactly")]
        return Some(Value::from(number as i64));
    }
    serde_json::Number::from_f64(number).map(Value::Number)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn values_are_converted() {
        let args = Args::parse([
            "--am.port=38246",
            "--am__bodyLimit=38245",
            "--flag",
            "--yes=TRUE",
            "--no=False",
            "--nothing=null",
            "--name=server1",
            "--ratio=0.25",
            "--ACCESS_TOKEN=abcd_6666666666",
        ]);
        assert_eq!(args.get("am.port"), Some(&json!(38246)));
        assert_eq!(args.get("am__bodyLimit"), Some(&json!(38245)));
        assert_eq!(args.get("flag"), Some(&json!(true)));
        assert_eq!(args.get("yes"), Some(&json!(true)));
        assert_eq!(args.get("no"), Some(&json!(false)));
        assert_eq!(args.get("nothing"), Some(&Value::Null));
        assert_eq!(args.get("name"), Some(&json!("server1")));
        assert_eq!(args.get("ratio"), Some(&json!(0.25)));
        assert_eq!(args.get("ACCESS_TOKEN"), Some(&json!("abcd_6666666666")));
        assert_eq!(args.get("missing"), None);
    }

    #[test]
    fn an_empty_value_is_zero_like_number_of_empty_text() {
        assert_eq!(Args::parse(["--am.port="]).get("am.port"), Some(&json!(0)));
    }

    #[test]
    fn a_value_keeps_its_own_equal_signs() {
        let args = Args::parse(["--am.mongo_db_connection=mongodb://u:p@127.0.0.1/db?authSource=admin&replicaSet=rs0"]);
        assert_eq!(
            args.get_string("am.mongo_db_connection").as_deref(),
            Some("mongodb://u:p@127.0.0.1/db?authSource=admin&replicaSet=rs0")
        );
    }

    #[test]
    fn text_is_kept_untrimmed_and_the_last_one_wins() {
        let args = Args::parse(["-name= a b ", "--name= c "]);
        assert_eq!(args.get("name"), Some(&json!(" c ")));
    }

    #[test]
    fn get_string_reads_text_and_numbers_only() {
        let args = Args::parse(["--envPath=/etc/am/.env", "--am.port=38246", "--flag"]);
        assert_eq!(args.get_string("envPath").as_deref(), Some("/etc/am/.env"));
        assert_eq!(args.get_string("am.port").as_deref(), Some("38246"));
        assert_eq!(args.get_string("flag"), None);
        assert_eq!(args.names().collect::<Vec<_>>(), ["am.port", "envPath", "flag"]);
    }
}
