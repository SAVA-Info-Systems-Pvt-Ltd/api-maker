//! YAML read the way `yaml` (2.8) reads it for API Maker (`YAML.parse`, the core schema of YAML 1.2) : the values of
//! JavaScript a text of one document is, as BSON.
//!
//! The text is cut into events by a parser of YAML 1.2; what the events are is decided here as `yaml` decides it :
//! a plain scalar is `null`, a boolean, a number or a text by the tests of the core schema, a quoted or block scalar
//! is a text, a key is the text `String(key)` makes of its value (`null` is `''`), two equal keys in a map are an
//! error (`Map keys must be unique`), an alias is a copy of its anchor, `<<` is a key like any other. More than one
//! document is an error. An empty text, or one of comments only, is `null`. A document which names YAML 1.1
//! (`%YAML 1.1`) is read with the core schema all the same, where `yaml` would switch to the schema of YAML 1.1.

use std::collections::HashMap;

use bson::{Bson, Document};
use saphyr_parser::{Event, Parser, ScalarStyle, Tag};

use crate::js::number::number_to_string;
use crate::json::array_index;

/// The value of the one document of a text.
///
/// # Errors
///
/// What `yaml` throws for it : text which is no YAML, a key twice in a map, an alias of no anchor, several
/// documents.
pub fn parse(text: &str) -> Result<Bson, String> {
    let mut reader = Reader { parser: Parser::new_from_str(text), anchors: HashMap::new(), depth: 0 };
    let mut documents = 0;
    let mut value = Bson::Null;
    loop {
        match reader.next()? {
            Event::StreamStart | Event::DocumentEnd | Event::Nothing => {}
            Event::StreamEnd => break,
            Event::DocumentStart(_) => {
                documents += 1;
                if documents > 1 {
                    return Err("Source contains multiple documents; please use YAML.parseAllDocuments()".to_owned());
                }
                let first = reader.next()?;
                if matches!(first, Event::DocumentEnd) {
                    value = Bson::Null;
                } else {
                    value = reader.node(first)?;
                }
            }
            _ => return Err("Unexpected event at the top of the document".to_owned()),
        }
    }
    Ok(value)
}

/// `YamlUtils.getJSON` : the value of a text, `{}` when it is no YAML.
#[must_use]
pub fn parse_or_empty(text: &str) -> Bson {
    parse(text).unwrap_or_else(|_| Bson::Document(Document::new()))
}

/// How deep collections may nest before the text is refused (a stack of the reader, not a rule of `yaml`).
const MAX_DEPTH: usize = 1000;

struct Reader<'a> {
    parser: Parser<'a, saphyr_parser::StrInput<'a>>,
    anchors: HashMap<usize, Bson>,
    depth: usize,
}

