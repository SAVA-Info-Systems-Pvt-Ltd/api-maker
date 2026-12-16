//! What reads the words of a caller answers every one of them : texts made by chance, and good ones broken by
//! chance, never make a reader of this crate panic, and values nested as deep as a reader takes them are written
//! on the stack of a worker of the server.

#![expect(clippy::expect_used, reason = "tests state what they expect")]

mod common {
    pub mod chance;
}

use am_value::js::{date, locale, number, value};
use am_value::{base64, json, json5, moment, xml, yaml, yaml_parse};
use bson::{Bson, Document, doc};
use common::chance::{Chance, never_panics};

/// What JSON and JSON5 are written with, and what breaks them.
const JSON_PIECES: [&str; 44] = [
    "{",
    "}",
    "[",
    "]",
    ",",
    ":",
    "\"",
    "'",
    "\\",
    "\\u",
    "\\ud83d",
    "\\x",
    "/",
    "//",
    "/*",
    "*/",
    "\n",
    " ",
    "\t",
    "0",
    "1",
    "9",
    "-",
    "+",
    ".",
    "e",
    "E",
    "0x",
    "true",
    "false",
    "null",
    "undefined",
    "NaN",
    "Infinity",
    "a",
    "$or",
    "__proto__",
    "constructor",
    "1e999",
    "-0",
    "00",
    "\"a\"",
    "'b'",
    "é",
];

/// Texts of JSON as callers send them.
const GOOD_JSON: [&str; 6] = [
    r#"{"find":{"name":"a","$or":[{"age":{"$gt":18}},{"tags":["x","y"]}]},"sort":{"name":1},"limit":10}"#,
    r#"[1,2.5,-3e10,true,false,null,"text \" \\ \u00e9 \ud83d\ude00",{"a":[]},[[[]]]]"#,
    r#"{"0":"zero","10":"ten","2":"two","b":{"__v":1},"a":"\n\t"}"#,
    r#""just a text""#,
    "-0.000001e-7",
    r#"{ "a" : [ 1 , { "b" : null } ] , "c" : "\/" }"#,
];

/// Texts of JSON5 as query strings carry them.
const GOOD_JSON5: [&str; 5] = [
    "{name:'x', $or:[{a:1},], n: .5, h: 0x10, /* c */ s: \"q\", // d\n t: +Infinity}",
    "[1, 2.0, 3000000000, -.5e-3, 'a\\\nb', NaN]",
    "{'quoted key': {nested: [true, false, null]}, unquoted_1: \"\\u00e9\\x41\"}",
    "first_name,pin_code",
    "{_id: {$in: ['a', 'b']}, at: {$gte: '2026-01-01T00:00:00.000Z'}}",
];

#[test]
fn json_is_read_or_refused() {
    never_panics(
        "json::parse of a text made by chance",
        1,
        4000,
        |chance| chance.text(&JSON_PIECES, 40),
        |text| {
            let _ = json::parse(text);
            let _ = json::parse_with(text, json::ParseOptions { forbid_prototype_keys: true });
            let _ = json::message_like_node(text);
        },
    );
    never_panics(
        "json::parse of a text which was JSON",
        2,
        4000,
        |chance| {
            let good = *chance.pick(&GOOD_JSON);
            chance.broken(good, &JSON_PIECES)
        },
        |text| {
            let _ = json::parse(text);
            let _ = json::message_like_node(text);
        },
    );
}

#[test]
fn json5_is_read_or_refused() {
    never_panics(
        "json5::parse of a text made by chance",
        3,
        4000,
        |chance| chance.text(&JSON_PIECES, 40),
        |text| drop(json5::parse(text)),
    );
    never_panics(
        "json5::parse of a text which was JSON5",
        4,
        4000,
        |chance| {
            let good = *chance.pick(&GOOD_JSON5);
            chance.broken(good, &JSON_PIECES)
        },
        |text| drop(json5::parse(text)),
    );
    // What is read is a value which can be written.
    never_panics(
        "json5::parse, then written",
        5,
        500,
        |chance| {
            let good = *chance.pick(&GOOD_JSON5);
            chance.broken(good, &JSON_PIECES)
        },
        |text| {
            if let Ok(read) = json5::parse(text) {
                let _ = json::to_string(&read);
            }
        },
    );
}

/// What YAML is written with.
const YAML_PIECES: [&str; 40] = [
    "a",
    "b:",
    "- ",
    ": ",
    "\n",
    "\n  ",
    "\n    ",
    "\t",
    "#",
    "|",
    ">",
    "|-",
    ">+",
    "&x",
    "*x",
    "<<",
    "!!str",
    "!tag",
    "?",
    "---",
    "...",
    "[",
    "]",
    "{",
    "}",
    ",",
    "\"",
    "'",
    "\\",
    "\\u0041",
    "~",
    "null",
    "true",
    "0x1f",
    "0o17",
    "1e3",
    ".inf",
    ".nan",
    "2026-01-02",
    "é",
];

