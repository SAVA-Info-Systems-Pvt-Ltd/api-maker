//! Overrides of the `am` block by environment variables and command line arguments.
//!
//! A setting is addressed by its path with `am.` or `am__` in front and `.` or `__` between the levels :
//! `am__logs__enableLogs=false` and `--am.logs.enableLogs=false` both set `logs.enableLogs`. Text which starts with
//! `{` or `[` is read as JSON5, numeric text becomes a number, everything else stays text.
//!
//! The lookup rules are the ones existing `.env` files and start scripts were written against, kept exactly :
//! an argument wins over an environment variable, which wins over the value already in the block; an empty value
//! does not override anything; and `false` / `0` passed as an argument fall through the same way.

use std::collections::BTreeMap;

use am_value::js::number::{is_js_white_space, number_to_string, string_to_number};
use serde_json::{Map, Value};

use crate::Error;
use crate::args::{Args, number_value};

/// Environment variables by name : the `.env` file with the variables of the process on top.
pub type EnvMap = BTreeMap<String, String>;

/// Variables read without the `am` prefix : the installer writes them that way.
const BE_HOST_PORT: &str = "BE_HOST_PORT";
const LOG_FILE_PATH: &str = "logFilePath";
/// Every name read without the `am` prefix, each the path of its setting.
pub(crate) const BARE_NAMES: [&str; 2] = [BE_HOST_PORT, LOG_FILE_PATH];

/// Applies every override of the environment, then every override of the arguments, to the `am` block.
pub(crate) fn apply(am: &mut Value, env: &EnvMap, args: &Args) -> Result<(), Error> {
    let env_source = Source::Env(env);
    for name in env.keys() {
        set_value_in_am(am, name, &env_source, env)?;
    }
    let args_source = Source::Args(args);
    for name in args.names() {
        set_value_in_am(am, name, &args_source, env)?;
    }
    Ok(())
}

/// Where the names being applied come from. A lookup tries it first, then the environment, then the block.
enum Source<'a> {
    Env(&'a EnvMap),
    Args(&'a Args),
}

impl Source<'_> {
    /// The value under `name`, when it is "truthy" : non-empty text, `true`, a number other than zero.
    fn truthy(&self, name: &str) -> Option<Value> {
        match self {
            Self::Env(env) => truthy_env(env, name),
            Self::Args(args) => args.get(name).filter(|value| is_truthy(value)).cloned(),
        }
    }
}

fn truthy_env(env: &EnvMap, name: &str) -> Option<Value> {
    env.get(name).filter(|text| !text.is_empty()).map(|text| Value::String(text.clone()))
}

pub(crate) fn is_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|number| number != 0.0 && !number.is_nan()),
        Value::String(text) => !text.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

fn set_value_in_am(am: &mut Value, key: &str, source: &Source<'_>, env: &EnvMap) -> Result<(), Error> {
    if key.starts_with("am.") || key.starts_with("am__") {
        let path = key.replacen("am.", "", 1).replacen("am__", "", 1).replace("__", ".");
        let value = get_setting(am, source, env, key)?;
        set_path(am, &path, value);
        return Ok(());
    }

    match key {
        BE_HOST_PORT | LOG_FILE_PATH => {
            let value = get_setting(am, source, env, key)?;
            set_path(am, key, value);
        }
        _ => {}
    }
    Ok(())
}

/// The value of one setting : from the source, else from the environment, else the one already in the block.
fn get_setting(am: &Value, source: &Source<'_>, env: &EnvMap, name: &str) -> Result<Value, Error> {
    let name_with_dot = name.replace("__", ".");
    let name_with_underscores = name.replace('.', "__");
    let am_removed = name_with_dot.replacen("am.", "", 1);

    let spellings = [
        name_with_dot.clone(),
        name_with_dot.to_uppercase(),
        name_with_underscores.clone(),
        name_with_underscores.to_uppercase(),
    ];
    let value = spellings
        .iter()
        .find_map(|spelling| source.truthy(spelling))
        .or_else(|| spellings.iter().find_map(|spelling| truthy_env(env, spelling)))
        .or_else(|| get_path(am, &am_removed).filter(|value| is_truthy(value)).cloned())
        .or_else(|| get_path(am, &am_removed.to_uppercase()).filter(|value| is_truthy(value)).cloned());

    if am.as_object().is_none_or(Map::is_empty) {
        return Ok(Value::String(String::new()));
    }

    let text = match value {
        None => return Ok(Value::String(String::new())),
        Some(Value::String(text)) => text.trim_matches(is_js_white_space).to_owned(),
        Some(other) => return Ok(other),
    };

    if text.starts_with('[') || text.starts_with('{') {
        return json5::from_str::<Value>(&text)
            .map_err(|source| Error::InvalidSettingValue { name: name_with_underscores, message: source.to_string() });
    }

    // Numeric text becomes a number when it is written the way the number prints, so "007", "1e3" and ids stay text.
    let number = string_to_number(&text);
    if !number.is_nan()
        && number_to_string(number).chars().count() == text.chars().count()
        && let Some(value) = number_value(number)
    {
        return Ok(value);
    }
    Ok(Value::String(text))
}