impl<'a> Reader<'a> {
    fn next(&mut self) -> Result<Event<'a>, String> {
        match self.parser.next_event() {
            Some(Ok((event, _))) => Ok(event),
            Some(Err(error)) => Err(error.to_string()),
            None => Ok(Event::StreamEnd),
        }
    }

    /// The value of the node an event starts. The collections it holds are kept on a list of their own, not on the
    /// stack of the thread : a frame of each level of a build which is not optimised (LLVM) took more than the 2 MiB
    /// of a thread has for [`MAX_DEPTH`] of them.
    fn node(&mut self, first: Event<'a>) -> Result<Bson, String> {
        let mut open: Vec<Open> = Vec::new();
        let mut event = first;
        loop {
            let value = match event {
                Event::SequenceEnd if matches!(open.last(), Some(Open::Sequence { .. })) => {
                    let Some(Open::Sequence { anchor, items }) = open.pop() else {
                        return Err("Unexpected event in a node".to_owned());
                    };
                    self.depth -= 1;
                    let value = Bson::Array(items);
                    self.keep(anchor, &value);
                    value
                }
                Event::MappingEnd if matches!(open.last(), Some(Open::Mapping { key: None, .. })) => {
                    let Some(Open::Mapping { anchor, pairs, .. }) = open.pop() else {
                        return Err("Unexpected event in a node".to_owned());
                    };
                    self.depth -= 1;
                    let value = Bson::Document(object_of(pairs));
                    self.keep(anchor, &value);
                    value
                }
                Event::Scalar(text, style, anchor, tag) => {
                    let value = scalar(&text, style, tag.as_deref())?;
                    self.keep(anchor, &value);
                    value
                }
                Event::Alias(anchor) => {
                    self.anchors.get(&anchor).cloned().ok_or_else(|| "Aliased anchor not found".to_owned())?
                }
                Event::SequenceStart(anchor, _) => {
                    self.deeper()?;
                    open.push(Open::Sequence { anchor, items: Vec::new() });
                    event = self.next()?;
                    continue;
                }
                Event::MappingStart(anchor, _) => {
                    self.deeper()?;
                    open.push(Open::Mapping {
                        anchor,
                        pairs: Vec::new(),
                        keys_seen: std::collections::HashSet::new(),
                        key: None,
                    });
                    event = self.next()?;
                    continue;
                }
                _ => return Err("Unexpected event in a node".to_owned()),
            };
            match open.last_mut() {
                None => return Ok(value),
                Some(Open::Sequence { items, .. }) => items.push(value),
                Some(Open::Mapping { pairs, keys_seen, key, .. }) => match key.take() {
                    None => *key = Some(value),
                    Some(key) => {
                        // `uniqueKeys` : the same value twice (a scalar compared by what it is).
                        let repeated = match ScalarKey::of(&key) {
                            Some(identity) => !keys_seen.insert(identity),
                            None => is_scalar(&key) && pairs.iter().any(|(seen, _)| seen == &key),
                        };
                        if repeated {
                            return Err("Map keys must be unique".to_owned());
                        }
                        pairs.push((key, value));
                    }
                },
            }
            event = self.next()?;
        }
    }

    fn deeper(&mut self) -> Result<(), String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err("The document nests too deep".to_owned());
        }
        Ok(())
    }

    fn keep(&mut self, anchor: usize, value: &Bson) {
        if anchor > 0 {
            self.anchors.insert(anchor, value.clone());
        }
    }
}

/// A collection [`Reader::node`] is inside of, with what it holds so far.
enum Open {
    Sequence {
        anchor: usize,
        items: Vec<Bson>,
    },
    /// `key` : the key whose value comes next.
    Mapping {
        anchor: usize,
        pairs: Vec<(Bson, Bson)>,
        keys_seen: std::collections::HashSet<ScalarKey>,
        key: Option<Bson>,
    },
}

fn is_scalar(value: &Bson) -> bool {
    !matches!(value, Bson::Document(_) | Bson::Array(_))
}

/// A scalar key of a map as what it is, for a set : two keys are the same when [`Bson`] says they are equal. `None`
/// for a key no set can hold : what is no scalar, and `NaN`, which equals nothing.
#[derive(Debug, PartialEq, Eq, Hash)]
enum ScalarKey {
    Null,
    Undefined,
    Boolean(bool),
    Int32(i32),
    Int64(i64),
    /// The bits of the number, `-0` as `0` (they are equal).
    Double(u64),
    String(String),
}

impl ScalarKey {
    fn of(value: &Bson) -> Option<Self> {
        Some(match value {
            Bson::Null => Self::Null,
            Bson::Undefined => Self::Undefined,
            Bson::Boolean(flag) => Self::Boolean(*flag),
            Bson::Int32(number) => Self::Int32(*number),
            Bson::Int64(number) => Self::Int64(*number),
            Bson::Double(number) if number.is_nan() => return None,
            Bson::Double(number) => Self::Double(if *number == 0.0 { 0 } else { number.to_bits() }),
            Bson::String(text) => Self::String(text.clone()),
            _ => return None,
        })
    }
}

/// The object of the pairs of a map (`addPairToJSMap`) : keys as texts, the keys which are positions of an array
/// first in their order, as an object of JavaScript lists its keys. A key set twice keeps its first place.
fn object_of(pairs: Vec<(Bson, Bson)>) -> Document {
    let mut object = Document::new();
    for (key, value) in pairs {
        object.insert(key_text(&key), value);
    }
    if object.keys().any(|key| array_index(key).is_some()) {
        let (mut indexed, others): (Vec<_>, Vec<_>) =
            object.into_iter().partition(|(key, _)| array_index(key).is_some());
        indexed.sort_by_key(|(key, _)| array_index(key));
        return indexed.into_iter().chain(others).collect();
    }
    object
}