const GOOD_YAML: [&str; 4] = [
    "name: orders\nlist:\n  - a\n  - b: 1\n    c: [1, 2, {d: e}]\ntext: |\n  several\n  lines\nanchor: &a {x: 1}\nagain: *a\n",
    "- 1\n- 2.5\n- \"quoted: text\"\n- 'single ''quoted'''\n- ~\n- !!str 5\n",
    "? complex key\n: value\nfolded: >-\n  a\n  b\n",
    "---\na: 1\n...\n",
];

#[test]
fn yaml_is_read_or_refused() {
    never_panics(
        "yaml_parse::parse of a text made by chance",
        6,
        3000,
        |chance| chance.text(&YAML_PIECES, 40),
        |text| {
            let _ = yaml_parse::parse(text);
            let _ = yaml_parse::parse_or_empty(text);
        },
    );
    never_panics(
        "yaml_parse::parse of a text which was YAML",
        7,
        3000,
        |chance| {
            let good = *chance.pick(&GOOD_YAML);
            chance.broken(good, &YAML_PIECES)
        },
        |text| drop(yaml_parse::parse(text)),
    );
    // Anchors which name each other, and themselves.
    for text in ["a: &a [*a]", "&a [*a, *a, *a]", "a: &x {b: *x}", "*nothing", "a: &a\n  b: &b\n    c: *a\n"] {
        let _ = yaml_parse::parse(text);
    }
}

/// What dates and numbers are written with.
const DATE_PIECES: [&str; 44] = [
    "2026",
    "-",
    "01",
    "02",
    "13",
    "32",
    "T",
    "t",
    " ",
    ":",
    "59",
    "60",
    "24",
    ".",
    "000",
    "123456789",
    "Z",
    "z",
    "+",
    "05:30",
    "0530",
    "+14:00",
    "-99",
    "GMT",
    "UTC",
    "Mon",
    "Jan",
    "January",
    "1",
    "0",
    "9999",
    "275760",
    "-271821",
    "/",
    ",",
    "(",
    ")",
    "PM",
    "am",
    "e",
    "é",
    "١",
    "999999999999999999999",
    "\u{0}",
];

#[test]
fn dates_and_numbers_are_read_or_refused() {
    never_panics(
        "date::parse and moment::parse_iso",
        8,
        6000,
        |chance| chance.text(&DATE_PIECES, 16),
        |text| {
            let _ = date::parse(text);
            let _ = moment::parse_iso(&Bson::String(text.clone()));
            let _ = number::string_to_number(text);
            let _ = value::to_number(&Bson::String(text.clone()));
        },
    );
    never_panics(
        "a date which was one",
        9,
        4000,
        |chance| {
            let good = *chance.pick(&[
                "2026-01-02T03:04:05.678Z",
                "2026-01-02",
                "2026-01-02T03:04:05+05:30",
                "Fri Jan 02 2026 03:04:05 GMT+0530 (India Standard Time)",
                "01/02/2026",
                "+275760-09-13T00:00:00.000Z",
            ]);
            chance.broken(good, &DATE_PIECES)
        },
        |text| {
            let _ = date::parse(text);
            let _ = moment::parse_iso(&Bson::String(text.clone()));
        },
    );
    // Every moment a number can name, and every zone a setting can.
    let moments = [
        i64::MIN,
        i64::MIN + 1,
        -8_640_000_000_000_001,
        -8_640_000_000_000_000,
        -62_198_755_200_000,
        -1,
        0,
        1,
        951_782_400_000,
        8_640_000_000_000_000,
        8_640_000_000_000_001,
        i64::MAX - 1,
        i64::MAX,
    ];
    for millis in moments {
        let _ = date::iso_string(millis);
        let _ = date::to_string(millis);
        let _ = date::utc_to_local(millis);
        let _ = date::local_to_utc(millis);
        let mut out = Vec::new();
        let _ = date::write_iso_string(&mut out, millis);
        json::write_date(&mut out, millis);
        for zone in
            ["", "UTC", "Asia/Kolkata", "America/New_York", "Pacific/Apia", "Nowhere/Nothing", "utc+99", "\u{0}", "é"]
        {
            let _ = date::to_string_of_zone(millis, zone);
            let _ = date::to_string_in(millis, millis, zone);
        }
    }
    for (year, month, day) in [
        (i64::MIN, i64::MIN, i64::MIN),
        (i64::MAX, i64::MAX, i64::MAX),
        (0, -1, 0),
        (2026, 13, 400),
        (-271_821, 3, 20),
        (275_760, 8, 13),
    ] {
        let _ = date::date_of_parts(year, month, day);
    }
    // Every number, as a text and with digits after the point.
    for number in [
        0.0,
        -0.0,
        1.0,
        -1.5,
        0.1 + 0.2,
        1e21,
        1e-7,
        123_456_789.125,
        f64::MIN_POSITIVE,
        f64::MAX,
        f64::MIN,
        f64::EPSILON,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        5e-324,
    ] {
        let _ = number::number_to_string(number);
        for digits in [0, 1, 2, 20, 100] {
            let _ = number::to_fixed(number, digits);
        }
        let mut out = Vec::new();
        json::write_f64(&mut out, number);
    }
}

