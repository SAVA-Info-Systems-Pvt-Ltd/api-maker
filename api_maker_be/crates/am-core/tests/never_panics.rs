//! What reads the words of a caller answers every one of them : query strings, queries, schedules and bodies made
//! by chance, and good ones broken by chance, are read or refused, never a panic. And what is as deep as its reader
//! takes it is walked on the stack of a worker of the server.

#![expect(clippy::expect_used, clippy::panic, reason = "tests state what they expect")]

#[path = "../../am-value/tests/common/chance.rs"]
mod chance;

use am_core::aqp;
use am_core::cron::{CronTime, Zone};
use am_core::engine::Family;
use am_core::instance::{flat, to_schema};
use am_core::validation;
use bson::{Bson, Document, doc};
use chance::{Chance, never_panics};

/// What the values of a query string are written with (JSON5, lists of names, numbers), and what breaks them.
const QUERY_PIECES: [&str; 60] = [
    "{",
    "}",
    "[",
    "]",
    ",",
    ":",
    "'",
    "\"",
    "\\",
    "a",
    "name",
    "age",
    "_id",
    "$or",
    "$and",
    "$in",
    "$nin",
    "$gt",
    "$lte",
    "$regex",
    "$options",
    "$exists",
    "$elemMatch",
    "$not",
    "$ne",
    "$where",
    "$expr",
    "__proto__",
    "constructor",
    "1",
    "0",
    "-1",
    "1e400",
    "0x10",
    ".5",
    "true",
    "false",
    "null",
    "undefined",
    "NaN",
    "Infinity",
    "-",
    "+",
    " ",
    "/",
    "/a/i",
    "*",
    "%",
    "!",
    ">",
    "<",
    ">=",
    "s_key",
    "d_key",
    "collection",
    "select",
    "deep",
    "é",
    "😀",
    "\u{0}",
];