/// `stringifyKey` : `null` is `''`, a scalar is `String(value)`, a collection its JSON.
fn key_text(key: &Bson) -> String {
    match key {
        Bson::Null => String::new(),
        Bson::String(text) => text.clone(),
        Bson::Boolean(flag) => flag.to_string(),
        Bson::Int32(number) => number.to_string(),
        Bson::Double(number) => number_to_string(*number),
        other => flow(other),
    }
}

/// A collection as a key : the flow text `yaml` prints of it (`[ 1, 2 ]`, `{ a: 1 }`).
fn flow(value: &Bson) -> String {
    match value {
        Bson::Array(items) if items.is_empty() => "[]".to_owned(),
        Bson::Array(items) => format!("[ {} ]", items.iter().map(flow).collect::<Vec<_>>().join(", ")),
        Bson::Document(object) if object.is_empty() => "{}".to_owned(),
        Bson::Document(object) => {
            format!(
                "{{ {} }}",
                object.iter().map(|(key, value)| format!("{key}: {}", flow(value))).collect::<Vec<_>>().join(", ")
            )
        }
        Bson::Null => "null".to_owned(),
        other => key_text(other),
    }
}

/// The value of a scalar : a text when quoted or a block, else the first test of the core schema which matches
/// (`null`, booleans, octal, decimal and hexadecimal integers, special floats, floats). A tag of the core schema
/// is taken when its test matches the text (`findScalarTagByName`) : `!!int 7` is 7 but `!!float 3` and `!!bool yes`
/// are texts, as every other tag.
fn scalar(text: &str, style: ScalarStyle, tag: Option<&Tag>) -> Result<Bson, String> {
    if let Some(tag) = tag {
        let resolved = if tag.is_yaml_core_schema() {
            match tag.suffix.as_str() {
                "null" => resolve_null(text),
                "bool" => resolve_bool(text),
                "int" => resolve_int(text),
                "float" => resolve_float(text),
                _ => None,
            }
        } else {
            None
        };
        return Ok(resolved.unwrap_or_else(|| Bson::String(text.to_owned())));
    }
    if !matches!(style, ScalarStyle::Plain) {
        return Ok(Bson::String(text.to_owned()));
    }
    Ok(resolve_plain(text))
}

fn resolve_null(text: &str) -> Option<Bson> {
    matches!(text, "" | "~" | "null" | "Null" | "NULL").then_some(Bson::Null)
}

fn resolve_bool(text: &str) -> Option<Bson> {
    match text {
        "true" | "True" | "TRUE" => Some(Bson::Boolean(true)),
        "false" | "False" | "FALSE" => Some(Bson::Boolean(false)),
        _ => None,
    }
}

/// The tests of the core schema, in the order `yaml` tries them.
fn resolve_plain(text: &str) -> Bson {
    resolve_null(text)
        .or_else(|| resolve_bool(text))
        .or_else(|| resolve_int(text))
        .or_else(|| resolve_float(text))
        .unwrap_or_else(|| Bson::String(text.to_owned()))
}

/// `0o17`, `-12`, `0x1F` : the number `parseInt` makes of them.
fn resolve_int(text: &str) -> Option<Bson> {
    if let Some(digits) = text.strip_prefix("0o")
        && !digits.is_empty()
        && digits.bytes().all(|byte| (b'0'..=b'7').contains(&byte))
    {
        return Some(number(radix(digits, 8)));
    }
    let unsigned = text.strip_prefix(['-', '+']).unwrap_or(text);
    if !unsigned.is_empty() && unsigned.bytes().all(|byte| byte.is_ascii_digit()) {
        let magnitude = unsigned.parse::<f64>().unwrap_or(f64::NAN);
        return Some(number(if text.starts_with('-') { -magnitude } else { magnitude }));
    }
    if let Some(digits) = text.strip_prefix("0x")
        && !digits.is_empty()
        && digits.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Some(number(radix(digits, 16)));
    }
    None
}

