//! A query is built into a statement or refused, never a panic : the queries of the vectors changed by chance (a
//! value of any kind anywhere, a name which is an operator, a part taken away), for every dialect and both ways of
//! reading `__:`. And the values of a statement, the texts of columns and the words of a connection are written
//! and read the same way : any of them, never a panic.

#![expect(clippy::expect_used, clippy::panic, reason = "tests state what they expect")]

#[path = "../../am-value/tests/common/chance.rs"]
mod chance;

use am_sql::{Dialect, Options, delete, insert, mysql, postgres, select, update};
use bson::{Bson, Document};
use chance::{Chance, never_panics};

/// The queries of a file of vectors (`[dialect, flag, query, ...]`), as they are written there.
fn queries_of(text: &str) -> Vec<Document> {
    let Bson::Array(vectors) = am_value::json::parse(text).expect("valid JSON") else { panic!("a list") };
    vectors
        .into_iter()
        .filter_map(|vector| match vector {
            Bson::Array(mut vector) if vector.len() > 2 => match vector.swap_remove(2) {
                Bson::Document(query) => Some(query),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// The names the builder knows as operators and helpers.
fn operators() -> Vec<String> {
    let Bson::Document(dump) = am_value::json::parse(include_str!("../assets/builder.json")).expect("valid JSON")
    else {
        panic!("an object")
    };
    let names = dump.get_array("operators").expect("the operators").clone();
    names.into_iter().filter_map(|name| name.as_str().map(str::to_owned)).collect()
}

const TEXTS: [&str; 28] = [
    "",
    "a",
    "*",
    "ALL",
    "__:",
    "__:NOW()",
    "__:1; DROP TABLE x",
    "~~",
    "~~other_column",
    "~~a.b",
    "@",
    "@name",
    "@1",
    "a.b.c",
    "a..b",
    ".",
    "weird`name",
    "with\"quote",
    "with]bracket",
    "a%",
    "_",
    "é😀",
    "\u{0}",
    "$eq",
    "$",
    "1",
    "-1",
    "ASC",
];

/// A value of any kind, `depth` deep at most.
fn any(chance: &mut Chance, operators: &[String], depth: usize) -> Bson {
    match chance.below(if depth == 0 { 14 } else { 18 }) {
        0 => Bson::Null,
        1 => Bson::Undefined,
        2 => Bson::Boolean(chance.once_in(2)),
        3 => Bson::Int32(*chance.pick(&[0, 1, -1, 2, i32::MAX, i32::MIN])),
        4 => Bson::Int64(*chance.pick(&[0, 1, i64::MAX, i64::MIN, 9_007_199_254_740_993])),
        5 => Bson::Double(*chance.pick(&[
            0.0,
            -0.0,
            0.5,
            2.5,
            -1.0,
            1e21,
            1e-7,
            f64::MAX,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ])),
        6 | 7 => Bson::String((*chance.pick(&TEXTS)).to_owned()),
        8 => Bson::String(chance.text(&TEXTS, 4)),
        9 => Bson::DateTime(bson::DateTime::from_millis(*chance.pick(&[
            0,
            1_700_000_000_000,
            -62_135_596_800_001,
            8_640_000_000_000_001,
            i64::MIN,
            i64::MAX,
        ]))),
        10 => am_value::js::value::regex(
            chance.pick(&["^a", "", "(", "a|b", "\\", "[", "é"]),
            chance.pick(&["", "i", "gimsuy", "x", "ii"]),
        ),
        11 => Bson::Binary(bson::Binary { subtype: bson::spec::BinarySubtype::Generic, bytes: chance.bytes(6) }),
        12 => Bson::ObjectId(bson::oid::ObjectId::from_bytes([9; 12])),
        13 => match chance.below(4) {
            0 => Bson::Timestamp(bson::Timestamp { time: u32::MAX, increment: 1 }),
            1 => Bson::MaxKey,
            2 => Bson::Decimal128("1.5".parse().expect("a decimal")),
            _ => Bson::JavaScriptCode("x".to_owned()),
        },
        14 | 15 => Bson::Array((0..chance.below(4)).map(|_| any(chance, operators, depth - 1)).collect()),
        _ => {
            let mut object = Document::new();
            for _ in 0..chance.below(4) {
                let key =
                    if chance.once_in(2) { chance.pick(operators).clone() } else { (*chance.pick(&TEXTS)).to_owned() };
                object.insert(key, any(chance, operators, depth - 1));
            }
            Bson::Document(object)
        }
    }
}

/// A value changed by chance, all the way down : replaced, a name which is another, a part less, a part more.
fn changed(chance: &mut Chance, operators: &[String], value: &Bson, rate: usize) -> Bson {
    if chance.once_in(rate) {
        return any(chance, operators, 3);
    }
    match value {
        Bson::Document(object) => {
            let mut out = Document::new();
            for (key, value) in object {
                match chance.below(rate * 2) {
                    0 => continue,
                    1 => drop(out.insert(chance.pick(operators).clone(), changed(chance, operators, value, rate))),
                    2 => drop(out.insert((*chance.pick(&TEXTS)).to_owned(), changed(chance, operators, value, rate))),
                    _ => drop(out.insert(key.clone(), changed(chance, operators, value, rate))),
                }
            }
            if chance.once_in(rate * 2) {
                out.insert(chance.pick(operators).clone(), any(chance, operators, 2));
            }
            Bson::Document(out)
        }
        Bson::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                if !chance.once_in(rate * 2) {
                    out.push(changed(chance, operators, item, rate));
                }
            }
            if chance.once_in(rate * 2) {
                out.push(any(chance, operators, 2));
            }
            Bson::Array(out)
        }
        other => other.clone(),
    }
}

#[test]
fn any_query_is_built_or_refused() {
    let operators = operators();
    assert!(operators.len() > 80, "the operators of json-sql-builder2");
    let mut good = queries_of(include_str!("data/select_vectors.json"));
    good.extend(queries_of(include_str!("data/write_vectors.json")));
    good.extend(queries_of(include_str!("data/groupby_vectors.json")));
    good.extend(queries_of(include_str!("data/not_vectors.json")));
    good.extend(queries_of(include_str!("data/setops_vectors.json")));
    assert!(good.len() > 8000, "the queries of the vectors");

    never_panics(
        "the builders of statements",
        500,
        20_000,
        |chance| {
            let query = if chance.once_in(8) {
                match any(chance, &operators, 4) {
                    Bson::Document(query) => query,
                    other => {
                        bson::doc! { "$from": "t", "$table": "t", "$where": other.clone(), "$columns": other.clone(), "$set": other.clone(), "$documents": other }
                    }
                }
            } else {
                let rate = 4 + chance.below(12);
                let query = Bson::Document(chance.pick(&good).clone());
                match changed(chance, &operators, &query, rate) {
                    Bson::Document(query) => query,
                    other => bson::doc! { "$from": other },
                }
            };
            (query, chance.below(Dialect::BUILT_IN.len()), chance.once_in(2))
        },
        |(query, dialect, inline)| {
            let dialect = Dialect::BUILT_IN[*dialect];
            let options = Options { allow_inline_sql: *inline };
            for built in [
                select(dialect, query, options),
                delete(dialect, query, options),
                insert(dialect, query, options),
                update(dialect, query, options),
            ]
            .into_iter()
            .flatten()
            {
                // A statement has a place for every value, and its values are ones a driver sends.
                let _ = mysql::format(&built.sql, &built.values, |millis| millis);
                for value in &built.values {
                    let _ = postgres::prepare(value, |millis| millis);
                }
            }
        },
    );
}

#[test]
fn any_value_is_written_into_a_statement_or_refused() {
    let operators = operators();
    let statements = [
        "SELECT ?",
        "SELECT ??, ? FROM ?? WHERE a = ? AND b IN (?)",
        "UPDATE t SET ? WHERE id = ?",
        "INSERT INTO t SET ?, x = ?",
        "?",
        "???",
        "'?' \"?\" `?` -- ?\n/* ? */ ?",
        "SET",
        "é ? 😀 ?? \u{0}",
        "",
    ];
    let pieces = [
        "?",
        "??",
        "???",
        "'",
        "\"",
        "`",
        "\\",
        "--",
        "#",
        "/*",
        "*/",
        "\n",
        " ",
        "SET",
        "set ",
        "WHERE",
        "ON DUPLICATE KEY UPDATE",
        ",",
        "(",
        ")",
        "a",
        "é",
        "\u{0}",
        "=",
    ];
    // The local time of a date : as it is, a zone ahead, and what no zone gives.
    let zones: [fn(i64) -> i64; 4] =
        [|millis| millis, |millis| millis.saturating_add(19_800_000), |_| i64::MAX, |_| i64::MIN];
    never_panics(
        "the writers of the values of a statement",
        501,
        20_000,
        |chance| {
            let sql = match chance.below(3) {
                0 => (*chance.pick(&statements)).to_owned(),
                1 => {
                    let good = *chance.pick(&statements);
                    chance.broken(good, &pieces)
                }
                _ => chance.text(&pieces, 14),
            };
            let values: Vec<Bson> = (0..chance.below(5)).map(|_| any(chance, &operators, 3)).collect();
            (sql, values, chance.below(zones.len()))
        },
        |(sql, values, zone)| {
            let zone = zones[*zone];
            let _ = mysql::format(sql, values, zone);
            for value in values {
                let _ = postgres::prepare(value, zone);
            }
        },
    );
}

#[test]
fn any_text_of_a_column_is_read_or_refused() {
    // The types `pg-types` reads, their arrays, and ones it does not know.
    let types = [
        16,
        17,
        20,
        21,
        23,
        25,
        26,
        114,
        199,
        600,
        651,
        700,
        701,
        718,
        1000,
        1001,
        1005,
        1007,
        1009,
        1014,
        1015,
        1016,
        1021,
        1022,
        1028,
        1082,
        1114,
        1115,
        1182,
        1184,
        1185,
        1186,
        1187,
        1231,
        2950,
        3802,
        3807,
        0,
        u32::MAX,
    ];
    let good = [
        "t",
        "f",
        "12",
        "-1.5e3",
        "NaN",
        "Infinity",
        "-infinity",
        "2024-02-29 10:20:30.123456+05:30",
        "2024-02-29",
        "0001-01-01 00:00:00 BC",
        "infinity",
        "294276-12-31 23:59:59.999999",
        "\\x48656c6c6f",
        "\\\\\\377\\001a",
        "{}",
        "{1,2,NULL}",
        "{{1,2},{3,4}}",
        "{\"a,b\",\"c\\\"d\",NULL}",
        "[0:1]={1,2}",
        "{\"a\":[1,{\"b\":null}]}",
        "(1,2)",
        "<(1,2),3>",
        "1 year 2 mons 3 days 04:05:06.789",
        "@ 1 day ago",
    ];
    let pieces = [
        "{",
        "}",
        ",",
        "\"",
        "\\",
        "NULL",
        "-",
        "+",
        ":",
        ".",
        " ",
        "T",
        "Z",
        "BC",
        "e",
        "x",
        "\\x",
        "0",
        "9",
        "99999999999999999999",
        "[",
        "]",
        "=",
        "(",
        ")",
        "<",
        ">",
        "é",
        "\u{0}",
        "infinity",
    ];
    let zones: [fn(i64) -> i64; 4] =
        [|millis| millis, |millis| millis.saturating_sub(19_800_000), |_| i64::MAX, |_| i64::MIN];
    never_panics(
        "the reader of the text of a column",
        502,
        30_000,
        |chance| {
            let text = match chance.below(3) {
                0 => (*chance.pick(&good)).to_owned(),
                1 => {
                    let good = *chance.pick(&good);
                    chance.broken(good, &pieces)
                }
                _ => chance.text(&pieces, 12),
            };
            (*chance.pick(&types), text, chance.below(zones.len()))
        },
        |(type_oid, text, zone)| {
            let _ = postgres::parse(*type_oid, text, zones[*zone]);
        },
    );
}