const GOOD_QUERIES: [(&str, &str); 14] = [
    ("find", "{name:'a',$or:[{age:{$gt:18}},{tags:{$in:['x','y']}}]}"),
    ("find", r#"{"_id":"5f1a2b3c4d5e6f7a8b9c0d1e","at":{"$gte":"2026-01-01T00:00:00.000Z"}}"#),
    ("sort", "-name,age"),
    ("sort", "{name:-1,age:1}"),
    ("select", "name,age,-_id"),
    ("select", "{name:1,address:{city:1}}"),
    ("limit", "10"),
    ("skip", "5"),
    (
        "deep",
        "[{s_key:'customer_id',t_instance:'mongo',t_db:'shop',t_col:'customers',t_key:'_id',isMultiple:false,deep:[{s_key:'x'}]}]",
    ),
    ("groupBy", "name,age"),
    ("getTotalCount", "true"),
    ("name", "a"),
    ("age>", "18"),
    ("name!", "/^a/i"),
];

fn any_query(chance: &mut Chance) -> Document {
    let mut query = Document::new();
    for _ in 0..chance.below(6) {
        let (name, good) = *chance.pick(&GOOD_QUERIES);
        let name = if chance.once_in(6) { chance.text(&QUERY_PIECES, 3) } else { name.to_owned() };
        let value = match chance.below(8) {
            0 => Bson::String(chance.text(&QUERY_PIECES, 16)),
            1 => Bson::Array(vec![Bson::String(good.to_owned()), Bson::String(chance.text(&QUERY_PIECES, 6))]),
            2 => Bson::String(String::new()),
            _ => Bson::String(chance.broken(good, &QUERY_PIECES)),
        };
        query.insert(name, value);
    }
    query
}

#[test]
fn any_query_string_is_read_or_refused() {
    let contexts = [
        aqp::Context { family: Some(Family::Documents), max_rows: 1e14 },
        aqp::Context { family: Some(Family::Sql), max_rows: 100.0 },
        aqp::Context { family: None, max_rows: 0.0 },
        aqp::Context { family: Some(Family::Sql), max_rows: f64::NAN },
    ];
    never_panics(
        "aqp::read",
        300,
        12_000,
        |chance| (any_query(chance), chance.below(contexts.len())),
        |(query, context)| {
            let mut sent = query.clone();
            if let Ok(read) = aqp::read(&mut sent, &["upsert", "name"], contexts[*context]) {
                // What was read is what the APIs go on with : its `find` is flattened and given the types of a table.
                let mut find = read.get("find").cloned().unwrap_or(Bson::Null);
                let _ = flat::flatten(&mut find, true);
                let _ = flat::flatten(&mut find, false);
            }
            for value in query.values() {
                let _ = aqp::read_select_and_deep(value, contexts[*context]);
                let _ = aqp::to_boolean(value);
            }
        },
    );
}

/// A value of a query as a body of JSON can hold it, `depth` deep at most.
fn any_find(chance: &mut Chance, depth: usize) -> Bson {
    let keys = [
        "name",
        "age",
        "at",
        "_id",
        "address.city",
        "tags",
        "tags.0",
        "$or",
        "$and",
        "$nor",
        "$not",
        "$in",
        "$nin",
        "$gt",
        "$lt",
        "$ne",
        "$eq",
        "$regex",
        "$options",
        "$exists",
        "$elemMatch",
        "$size",
        "$all",
        "$type",
        "$mod",
        "",
        "$",
        "a.$.b",
        "__proto__",
    ];
    match chance.below(if depth == 0 { 9 } else { 13 }) {
        0 => Bson::Null,
        1 => Bson::Boolean(chance.once_in(2)),
        2 => Bson::Int32(*chance.pick(&[0, 1, -1, i32::MAX, i32::MIN])),
        3 => Bson::Double(*chance.pick(&[0.5, -0.0, 1e21, f64::NAN, f64::INFINITY])),
        4 => Bson::String(
            (*chance.pick(&[
                "a",
                "",
                "5f1a2b3c4d5e6f7a8b9c0d1e",
                "2026-01-02T03:04:05.678Z",
                "2026-01-02",
                "true",
                "12",
                "-1.5e3",
                "/^a/i",
                "é😀",
                "\u{0}",
                "null",
                "[1,2]",
                "{a:1}",
            ]))
            .to_owned(),
        ),
        5 => Bson::Int64(*chance.pick(&[0, i64::MAX, i64::MIN, 1_700_000_000_000])),
        6 => Bson::Undefined,
        7 => Bson::DateTime(bson::DateTime::from_millis(*chance.pick(&[0, i64::MIN, i64::MAX, 1_700_000_000_000]))),
        8 => Bson::ObjectId(bson::oid::ObjectId::from_bytes([7; 12])),
        9 | 10 => Bson::Array((0..chance.below(4)).map(|_| any_find(chance, depth - 1)).collect()),
        _ => {
            let mut object = Document::new();
            for _ in 0..chance.below(4) {
                object.insert(*chance.pick(&keys), any_find(chance, depth - 1));
            }
            Bson::Document(object)
        }
    }
}

/// The schema of a table with a column of every kind, as the tests of the queries have it.
fn schema() -> Document {
    let vectors = match am_value::json::parse(include_str!("data/query_vectors.json")).expect("the vectors") {
        Bson::Document(file) => file,
        other => panic!("an object, not {other:?}"),
    };
    vectors.get_document("schema").expect("the schema").clone()
}

#[test]
fn any_query_of_a_body_is_given_its_types_or_refused() {
    let schema = schema();
    never_panics(
        "flat::flatten and to_schema::query",
        301,
        12_000,
        |chance| any_find(chance, 4),
        |find| {
            for strict in [true, false] {
                let mut copy = find.clone();
                let _ = flat::flatten(&mut copy, strict);
            }
            for family in [Family::Documents, Family::Sql] {
                let mut copy = find.clone();
                let _ = to_schema::query(to_schema::Table { schema: &schema, family }, &mut copy);
            }
            let _ = to_schema::to_boolean(find);
            let _ = to_schema::to_number(find);
        },
    );
}

#[test]
fn any_schedule_is_read_or_refused_and_has_a_next_time_or_none() {
    let pieces = [
        "*",
        "*/5",
        "0",
        "1",
        "59",
        "60",
        "61",
        "23",
        "24",
        "31",
        "32",
        "12",
        "13",
        "7",
        "8",
        "-",
        ",",
        "/",
        "?",
        "L",
        "W",
        "#",
        "JAN",
        "DEC",
        "MON",
        "SUN",
        "mon-fri",
        " ",
        "  ",
        "\t",
        "@daily",
        "@yearly",
        "@reboot",
        "é",
        "999999999999",
        "-1",
        "1-",
        "/0",
        "*/0",
        "1/0",
        "5-1",
        "a",
    ];
    let zones = [
        "",
        "UTC",
        "utc+5",
        "utc-03:30",
        "Asia/Kolkata",
        "America/New_York",
        "Pacific/Apia",
        "Europe/London",
        "Nowhere",
        "é",
        "utc+99",
        "gmt",
        "default",
    ];
    let moments = [
        i64::MIN,
        -8_640_000_000_000_000,
        -1,
        0,
        951_782_340_000,
        1_700_000_000_000,
        1_711_848_600_000,
        4_102_444_800_000,
        8_640_000_000_000_000,
        i64::MAX,
    ];
    never_panics(
        "the schedules of cron",
        302,
        8000,
        |chance| {
            let source = if chance.once_in(2) {
                let good = *chance.pick(&[
                    "0 */5 * * * *",
                    "0 0 * * *",
                    "*/10 * * * * *",
                    "0 30 9 * * 1-5",
                    "0 0 0 29 2 *",
                    "0 0 12 1 JAN,JUL MON",
                    "59 59 23 31 12 *",
                ]);
                chance.broken(good, &pieces)
            } else {
                chance.text(&pieces, 9)
            };
            (source, (*chance.pick(&zones)).to_owned(), *chance.pick(&moments), *chance.pick(&moments))
        },
        |(source, zone, start, now)| {
            let _ = CronTime::is_valid(source);
            let zone = Zone::of(zone);
            if let Some(zone) = zone {
                let _ = zone.offset(*start);
            }
            if let Ok(time) = CronTime::parse(source) {
                let _ = time.to_json();
                for zone in [zone.unwrap_or(Zone::System), Zone::System] {
                    let _ = time.next_from(*start, zone, *now);
                }
            }
        },
    );
}

#[test]
fn any_body_is_valid_for_its_api_or_says_why_not() {
    let names = [
        "CrudGenAqp",
        "CrudGenHeaders",
        "CrudGenQuery",
        "CrudGenUpdateManyApi",
        "CrudGenPutAndReplaceApi",
        "CrudGenArrayOperations",
        "CallApiFromBackend",
        "GetSecretKeys",
        "SetRedisKeys",
        "EmitEvent",
        "EmitEventWS",
        "IsValidDataForTable",
        "CreateIndexes",
        "SysApiAggregate",
        "SysApiCount",
        "GetAllGen",
        "QueryGen",
        "MasterSaveGen",
        "UpdateManyGen",
        "AggregateGen",
        "DistinctQueryGen",
        "MongooseUsers",
        "MongooseCustomApis",
        "MongooseSchemas",
        "MongooseSchedulers",
        "No such validation",
        "",
    ];
    for name in names.iter().filter(|name| name.starts_with("CrudGen") || name.starts_with("Mongoose")) {
        assert!(validation::is_known(name), "{name}");
    }
    never_panics(
        "validation::validate",
        303,
        6000,
        |chance| ((*chance.pick(&names)).to_owned(), any_find(chance, 4), chance.once_in(2)),
        |(name, data, each_item)| {
            let _ = validation::validate(name, data, *each_item);
        },
    );
}

/// `work` on a thread with the stack of a worker of the server.
fn on_a_worker<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(am_core::WORKER_STACK)
        .spawn(work)
        .expect("a thread")
        .join()
        .expect("no panic")
}