/// `.inf`, `-.Inf`, `.nan`, `1e3`, `.5`, `2.` : the number `parseFloat` makes of them (`floatNaN`, `floatExp`,
/// `float` of the core schema).
fn resolve_float(text: &str) -> Option<Bson> {
    let unsigned = text.strip_prefix(['-', '+']).unwrap_or(text);
    if matches!(unsigned, ".inf" | ".Inf" | ".INF") {
        return Some(Bson::Double(if text.starts_with('-') { f64::NEG_INFINITY } else { f64::INFINITY }));
    }
    if matches!(text, ".nan" | ".NaN" | ".NAN") {
        return Some(Bson::Double(f64::NAN));
    }
    let all_digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    let (mantissa, exponent) = match unsigned.find(['e', 'E']) {
        Some(at) => (&unsigned[..at], Some(&unsigned[at + 1..])),
        None => (unsigned, None),
    };
    let mantissa_ok = match mantissa.split_once('.') {
        Some(("", fraction)) => !fraction.is_empty() && all_digits(fraction),
        Some((whole, fraction)) => all_digits(whole) && all_digits(fraction),
        // Digits without a dot are a float only with an exponent : alone they are an integer.
        None => exponent.is_some() && !mantissa.is_empty() && all_digits(mantissa),
    };
    let exponent_ok = exponent.is_none_or(|exponent| {
        let digits = exponent.strip_prefix(['-', '+']).unwrap_or(exponent);
        !digits.is_empty() && all_digits(digits)
    });
    if !mantissa_ok || !exponent_ok {
        return None;
    }
    Some(number(text.parse::<f64>().unwrap_or(f64::NAN)))
}

/// `parseInt(digits, radix)` of digits of the radix.
fn radix(digits: &str, base: u32) -> f64 {
    digits.chars().fold(0.0, |total, digit| total * f64::from(base) + f64::from(digit.to_digit(base).unwrap_or(0)))
}

/// The number JavaScript hands to the driver : an integer of 32 bits when it is one, a double otherwise.
fn number(value: f64) -> Bson {
    let is_negative_zero = value == 0.0 && value.is_sign_negative();
    if !is_negative_zero && value.fract() == 0.0 && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&value) {
        #[expect(clippy::cast_possible_truncation, reason = "a whole number within the range of the type")]
        return Bson::Int32(value as i32);
    }
    Bson::Double(value)
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    #[test]
    fn scalars_are_what_the_core_schema_makes_of_them() {
        let value = parse(
            "a: 1\nb: -2\nc: 0x1F\nd: 0o17\ne: 1.5\nf: 1e3\ng: .5\nh: true\ni: False\nj: ~\nk:\nl: '5'\nm: \"x\"\nn: yes\no: 1_000\np: .inf\nq: 2.\nr: +7\n",
        )
        .expect("YAML");
        assert_eq!(
            value,
            bson!({
                "a": 1, "b": -2, "c": 31, "d": 15, "e": 1.5, "f": 1000, "g": 0.5, "h": true, "i": false, "j": null,
                "k": null, "l": "5", "m": "x", "n": "yes", "o": "1_000", "p": f64::INFINITY, "q": 2, "r": 7
            })
        );
    }

    #[test]
    fn keys_are_texts_and_positions_come_first() {
        let value = parse("b: 1\n2: x\n1: y\n~: z\ntrue: t\n").expect("YAML");
        let keys: Vec<&String> = value.as_document().expect("an object").keys().collect();
        assert_eq!(keys, ["1", "2", "b", "", "true"]);
    }

    #[test]
    fn what_yaml_refuses_is_refused() {
        assert!(parse("a: 1\na: 2\n").is_err());
        assert!(parse("a: 1\n---\nb: 2\n").is_err());
        assert!(parse("a: [1\n").is_err());
        assert_eq!(parse_or_empty("a: 1\na: 2\n"), bson!({}));
        assert_eq!(parse("").expect("YAML"), Bson::Null);
        assert_eq!(parse("# only a comment\n").expect("YAML"), Bson::Null);
    }

    #[test]
    fn blocks_anchors_and_lists() {
        let value =
            parse("a: &x\n  - 1\n  - two\nb: *x\nc: |\n  line 1\n  line 2\nd: >-\n  folded\n  text\n").expect("YAML");
        assert_eq!(value, bson!({ "a": [1, "two"], "b": [1, "two"], "c": "line 1\nline 2\n", "d": "folded text" }));
    }

    #[test]
    fn what_the_writer_writes_is_read_back() {
        let original = bson!({ "name": "x: y", "list": [1, "2", null, { "a": [] }], "empty": {}, "text": "line\nnext", "n": 1.25 });
        let written = crate::yaml::write(&original).expect("YAML");
        assert_eq!(parse(&written).expect("YAML"), original);
    }
}