/// The value at a dotted path, with array indexes as plain numbers : `redisInternal.nodes.0.port`.
pub(crate) fn get_path<'a>(root: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.').try_fold(root, |current, segment| match current {
        Value::Object(map) => map.get(segment),
        Value::Array(items) => items.get(array_index(segment)?),
        _ => None,
    })
}

/// The value at a dotted path, to change it in place.
pub(crate) fn get_path_mut<'a>(root: &'a mut Value, path: &str) -> Option<&'a mut Value> {
    path.split('.').try_fold(root, |current, segment| match current {
        Value::Object(map) => map.get_mut(segment),
        Value::Array(items) => items.get_mut(array_index(segment)?),
        _ => None,
    })
}

/// Sets the value at a dotted path, creating the objects (or arrays, before a numeric segment) on the way.
pub(crate) fn set_path(root: &mut Value, path: &str, value: Value) {
    let segments: Vec<&str> = path.split('.').collect();
    let mut current = root;
    for (position, segment) in segments.iter().enumerate() {
        let is_last = position + 1 == segments.len();
        let next_is_index = segments.get(position + 1).is_some_and(|next| array_index(next).is_some());

        if !matches!(current, Value::Object(_) | Value::Array(_)) {
            *current = Value::Object(Map::new());
        }
        let slot = match current {
            Value::Array(items) => {
                let Some(index) = array_index(segment) else { return };
                if items.len() <= index {
                    items.resize(index + 1, Value::Null);
                }
                &mut items[index]
            }
            Value::Object(map) => map.entry((*segment).to_owned()).or_insert(Value::Null),
            _ => return,
        };

        if is_last {
            *slot = value;
            return;
        }
        if !matches!(slot, Value::Object(_) | Value::Array(_)) {
            *slot = if next_is_index { Value::Array(Vec::new()) } else { Value::Object(Map::new()) };
        }
        current = slot;
    }
}