/// `work` on a thread with the stack a thread has unless it is told (2 MiB) : a thread of its own of an agent, of a
/// test, of what blocks.
fn on_a_thread_of_its_own<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new().stack_size(2 << 20).spawn(work).expect("a thread").join().expect("no panic")
}

#[test]
fn a_query_as_deep_as_it_is_read_is_walked_on_the_stack_of_a_worker() {
    walked_as_deep_as_it_is_read(on_a_worker);
}

/// The same walks where nothing gave the thread a tall stack : none of them ends it. (The end of a stack ends the
/// process, so this test fails by ending the whole run.)
#[test]
fn a_query_as_deep_as_it_is_read_is_walked_on_a_thread_which_was_given_no_stack_for_it() {
    walked_as_deep_as_it_is_read(on_a_thread_of_its_own);
}

fn walked_as_deep_as_it_is_read(on: fn(Box<dyn FnOnce() + Send>)) {
    let depth = am_value::json::MAX_DEPTH;
    let texts = [
        // The deepest `find` a body of JSON, or a query string, can hold : conditions in conditions, lists in lists.
        format!("{}{{\"name\":\"a\"}}{}", r#"{"$and":[{"$or":["#.repeat(depth / 4 - 1), "]}]}".repeat(depth / 4 - 1)),
        format!("{}1{}", r#"{"address":"#.repeat(depth - 1), "}".repeat(depth - 1)),
        format!("{{\"tags\":{{\"$in\":{}{}}}}}", "[".repeat(depth - 2), "]".repeat(depth - 2)),
        format!("{}{{\"age\":1}}{}", r#"{"$not":"#.repeat(depth - 2), "}".repeat(depth - 2)),
    ];
    let schema = schema();
    for text in texts {
        let schema = schema.clone();
        on(Box::new(move || {
            let find = am_value::json::parse(&text).expect("as deep as JSON is read");
            assert_eq!(am_value::json5::parse(&text).expect("as deep as JSON5 is read"), find);
            // As a query string carries it, and as a body does.
            let mut query = doc! { "find": text.as_str(), "select": "name", "deep": text.as_str() };
            let _ = aqp::read(&mut query, &[], aqp::Context { family: Some(Family::Documents), max_rows: 100.0 });
            for strict in [true, false] {
                let mut copy = find.clone();
                let _ = flat::flatten(&mut copy, strict);
            }
            for family in [Family::Documents, Family::Sql] {
                let mut copy = find.clone();
                let _ = to_schema::query(to_schema::Table { schema: &schema, family }, &mut copy);
            }
            for name in ["CrudGenQuery", "QueryGen", "MasterSaveGen", "MongooseSchemas", "SysApiAggregate"] {
                let _ = validation::validate(name, &find, false);
                let _ = validation::validate(name, &doc! { "find": find.clone(), "body": [find.clone()] }.into(), true);
            }
            // As the `WHERE` of a statement, and as what it sets, for every kind of SQL database.
            for dialect in am_sql::Dialect::BUILT_IN {
                let query = doc! { "$from": "t", "$table": "t", "$where": find.clone(), "$set": find.clone(), "$columns": find.clone(), "$documents": [find.clone()] };
                for options in [am_sql::Options { allow_inline_sql: true }, am_sql::Options { allow_inline_sql: false }]
                {
                    let _ = am_sql::select(dialect, &query, options);
                    let _ = am_sql::delete(dialect, &query, options);
                    let _ = am_sql::update(dialect, &query, options);
                    let _ = am_sql::insert(dialect, &query, options);
                }
            }
            // As a value of a statement, and as a value sent to the code of an account.
            let _ = am_sql::postgres::prepare(&find, |millis| millis);
            let _ = am_sql::mysql::format("SELECT ?, ??", &[find.clone(), find.clone()], |millis| millis);
            let mut written = Vec::new();
            am_sandbox::value::write(&mut written, &find);
            let _ = am_sandbox::value::read(find.clone());
            // What a deep query is made flat into is the same wherever it was made flat.
            let mut copy = find.clone();
            let flat = flat::flatten(&mut copy, false).expect("flat");
            assert!(!flat.is_empty());
        }));
    }
}