#[test]
fn texts_are_compared_and_decoded() {
    let pieces = [
        "a", "B", "é", "ß", "10", "9", "007", " ", "-", "_", ".", "😀", "\u{301}", "\u{0}", "z", "Z", "ä", "1e5", "0x",
        "٣",
    ];
    never_panics(
        "locale::compare",
        10,
        4000,
        |chance| (chance.text(&pieces, 12), chance.text(&pieces, 12), chance.once_in(2)),
        |(left, right, numeric)| {
            let _ = locale::compare(left, right, *numeric);
        },
    );
    let pieces = ["A", "b", "9", "+", "/", "-", "_", "=", "==", " ", "\n", "é", "😀", "\u{0}", "AAAA", "//8="];
    never_panics(
        "base64::decode_like_node",
        11,
        4000,
        |chance| chance.text(&pieces, 24),
        |text| {
            let _ = base64::decode_like_node(text);
        },
    );
    never_panics(
        "base64::encode",
        12,
        500,
        |chance| chance.bytes(64),
        |bytes| {
            assert_eq!(base64::decode_like_node(&base64::encode(bytes)), *bytes);
        },
    );
    let pieces =
        ["a", ".", "..", "[", "]", "0", "-1", "$", "é", " ", "", "__proto__", "length", "99999999999999999999"];
    never_panics(
        "paths into a value",
        13,
        3000,
        |chance| chance.text(&pieces, 10),
        |path| {
            let found = doc! { "a": { "b": [1, { "c": null }] }, "0": "zero", "": "nothing" };
            let _ = value::get_in(&found, path);
            let _ = value::get_path(&Bson::Document(found), path);
            let _ = value::path_steps(path).count();
            let _ = json::array_index(path);
        },
    );
    never_panics(
        "regular expressions of a caller",
        14,
        2000,
        |chance| {
            (
                chance.text(
                    &[
                        "a", "(", ")", "[", "]", "*", "+", "?", "\\", "|", "{", "}", "^", "$", ".", "é", "1,2", "(?=",
                        "(?<n>", "\\k<n>", "\\u{", "\\p{L}",
                    ],
                    14,
                ),
                chance.text(&["g", "i", "m", "s", "u", "y", "x", "é"], 4),
            )
        },
        |(pattern, flags)| {
            let _ = value::regex(pattern, flags);
            let _ = value::js_regex(pattern, flags);
        },
    );
}

/// A value of any kind, `depth` deep at most.
fn any_value(chance: &mut Chance, depth: usize) -> Bson {
    let texts = [
        "",
        "a",
        "é😀",
        "\u{0}\n\t\"\\",
        "</tag>&amp;",
        "- a: b",
        "2026-01-02T03:04:05.678Z",
        "__proto__",
        "0",
        "-1",
        "true",
        " ",
        "]]>",
        "\u{d7ff}\u{feff}",
    ];
    match chance.below(if depth == 0 { 14 } else { 17 }) {
        0 => Bson::Null,
        1 => Bson::Undefined,
        2 => Bson::Boolean(chance.once_in(2)),
        3 => Bson::Int32(*chance.pick(&[0, 1, -1, i32::MIN, i32::MAX])),
        4 => Bson::Int64(*chance.pick(&[0, 1, -1, i64::MIN, i64::MAX, 9_007_199_254_740_993])),
        5 => Bson::Double(*chance.pick(&[0.0, -0.0, 1.5, 1e21, 5e-324, f64::NAN, f64::INFINITY, f64::NEG_INFINITY])),
        6 => Bson::String((*chance.pick(&texts)).to_owned()),
        7 => Bson::DateTime(bson::DateTime::from_millis(*chance.pick(&[
            0,
            -1,
            1_700_000_000_000,
            i64::MIN,
            i64::MAX,
            8_640_000_000_000_001,
        ]))),
        8 => Bson::ObjectId(bson::oid::ObjectId::from_bytes([chance.below(256) as u8; 12])),
        9 => Bson::Binary(bson::Binary { subtype: bson::spec::BinarySubtype::Generic, bytes: chance.bytes(12) }),
        10 => {
            let pattern = *chance.pick(&["a", "(", "", "é/"]);
            value::regex(pattern, chance.pick(&["", "i", "gim", "é"]))
        }
        11 => Bson::Timestamp(bson::Timestamp { time: chance.below(1 << 30) as u32, increment: 1 }),
        12 => Bson::MinKey,
        13 => Bson::Symbol("symbol".to_owned()),
        14 | 15 => Bson::Array((0..chance.below(4)).map(|_| any_value(chance, depth - 1)).collect()),
        _ => {
            let mut object = Document::new();
            for _ in 0..chance.below(4) {
                let key = *chance.pick(&[
                    "a",
                    "",
                    "0",
                    "10",
                    "é",
                    "$or",
                    "__proto__",
                    "a.b",
                    "insert",
                    "attributes",
                    "list",
                    "indent",
                    "<",
                    " ",
                ]);
                object.insert(key, any_value(chance, depth - 1));
            }
            Bson::Document(object)
        }
    }
}