/// `0`, `1`, `25` ... : no sign, no leading zero.
fn array_index(segment: &str) -> Option<usize> {
    let is_index = segment == "0"
        || (!segment.starts_with('0') && !segment.is_empty() && segment.bytes().all(|b| b.is_ascii_digit()));
    if is_index { segment.parse().ok() } else { None }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn env(pairs: &[(&str, &str)]) -> EnvMap {
        pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
    }

    fn base() -> Value {
        json!({
            "port": 38246,
            "serverName": "server1",
            "logs": { "enableLogs": true, "maxLogsCount": 10000 },
            "redisInternal": { "nodes": [{ "port": 6379, "host": "127.0.0.1", "pass": "" }] },
            "uploadsFolder": "/opt/uploads",
        })
    }

    #[test]
    fn environment_variables_override_the_block() {
        let mut am = base();
        let env = env(&[
            ("am__port", "38256"),
            ("am__serverName", "server2"),
            ("am__logs__maxLogsCount", "5"),
            ("PATH", "/usr/bin"),
        ]);
        apply(&mut am, &env, &Args::default()).expect("overrides apply");
        assert_eq!(am["port"], json!(38256));
        assert_eq!(am["serverName"], json!("server2"));
        assert_eq!(am["logs"]["maxLogsCount"], json!(5));
        assert_eq!(am["logs"]["enableLogs"], json!(true));
        assert!(am.get("PATH").is_none());
    }

    #[test]
    fn arguments_win_over_the_environment_in_both_spellings() {
        let mut am = base();
        let env = env(&[("am__port", "38256")]);
        apply(&mut am, &env, &Args::parse(["--am.port=38266"])).expect("overrides apply");
        assert_eq!(am["port"], json!(38266));

        let mut am = base();
        apply(&mut am, &env, &Args::parse(["--am__port=38276"])).expect("overrides apply");
        assert_eq!(am["port"], json!(38276));
    }

    #[test]
    fn json5_text_becomes_a_value() {
        let mut am = base();
        let env = env(&[("am__redisInternal", r#"{"nodes": [{port:6380, host:"10.0.0.5", pass: ""}]}"#)]);
        apply(&mut am, &env, &Args::default()).expect("overrides apply");
        assert_eq!(am["redisInternal"], json!({ "nodes": [{ "port": 6380, "host": "10.0.0.5", "pass": "" }] }));
    }

    #[test]
    fn invalid_json5_is_an_error_naming_the_setting() {
        let mut am = base();
        let env = env(&[("am__redisInternal", "{nodes: [")]);
        let error = apply(&mut am, &env, &Args::default()).expect_err("invalid JSON5 must fail");
        assert!(error.to_string().contains("am__redisInternal"), "{error}");
    }

    #[test]
    fn an_empty_value_keeps_what_the_block_has() {
        let mut am = base();
        let env = env(&[("am__uploadsFolder", ""), ("am__serverName", "   ")]);
        apply(&mut am, &env, &Args::default()).expect("overrides apply");
        assert_eq!(am["uploadsFolder"], json!("/opt/uploads"));
        assert_eq!(am["serverName"], json!(""), "blank text is truthy, and trims to empty text");
    }

    #[test]
    fn only_text_written_like_the_number_becomes_a_number() {
        let mut am = base();
        let env = env(&[
            ("am__a", "007"),
            ("am__b", "1e3"),
            ("am__c", "1.50"),
            ("am__d", "-5"),
            ("am__e", "0.25"),
            ("am__f", "6I4CLryggyQiA9BgB5aE"),
            ("am__g", " 42 "),
        ]);
        apply(&mut am, &env, &Args::default()).expect("overrides apply");
        assert_eq!(am["a"], json!("007"));
        assert_eq!(am["b"], json!("1e3"));
        assert_eq!(am["c"], json!("1.50"));
        assert_eq!(am["d"], json!(-5));
        assert_eq!(am["e"], json!(0.25));
        assert_eq!(am["f"], json!("6I4CLryggyQiA9BgB5aE"));
        assert_eq!(am["g"], json!(42));
    }

    #[test]
    fn a_false_argument_falls_through_to_the_environment_then_the_block() {
        let mut am = base();
        apply(&mut am, &EnvMap::new(), &Args::parse(["--am.logs.enableLogs=false"])).expect("overrides apply");
        assert_eq!(am["logs"]["enableLogs"], json!(true), "the block's own value is what the lookup finds");

        let mut am = base();
        let env = env(&[("am__logs__enableLogs", "off")]);
        apply(&mut am, &env, &Args::parse(["--am.logs.enableLogs=false"])).expect("overrides apply");
        assert_eq!(am["logs"]["enableLogs"], json!("off"));
    }

    #[test]
    fn new_paths_are_created() {
        let mut am = base();
        apply(&mut am, &EnvMap::new(), &Args::parse(["--am.sandbox.imageName.sandboxNode=am/custom", "--am.list.1=x"]))
            .expect("overrides apply");
        assert_eq!(am["sandbox"]["imageName"]["sandboxNode"], json!("am/custom"));
        assert_eq!(am["list"], json!([null, "x"]));
    }

    #[test]
    fn an_array_item_is_addressed_by_its_index() {
        let mut am = base();
        apply(&mut am, &EnvMap::new(), &Args::parse(["--am.redisInternal.nodes.0.port=6380"]))
            .expect("overrides apply");
        assert_eq!(am["redisInternal"]["nodes"][0], json!({ "port": 6380, "host": "127.0.0.1", "pass": "" }));
    }

    #[test]
    fn unprefixed_variables() {
        let mut am = base();
        let env = env(&[
            ("cpuCount", "4"),
            ("BE_WS_HOST_PORT", "wss://example.com"),
            ("BE_HOST_PORT", "https://example.com"),
            ("logFilePath", "/var/log/am.txt"),
        ]);
        apply(&mut am, &env, &Args::default()).expect("overrides apply");
        // What is not used any more is not read.
        assert_eq!(am.get("cpuCount"), None);
        assert_eq!(am.get("BE_WS_HOST_PORT"), None);
        assert_eq!(am["BE_HOST_PORT"], json!("https://example.com"));
        assert_eq!(am["logFilePath"], json!("/var/log/am.txt"));
    }

    #[test]
    fn an_empty_block_takes_no_value() {
        let mut am = json!({});
        apply(&mut am, &env(&[("am__port", "38256")]), &Args::default()).expect("overrides apply");
        assert_eq!(am["port"], json!(""));
    }

    #[test]
    fn paths() {
        let am = base();
        assert_eq!(get_path(&am, "redisInternal.nodes.0.host"), Some(&json!("127.0.0.1")));
        assert_eq!(get_path(&am, "redisInternal.nodes.1"), None);
        assert_eq!(get_path(&am, "port.x"), None);
        assert_eq!(array_index("0"), Some(0));
        assert_eq!(array_index("12"), Some(12));
        assert_eq!(array_index("01"), None);
        assert_eq!(array_index("-1"), None);
        assert_eq!(array_index(""), None);
    }
}