#[test]
fn values_of_every_kind_are_written() {
    never_panics(
        "the writers of a value",
        15,
        4000,
        |chance| any_value(chance, 4),
        |value| {
            let text = json::to_string(value);
            let _ = json::to_string_pretty(value, 4);
            let _ = yaml::write(value);
            let _ = xml::write(value);
            let _ = value::to_text(value);
            let _ = value::to_number(value);
            let _ = value::is_truthy(value);
            let _ = value::is_empty(value);
            let _ = value::type_of(value);
            let _ = value::strict_equals(value, value);
            let _ = am_value::js::object::keys(value);
            let _ = moment::parse_iso(value);
            // What was written as JSON is JSON.
            if let Err(error) = json::parse(&text) {
                panic!("{text} is no JSON : {error:?}");
            }
        },
    );
}

/// `work` on a thread with the stack of a worker of the server (2 MiB).
fn on_a_worker<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new().stack_size(2 << 20).spawn(work).expect("a thread").join().expect("no panic")
}

#[test]
fn values_as_deep_as_they_are_read_are_written_on_the_stack_of_a_worker() {
    // The deepest value a body, a query string or a file of a repository can hold.
    let lists = format!("{}{}", "[".repeat(json::MAX_DEPTH), "]".repeat(json::MAX_DEPTH));
    let objects = format!("{}1{}", r#"{"a":"#.repeat(json::MAX_DEPTH), "}".repeat(json::MAX_DEPTH));
    let mixed = format!("{}1{}", r#"[{"a":"#.repeat(json::MAX_DEPTH / 2), "}]".repeat(json::MAX_DEPTH / 2));
    for text in [lists, objects, mixed] {
        on_a_worker(move || {
            let read = json::parse(&text).expect("as deep as JSON is read");
            assert_eq!(json::to_string(&read), text);
            let pretty = json::to_string_pretty(&read, 2);
            assert_eq!(json::parse(&pretty).expect("JSON"), read);
            let _ = yaml::write(&read);
            let _ = xml::write(&read);
            let _ = value::to_text(&read);
            let _ = value::to_number(&read);
            let _ = value::is_empty(&read);
            assert!(value::strict_equals(&read, &read) || !value::strict_equals(&read, &read));
            let _ = am_value::js::object::keys(&read);
            let copy = read.clone();
            assert_eq!(copy, read);
            // JSON5 reads as deep, and gives the same value.
            assert_eq!(json5::parse(&text).expect("as deep as JSON5 is read"), read);
        });
    }
    // YAML : lists in the short form and objects in the long one, as deep as its reader takes them, and deeper (it
    // refuses them, in words).
    for depth in [100, 250, 1000, 5000] {
        let flow = format!("{}{}", "[".repeat(depth), "]".repeat(depth));
        let block: String = (0..depth).map(|level| format!("{}a:\n", " ".repeat(level))).collect::<String>()
            + &" ".repeat(depth)
            + "a: 1\n";
        for text in [flow, block] {
            let read = on_a_worker(move || {
                let read = yaml_parse::parse(&text);
                if let Ok(read) = &read {
                    let _ = json::to_string(read);
                    let _ = yaml::write(read);
                }
                read.is_ok()
            });
            assert!(read || depth > 100, "YAML {depth} deep is read");
        }
    }
    // Deeper than that is refused, never walked.
    for text in ["[".repeat(300_000), "{\"a\":".repeat(100_000), format!("{}1", "[{a:".repeat(100_000))] {
        on_a_worker(move || {
            assert!(json::parse(&text).is_err());
            assert!(json5::parse(&text).is_err());
            assert!(yaml_parse::parse(&text).is_err());
            let _ = yaml_parse::parse_or_empty(&text);
        });
    }
}
