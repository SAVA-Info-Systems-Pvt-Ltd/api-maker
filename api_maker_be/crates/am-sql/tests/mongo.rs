//! A filter of MongoDB as the conditions of a statement : what this crate builds beyond json-sql-builder2, and
//! what it writes otherwise on purpose (`src/mongo.rs`, `Builder::comparison`).
//!
//! No vector of the real builder holds these : it refuses the operators, or writes what no database takes
//! (`= NULL`, `NOT > ?`, `IN ()`). Each form which is written here was run on the three kinds of database
//! (MySQL 8.4, MariaDB 12.1, PostgreSQL 12), and gave the rows MongoDB gives for the
//! same filter wherever SQL means the same (not for a column which is `NULL` below an operator which negates,
//! see `src/mongo.rs`). The sheet `53_FIND_OPERATORS` of api_maker_be_rust_tests asks the same of the six kinds of
//! database through the APIs.

#![expect(clippy::panic, reason = "a test states what it expects")]

use am_sql::{Dialect, Error, NUMBER, Options, delete, select, update};
use bson::{Bson, Document, doc};

const MYSQL: Dialect = Dialect::MYSQL;
const POSTGRESQL: Dialect = Dialect::POSTGRESQL;

/// What a filter gives in a dialect : the conditions after `WHERE` and the values as JSON, `!! ` and the message
/// when it is refused, `!! not built` for a form this crate does not build.
fn of(dialect: Dialect, find: &Bson, options: Options) -> String {
    let query = doc! { "$from": "t", "$where": find.clone() };
    match select(dialect, &query, options) {
        Ok(built) => {
            let conditions = built.sql.split_once(" WHERE ").map_or("", |(_, conditions)| conditions);
            format!("{conditions} {}", am_value::json::to_string(&Bson::Array(built.values)))
        }
        Err(Error::Message(text) | Error::TypeError(text) | Error::Refused(text)) => format!("!! {text}"),
        Err(Error::Unsupported) => "!! not built".to_owned(),
    }
}

fn find(json: &str) -> Bson {
    am_value::json::parse(json).unwrap_or_else(|error| panic!("{json} : {error:?}"))
}

/// A filter written as JSON, in PostgreSQL : its values are numbered, so their order shows.
fn postgres(json: &str) -> String {
    of(POSTGRESQL, &find(json), Options::default())
}

/// Checks filters written as JSON against what PostgreSQL is asked for them.
fn check(cases: &[(&str, &str)]) {
    for (json, expected) in cases {
        assert_eq!(postgres(json), *expected, "{json}");
    }
}

/// Checks one filter against what each kind of database is asked for it.
fn check_each(json: &str, expected: [(Dialect, &str); 2]) {
    for (dialect, expected) in expected {
        assert_eq!(of(dialect, &find(json), Options::default()), expected, "{} {json}", dialect.name);
    }
    // MariaDB is asked as MySQL is.
    assert_eq!(
        of(Dialect::MARIADB, &find(json), Options::default()),
        of(MYSQL, &find(json), Options::default()),
        "MariaDB {json}"
    );
}

#[test]
fn null_is_asked_for_in_the_words_of_sql() {
    check(&[
        (r#"{"a":null}"#, r#""a" IS NULL []"#),
        (r#"{"a":{"$eq":null}}"#, r#""a" IS NULL []"#),
        (r#"{"a":{"$ne":null}}"#, r#""a" IS NOT NULL []"#),
        (r#"{"a":null,"b":1}"#, r#""a" IS NULL AND "b" = $1 [1]"#),
        (r#"{"$or":[{"a":null},{"a":{"$lt":5}}]}"#, r#""a" IS NULL OR "a" < $1 [5]"#),
        (
            r#"{"$and":[{"a":{"$ne":null}},{"$or":[{"b":null},{"b":{"$lt":5}}]}]}"#,
            r#""a" IS NOT NULL AND ("b" IS NULL OR "b" < $1) [5]"#,
        ),
        // A column of a table is always there : what it can lack is a value.
        (r#"{"a":{"$exists":true}}"#, r#""a" IS NOT NULL []"#),
        (r#"{"a":{"$exists":false}}"#, r#""a" IS NULL []"#),
        (r#"{"a":{"$exists":1}}"#, r#""a" IS NOT NULL []"#),
        (r#"{"a":{"$exists":0}}"#, r#""a" IS NULL []"#),
        (r#"{"a":{"$exists":true,"$gt":5}}"#, r#""a" IS NOT NULL AND "a" > $1 [5]"#),
        // The operator json-sql-builder2 has for it.
        (r#"{"a":{"$isNull":true}}"#, r#""a" IS NULL []"#),
        (r#"{"a":{"$isNull":false}}"#, r#""a" IS NOT NULL []"#),
        (r#"{"a":{"$isNull":"yes"}}"#, "!! Error on building query. '$isNull' takes true or false."),
    ]);
    check_each(
        r#"{"a":null,"b":{"$ne":null}}"#,
        [(MYSQL, "`a` IS NULL AND `b` IS NOT NULL []"), (POSTGRESQL, r#""a" IS NULL AND "b" IS NOT NULL []"#)],
    );
}

#[test]
fn null_in_a_list_and_a_list_of_nothing_are_written_as_what_they_mean() {
    check(&[
        (r#"{"a":{"$in":[1,2]}}"#, r#""a" IN ($1, $2) [1,2]"#),
        // `NULL` is in no list of SQL : it is asked for next to the list.
        (r#"{"a":{"$in":[1,null,2]}}"#, r#"("a" IN ($1, $2) OR "a" IS NULL) [1,2]"#),
        (r#"{"a":{"$in":[null]}}"#, r#""a" IS NULL []"#),
        // `NOT IN` is not true of a column which is `NULL` : there is nothing more to say.
        (r#"{"a":{"$nin":[1,null]}}"#, r#""a" NOT IN ($1) [1]"#),
        (r#"{"a":{"$nin":[null]}}"#, r#""a" IS NOT NULL []"#),
        // A value is never one of none, and always none of none.
        (r#"{"a":{"$in":[]}}"#, "1 = 0 []"),
        (r#"{"a":{"$nin":[]}}"#, "1 = 1 []"),
        (r#"{"$or":[{"a":{"$in":[]}},{"b":1}]}"#, r#"1 = 0 OR "b" = $1 [1]"#),
        (r#"{"b":1,"a":{"$in":[2,null]}}"#, r#""b" = $1 AND ("a" IN ($2) OR "a" IS NULL) [1,2]"#),
    ]);
    check_each(
        r#"{"a":{"$in":["x",null]}}"#,
        [(MYSQL, r#"(`a` IN (?) OR `a` IS NULL) ["x"]"#), (POSTGRESQL, r#"("a" IN ($1) OR "a" IS NULL) ["x"]"#)],
    );
}

/// A list of more values than the server takes one by one is one value, from which it reads them.
#[test]
fn a_long_list_is_one_value() {
    let numbers = |count: i32| (1..=count).map(Bson::Int32).collect::<Vec<_>>();
    let texts = |count: i32| (1..=count).map(|at| Bson::String(format!("it's {at}"))).collect::<Vec<_>>();
    let asked = |dialect: Dialect, operator: &str, list: Vec<Bson>| {
        let query = doc! { "$from": "t", "$where": { "a": { operator: list } } };
        let built = select(dialect, &query, Options { allow_inline_sql: false }).expect("a statement");
        let condition = built.sql.split_once(" WHERE ").expect("a condition").1.to_owned();
        (condition, built.values)
    };
    // PostgreSQL : an array, whose items have the type of the column.
    let list = numbers(10_001);
    let one = |list: &[Bson]| vec![Bson::Array(list.to_vec())];
    assert_eq!(asked(POSTGRESQL, "$in", list.clone()), (r#""a" = ANY($1)"#.to_owned(), one(&list)));
    assert_eq!(asked(POSTGRESQL, "$nin", list.clone()), (r#""a" != ALL($1)"#.to_owned(), one(&list)));
    let words = texts(10_001);
    assert_eq!(asked(POSTGRESQL, "$in", words.clone()), (r#""a" = ANY($1)"#.to_owned(), one(&words)));
    // `NULL` is asked for next to it, and `NOT IN` is not true of it.
    let with_null = [list.clone(), vec![Bson::Null]].concat();
    let either = r#"("a" = ANY($1) OR "a" IS NULL)"#.to_owned();
    assert_eq!(asked(POSTGRESQL, "$in", with_null.clone()), (either, one(&list)));
    assert_eq!(asked(POSTGRESQL, "$nin", with_null), (r#""a" != ALL($1)"#.to_owned(), one(&list)));
    // A number which is told to be one makes all of them numbers of any kind.
    let told = [list.clone(), vec![doc! { NUMBER: 1.5 }.into()]].concat();
    let all = [list, vec![Bson::Double(1.5)]].concat();
    let any_kind = r#""a" = ANY(CAST($1 AS NUMERIC[]))"#.to_owned();
    assert_eq!(asked(POSTGRESQL, "$in", told), (any_kind, one(&all)));
    // A shorter one is written value by value, and every list where the driver writes the values into the text.
    for (dialect, count) in [(POSTGRESQL, 10_000), (MYSQL, 12_000), (Dialect::MARIADB, 12_000)] {
        let (condition, values) = asked(dialect, "$in", numbers(count));
        assert!(condition.contains("IN (") && values == numbers(count), "{}", dialect.name);
    }
}

#[test]
fn several_operators_of_a_column_are_one_condition_each() {
    check(&[
        (r#"{"a":{"$gte":1,"$lte":9}}"#, r#""a" >= $1 AND "a" <= $2 [1,9]"#),
        (r#"{"a":{"$gt":1,"$lt":9,"$ne":5}}"#, r#""a" > $1 AND "a" < $2 AND "a" != $3 [1,9,5]"#),
        (r#"{"a":{"$gte":1,"$lte":9},"b":2}"#, r#""a" >= $1 AND "a" <= $2 AND "b" = $3 [1,9,2]"#),
        // In an `$or` they stay together.
        (r#"{"$or":[{"a":{"$gte":1,"$lte":9}},{"b":2}]}"#, r#"("a" >= $1 AND "a" <= $2) OR "b" = $3 [1,9,2]"#),
        (r#"{"a":{"$in":[1,2],"$ne":null}}"#, r#""a" IN ($1, $2) AND "a" IS NOT NULL [1,2]"#),
    ]);
}

#[test]
fn not_stands_before_a_condition_in_brackets() {
    check(&[
        (r#"{"a":{"$not":{"$gt":5}}}"#, r#"NOT ("a" > $1) [5]"#),
        (r#"{"a":{"$not":{"$eq":5}}}"#, r#"NOT ("a" = $1) [5]"#),
        (r#"{"a":{"$not":{"$gt":1,"$lt":5}}}"#, r#"NOT ("a" > $1 AND "a" < $2) [1,5]"#),
        (r#"{"a":{"$not":{"$eq":null}}}"#, r#"NOT ("a" IS NULL) []"#),
        (r#"{"a":{"$not":{"$exists":true}}}"#, r#"NOT ("a" IS NOT NULL) []"#),
        (r#"{"a":{"$not":{"$isNull":true}}}"#, r#"NOT ("a" IS NULL) []"#),
        (r#"{"a":{"$not":{"$nin":[1,2]}}}"#, r#"NOT ("a" NOT IN ($1, $2)) [1,2]"#),
        (r#"{"a":{"$not":{"$mod":[2,0]}}}"#, r#"NOT (MOD(TRUNC(CAST("a" AS NUMERIC)), $1) = $2) [2,0]"#),
        (r#"{"a":{"$not":{"$regex":"^jo"}}}"#, r#"NOT ("a" ~ $1) ["^jo"]"#),
        (r#"{"a":{"$not":{"$regex":"^jo","$options":"i"}}}"#, r#"NOT ("a" ~ $1) ["(?i)^jo"]"#),
        (r#"{"a":{"$not":{"$in":[1,null]}}}"#, r#"NOT (("a" IN ($1) OR "a" IS NULL)) [1]"#),
        (r#"{"a":{"$not":{"$in":[]}}}"#, "NOT (1 = 0) []"),
        (r#"{"a":{"$not":{"$in":[null]}}}"#, r#"NOT ("a" IS NULL) []"#),
        (r#"{"a":{"$not":{"$gt":5}},"b":1}"#, r#"NOT ("a" > $1) AND "b" = $2 [5,1]"#),
        (
            r#"{"$or":[{"a":{"$not":{"$gte":5}}},{"b":{"$not":{"$lt":1}}}]}"#,
            r#"NOT ("a" >= $1) OR NOT ("b" < $2) [5,1]"#,
        ),
        // `NOT IN`, `NOT LIKE` and `NOT BETWEEN` are words of SQL : as json-sql-builder2 writes them.
        (r#"{"a":{"$not":{"$in":[1,2]}}}"#, r#""a" NOT IN ($1, $2) [1,2]"#),
        (r#"{"a":{"$not":{"$like":"x%"}}}"#, r#""a" NOT LIKE $1 ["x%"]"#),
        (r#"{"a":{"$not":{"$startsWith":"x"}}}"#, r#""a" NOT LIKE $1 ["x%"]"#),
        (r#"{"a":{"$not":{"$between":{"$min":1,"$max":2}}}}"#, r#""a" NOT BETWEEN $1 AND $2 [1,2]"#),
        // What can not be negated is refused.
        (
            r#"{"a":{"$not":5}}"#,
            r#"!! Error on building query. '$not' takes operators, or a regular expression : { "$not": { "$gt": 5 } }."#,
        ),
        (
            r#"{"a":{"$not":{}}}"#,
            r#"!! Error on building query. Nothing is asked of 'a' : give it a value, or an operator ({ "$gt": 5 })."#,
        ),
        (
            r#"{"a":{"$not":{"$elemMatch":{"b":1}}}}"#,
            "!! Error on building query. Unknown Operator '$elemMatch' found.",
        ),
    ]);
    check_each(
        r#"{"a":{"$not":{"$gte":5,"$ne":7}}}"#,
        [(MYSQL, "NOT (`a` >= ? AND `a` != ?) [5,7]"), (POSTGRESQL, r#"NOT ("a" >= $1 AND "a" != $2) [5,7]"#)],
    );
    // A regular expression which must not match.
    let negated = Bson::Document(doc! { "s": { "$not": am_value::js::value::regex("^jo", "i") } });
    assert_eq!(of(POSTGRESQL, &negated, Options::default()), r#"NOT ("s" ~ $1) ["(?i)^jo"]"#);
}

#[test]
fn nor_is_none_of_its_queries() {
    check(&[
        (r#"{"$nor":[{"a":1},{"b":{"$gt":2}}]}"#, r#"NOT ("a" = $1 OR "b" > $2) [1,2]"#),
        (r#"{"$nor":[{"a":1}]}"#, r#"NOT ("a" = $1) [1]"#),
        // The conditions of one query belong together.
        (r#"{"$nor":[{"a":1,"b":2},{"c":3}]}"#, r#"NOT (("a" = $1 AND "b" = $2) OR "c" = $3) [1,2,3]"#),
        (r#"{"x":1,"$nor":[{"a":1,"b":2}]}"#, r#""x" = $1 AND NOT (("a" = $2 AND "b" = $3)) [1,1,2]"#),
        (r#"{"$nor":[{"a":{"$gte":1,"$lte":9}}]}"#, r#"NOT (("a" >= $1 AND "a" <= $2)) [1,9]"#),
        (r#"{"$nor":[{"a":null},{"b":{"$in":[1,null]}}]}"#, r#"NOT ("a" IS NULL OR ("b" IN ($1) OR "b" IS NULL)) [1]"#),
        // Next to `$and` and `$or`, and inside them.
        (
            r#"{"$nor":[{"a":1}],"$or":[{"b":2},{"c":3}],"$and":[{"d":4}]}"#,
            r#"NOT ("a" = $1) AND ("b" = $2 OR "c" = $3) AND "d" = $4 [1,2,3,4]"#,
        ),
        (
            r#"{"$and":[{"$nor":[{"a":1},{"b":2}]},{"$or":[{"c":3},{"$nor":[{"d":4}]}]}]}"#,
            r#"NOT ("a" = $1 OR "b" = $2) AND ("c" = $3 OR NOT ("d" = $4)) [1,2,3,4]"#,
        ),
        (r#"{"$or":[{"$nor":[{"a":1},{"b":2}]},{"c":3}]}"#, r#"NOT ("a" = $1 OR "b" = $2) OR "c" = $3 [1,2,3]"#),
        (
            r#"{"$nor":[{"$and":[{"a":1},{"b":2}]},{"$or":[{"c":3},{"d":4}]}]}"#,
            r#"NOT (("a" = $1 AND "b" = $2) OR ("c" = $3 OR "d" = $4)) [1,2,3,4]"#,
        ),
        (r#"{"$nor":[{"$nor":[{"a":1}]}]}"#, r#"NOT (NOT ("a" = $1)) [1]"#),
        // None of no queries holds, whatever the row is.
        (r#"{"$nor":[]}"#, " []"),
        (r#"{"$nor":null,"a":1}"#, r#""a" = $1 [1]"#),
        (r#"{"$nor":[{}],"a":1}"#, r#""a" = $1 [1]"#),
        (
            r#"{"$nor":{"a":1}}"#,
            r#"!! Error on building query. '$nor' takes a list of conditions : { "$nor": [{ "a": 1 }, { "b": 2 }] }."#,
        ),
    ]);
    check_each(
        r#"{"$nor":[{"a":1},{"b":2}],"c":3}"#,
        [
            (MYSQL, "NOT (`a` = ? OR `b` = ?) AND `c` = ? [1,2,3]"),
            (POSTGRESQL, r#"NOT ("a" = $1 OR "b" = $2) AND "c" = $3 [1,2,3]"#),
        ],
    );
}

#[test]
fn and_and_or_are_nested_in_brackets_whatever_their_order() {
    check(&[
        (r#"{"$and":[{"a":1},{"b":2}]}"#, r#""a" = $1 AND "b" = $2 [1,2]"#),
        (r#"{"$or":[{"a":1},{"b":2}]}"#, r#""a" = $1 OR "b" = $2 [1,2]"#),
        (r#"{"$and":[{"a":1}]}"#, r#""a" = $1 [1]"#),
        (r#"{"$or":[{"a":1}]}"#, r#""a" = $1 [1]"#),
        (
            r#"{"$and":[{"$or":[{"a":1},{"b":2}]},{"$or":[{"c":3},{"d":4}]}]}"#,
            r#"("a" = $1 OR "b" = $2) AND ("c" = $3 OR "d" = $4) [1,2,3,4]"#,
        ),
        (
            r#"{"$or":[{"$and":[{"a":1},{"b":2}]},{"$and":[{"c":3},{"d":4}]}]}"#,
            r#"("a" = $1 AND "b" = $2) OR ("c" = $3 AND "d" = $4) [1,2,3,4]"#,
        ),
        // The conditions of one query of an `$or` belong together.
        (r#"{"$or":[{"a":1,"b":2},{"c":3}]}"#, r#"("a" = $1 AND "b" = $2) OR "c" = $3 [1,2,3]"#),
        // Columns, `$or` and `$and` side by side : all of them have to hold.
        (
            r#"{"a":1,"$or":[{"b":2},{"c":3}],"$and":[{"d":4},{"$or":[{"e":5},{"f":6}]}]}"#,
            r#""a" = $1 AND ("b" = $2 OR "c" = $3) AND "d" = $4 AND ("e" = $5 OR "f" = $6) [1,2,3,4,5,6]"#,
        ),
        (r#"{"$or":[{"b":2},{"c":3}],"a":1}"#, r#"("b" = $1 OR "c" = $2) AND "a" = $3 [2,3,1]"#),
        // Three levels.
        (
            r#"{"$or":[{"a":1,"b":2},{"$and":[{"c":3},{"$or":[{"d":4},{"e":{"$in":[5,6]}}]}]}]}"#,
            r#"("a" = $1 AND "b" = $2) OR ("c" = $3 AND ("d" = $4 OR "e" IN ($5, $6))) [1,2,3,4,5,6]"#,
        ),
        (
            r#"{"$and":[{"$or":[{"$and":[{"a":1},{"b":2}]},{"c":3}]},{"d":{"$gte":4,"$lt":9}}]}"#,
            r#"(("a" = $1 AND "b" = $2) OR "c" = $3) AND "d" >= $4 AND "d" < $5 [1,2,3,4,9]"#,
        ),
        (
            r#"{"$or":[{"$or":[{"a":1},{"b":2}]},{"$and":[{"c":3},{"$and":[{"d":4},{"e":5}]}]}]}"#,
            r#"("a" = $1 OR "b" = $2) OR ("c" = $3 AND ("d" = $4 AND "e" = $5)) [1,2,3,4,5]"#,
        ),
    ]);
    check_each(
        r#"{"$and":[{"$or":[{"a":1},{"b":{"$ne":null}}]},{"$or":[{"c":{"$gt":3,"$lt":9}},{"d":null}]}]}"#,
        [
            (MYSQL, "(`a` = ? OR `b` IS NOT NULL) AND ((`c` > ? AND `c` < ?) OR `d` IS NULL) [1,3,9]"),
            (POSTGRESQL, r#"("a" = $1 OR "b" IS NOT NULL) AND (("c" > $2 AND "c" < $3) OR "d" IS NULL) [1,3,9]"#),
        ],
    );
}

#[test]
fn a_regular_expression_is_matched_the_way_each_database_has() {
    check_each(
        r#"{"s":{"$regex":"^jo"}}"#,
        [
            (MYSQL, r#"`s` REGEXP ? ["^jo"]"#),
            (POSTGRESQL, r#""s" ~ $1 ["^jo"]"#),
            // No regular expressions there : what `LIKE` can say is written as `LIKE`.
        ],
    );
    check_each(
        r#"{"s":{"$regex":"^jo","$options":"i"}}"#,
        [(MYSQL, r#"`s` REGEXP ? ["(?i)^jo"]"#), (POSTGRESQL, r#""s" ~ $1 ["(?i)^jo"]"#)],
    );
    // The options before the expression, and each letter as the database writes it.
    check_each(
        r#"{"s":{"$options":"imsx","$regex":"j o$"}}"#,
        [
            // With `x` the blanks say nothing : they are taken out, so every database can be asked.
            (MYSQL, r#"`s` REGEXP ? ["(?ims)jo$"]"#),
            (POSTGRESQL, r#""s" ~ $1 ["(?iw)jo$"]"#),
        ],
    );
    check_each(
        r#"{"s":{"$regex":"jo|ja","$options":"m"}}"#,
        [(MYSQL, r#"`s` REGEXP ? ["(?m)jo|ja"]"#), (POSTGRESQL, r#""s" ~ $1 ["(?w)jo|ja"]"#)],
    );
    check(&[
        // `.` is the end of a line with `s` alone. (PostgreSQL would always take it for one.)
        (r#"{"s":{"$regex":"^j.o","$options":"s"}}"#, r#""s" ~ $1 ["^j.o"]"#),
        (r#"{"s":{"$regex":"^j.o"}}"#, r#""s" ~ $1 ["^j[^\\n]o"]"#),
        // Next to other operators, and in an `$or` : the options stay with their expression.
        (r#"{"s":{"$regex":"^jo","$options":"i","$ne":"john"}}"#, r#""s" ~ $1 AND "s" != $2 ["(?i)^jo","john"]"#),
        (r#"{"$or":[{"s":{"$regex":"^jo","$options":"i"}},{"a":1}]}"#, r#"("s" ~ $1) OR "a" = $2 ["(?i)^jo",1]"#),
        (r#"{"$nor":[{"s":{"$regex":"^jo"}},{"s":{"$regex":"n$"}}]}"#, r#"NOT ("s" ~ $1 OR "s" ~ $2) ["^jo","n$"]"#),
        // `%` at an end is the pattern of `LIKE` API Maker always took for `$regex` on an SQL database.
        (r#"{"s":{"$regex":"%jo%"}}"#, r#""s" LIKE $1 ["%jo%"]"#),
        (r#"{"s":{"$regex":"jo%"}}"#, r#""s" LIKE $1 ["jo%"]"#),
        (r#"{"s":{"$regex":"%jo"}}"#, r#""s" LIKE $1 ["%jo"]"#),
        (r#"{"s":{"$regex":"%jo","$options":"s"}}"#, r#""s" LIKE $1 ["%jo"]"#),
        // With `i` it matches any case : the regular expression of the same texts does.
        (r#"{"s":{"$regex":"%j.o%","$options":"i"}}"#, r#""s" ~ $1 ["(?i)j\\.o"]"#),
        (r#"{"s":{"$regex":"jo%","$options":"im"}}"#, r#""s" ~ $1 ["(?i)^jo"]"#),
        (r#"{"s":{"$regex":"%","$options":"i"}}"#, r#""s" LIKE $1 ["%"]"#),
        // The expression is a value : it is never read as SQL or as the name of a column.
        (r#"{"s":{"$regex":"__:1=1"}}"#, r#""s" ~ $1 ["__:1=1"]"#),
        (r#"{"s":{"$regex":"~~other"}}"#, r#""s" ~ $1 ["~~other"]"#),
        (r#"{"s":{"$regex":5}}"#, "!! Error on building query. '$regex' takes a text or a regular expression."),
        (
            r#"{"s":{"$regex":"a","$options":5}}"#,
            "!! Error on building query. '$options' takes a text : the letters i, m, s and x.",
        ),
        // Options alone are no condition.
        (r#"{"s":{"$options":"i"}}"#, "!! Error on building query. Unknown Operator '$options' found."),
    ]);
}

#[test]
fn a_regular_expression_in_the_place_of_a_value_is_matched_against() {
    // `?name=/^jo/i` of a query string, and `{ name: /^jo/i }` of the code of an account.
    let filter = Bson::Document(doc! { "s": am_value::js::value::regex("^jo", "i"), "a": 1 });
    for (dialect, expected) in
        [(MYSQL, r#"`s` REGEXP ? AND `a` = ? ["(?i)^jo",1]"#), (POSTGRESQL, r#""s" ~ $1 AND "a" = $2 ["(?i)^jo",1]"#)]
    {
        assert_eq!(of(dialect, &filter, Options::default()), expected, "{}", dialect.name);
    }
    let either = Bson::Document(doc! { "$or": [{ "s": am_value::js::value::regex("son$", "") }, { "a": 1 }] });
    assert_eq!(of(POSTGRESQL, &either, Options::default()), r#""s" ~ $1 OR "a" = $2 ["son$",1]"#);
    // `%` in an expression which is one is a `%`.
    let percent = Bson::Document(doc! { "s": { "$regex": am_value::js::value::regex("^100%", "") } });
    assert_eq!(of(POSTGRESQL, &percent, Options::default()), r#""s" ~ $1 ["^100%"]"#);
    // The options of the expression and the ones next to it are both its options.
    let both = Bson::Document(doc! { "s": { "$regex": am_value::js::value::regex("^jo", "m"), "$options": "i" } });
    assert_eq!(of(MYSQL, &both, Options::default()), r#"`s` REGEXP ? ["(?im)^jo"]"#);
}

#[test]
fn remainders_and_bits_are_written_as_each_database_writes_them() {
    check_each(
        r#"{"a":{"$mod":[4,0]}}"#,
        [
            // A number with a fraction counts as the whole number before its point, as for MongoDB.
            (MYSQL, "MOD(TRUNCATE(`a`, 0), ?) = ? [4,0]"),
            (POSTGRESQL, r#"MOD(TRUNC(CAST("a" AS NUMERIC)), $1) = $2 [4,0]"#),
        ],
    );
    check_each(
        r#"{"a":{"$bitsAllSet":[1,2]}}"#,
        [(MYSQL, "(`a` & ?) = ? [6,6]"), (POSTGRESQL, r#"(CAST("a" AS BIGINT) & $1) = $2 [6,6]"#)],
    );
    check_each(
        r#"{"a":{"$bitsAnySet":6}}"#,
        [(MYSQL, "(`a` & ?) <> 0 [6]"), (POSTGRESQL, r#"(CAST("a" AS BIGINT) & $1) <> 0 [6]"#)],
    );
    check(&[
        (r#"{"a":{"$bitsAllClear":[0,5]}}"#, r#"(CAST("a" AS BIGINT) & $1) = 0 [33]"#),
        (r#"{"a":{"$bitsAnyClear":6}}"#, r#"(CAST("a" AS BIGINT) & $1) <> $2 [6,6]"#),
        (
            r#"{"a":{"$mod":[4,0]},"b":{"$bitsAnySet":1}}"#,
            r#"MOD(TRUNC(CAST("a" AS NUMERIC)), $1) = $2 AND (CAST("b" AS BIGINT) & $3) <> 0 [4,0,1]"#,
        ),
        (r#"{"a":{"$mod":[4,1],"$gt":10}}"#, r#"MOD(TRUNC(CAST("a" AS NUMERIC)), $1) = $2 AND "a" > $3 [4,1,10]"#),
        // So do its divisor and its remainder.
        (r#"{"a":{"$mod":[4.7,-1.2]}}"#, r#"MOD(TRUNC(CAST("a" AS NUMERIC)), $1) = $2 [4,-1]"#),
        (r#"{"a":{"$mod":[0,1]}}"#, "!! Error on building query. '$mod' does not divide by 0."),
        (
            r#"{"a":{"$mod":[4]}}"#,
            r#"!! Error on building query. '$mod' takes a divisor and a remainder : { "$mod": [4, 0] }."#,
        ),
        (
            r#"{"a":{"$mod":["4","0"]}}"#,
            r#"!! Error on building query. '$mod' takes a divisor and a remainder : { "$mod": [4, 0] }."#,
        ),
        (
            r#"{"a":{"$bitsAllSet":"6"}}"#,
            r#"!! Error on building query. '$bitsAllSet' takes the bits as a number, or the list of their positions : { "$bitsAllSet": [1, 5] }."#,
        ),
    ]);
}

#[test]
fn an_expression_compares_columns_and_values() {
    check_each(
        r#"{"$expr":{"$gt":["$spent","$budget"]}}"#,
        [(MYSQL, "`spent` > `budget` []"), (POSTGRESQL, r#""spent" > "budget" []"#)],
    );
    for (dialect, expected) in [
        (MYSQL, "MOD(`a`, ?) = ? [2,0]"),
        // (`MOD(-10.00, 5)` is `-0.00` there, which is less than 0.)
        (Dialect::MARIADB, "(MOD(`a`, ?) + 0) = ? [2,0]"),
        (POSTGRESQL, r#"MOD(CAST("a" AS NUMERIC), CAST($1 AS NUMERIC)) = $2 [2,0]"#),
    ] {
        let json = r#"{"$expr":{"$eq":[{"$mod":["$a",2]},0]}}"#;
        assert_eq!(of(dialect, &find(json), Options::default()), expected, "{}", dialect.name);
    }
    check(&[
        (r#"{"$expr":{"$lte":["$a",5]}}"#, r#""a" <= $1 [5]"#),
        (r#"{"$expr":{"$ne":["$t.a","$t.b"]}}"#, r#""t"."a" != "t"."b" []"#),
        (
            r#"{"$expr":{"$and":[{"$gte":["$a",5]},{"$lt":[{"$add":["$a","$b",1]},100]}]}}"#,
            r#"("a" >= $1 AND (0.0 + "a" + "b" + $2) < $3) [5,1,100]"#,
        ),
        (
            r#"{"$expr":{"$or":[{"$eq":["$a",null]},{"$ne":[null,"$b"]},{"$not":[{"$lte":[{"$abs":"$b"},{"$divide":[{"$subtract":["$c",1]},{"$multiply":["$d",2]}]}]}]}]}}"#,
            r#"("a" IS NULL OR "b" IS NOT NULL OR NOT (ABS("b") <= (1.0 * (0.0 + "c" - $1) / NULLIF((1.0 * "d" * $2), 0)))) [1,2]"#,
        ),
        // A text is a value, also one which looks like a column when it is said to be none.
        (r#"{"$expr":{"$eq":["$a","x"]}}"#, r#""a" = $1 ["x"]"#),
        (r#"{"$expr":{"$eq":["$a",{"$literal":"$b"}]}}"#, r#""a" = $1 ["$b"]"#),
        // Next to columns, and among the queries of `$or`.
        (r#"{"c":1,"$expr":{"$gt":["$a","$b"]}}"#, r#""c" = $1 AND "a" > "b" [1]"#),
        (r#"{"$or":[{"$expr":{"$eq":["$a","$b"]}},{"c":1}]}"#, r#""a" = "b" OR "c" = $1 [1]"#),
        (r#"{"$nor":[{"$expr":{"$eq":["$a","$b"]}}]}"#, r#"NOT ("a" = "b") []"#),
    ]);
    // What is no comparison of columns and values is said to be none.
    for refused in [
        r#"{"$expr":{"$gt":[{"$strLenCP":"$a"},5]}}"#,
        r#"{"$expr":{"$eq":["$$NOW","$a"]}}"#,
        r#"{"$expr":{"$gt":["$a"]}}"#,
        r#"{"$expr":"$a"}"#,
        r#"{"$expr":{"$eq":["$a",[1,2]]}}"#,
    ] {
        let answer = postgres(refused);
        assert!(
            answer.starts_with("!! Error on building query. '$expr' is written for an SQL database with"),
            "{answer}"
        );
    }
}

#[test]
fn a_comment_says_nothing_about_the_rows() {
    check(&[
        (r#"{"$comment":"why","a":1}"#, r#""a" = $1 [1]"#),
        (r#"{"$comment":"why"}"#, " []"),
        // Among the operators of a column MongoDB does not take it either.
        (r#"{"a":{"$gt":1,"$comment":"x"}}"#, "!! Error on building query. Unknown Operator '$comment' found."),
        (r#"{"$or":[{"a":1,"$comment":"x"},{"b":2}]}"#, r#"("a" = $1) OR "b" = $2 [1,2]"#),
        (r#"{"$comment":"why","$or":[{"a":1},{"b":2}]}"#, r#"("a" = $1 OR "b" = $2) [1,2]"#),
    ]);
}

#[test]
fn what_no_sql_database_answers_stays_an_unknown_operator() {
    for (json, operator) in [
        (r#"{"a":{"$elemMatch":{"b":1}}}"#, "$elemMatch"),
        (r#"{"a":{"$all":[1,2]}}"#, "$all"),
        (r#"{"a":{"$size":2}}"#, "$size"),
        (r#"{"a":{"$type":"string"}}"#, "$type"),
        (r#"{"a":{"$geoWithin":{"$box":[[0,0],[1,1]]}}}"#, "$geoWithin"),
        (r#"{"a":{"$near":[1,2]}}"#, "$near"),
        (r#"{"$text":{"$search":"x"}}"#, "$text"),
        (r#"{"$where":"this.a > 1"}"#, "$where"),
        (r#"{"$jsonSchema":{"required":["a"]}}"#, "$jsonSchema"),
        (r#"{"$or":[{"$text":{"$search":"x"}},{"a":1}]}"#, "$text"),
        (r#"{"a":1,"$where":"this.a > 1"}"#, "$where"),
    ] {
        for dialect in Dialect::BUILT_IN {
            assert_eq!(
                of(dialect, &find(json), Options::default()),
                format!("!! Error on building query. Unknown Operator '{operator}' found."),
                "{} {json}",
                dialect.name
            );
        }
    }
}

#[test]
fn statements_which_write_take_the_same_conditions() {
    let conditions = find(r#"{"$nor":[{"a":null}],"b":{"$not":{"$gt":5}},"s":{"$regex":"^jo","$options":"i"}}"#);
    let Bson::Document(conditions) = conditions else { panic!("an object") };
    let removed = delete(POSTGRESQL, &doc! { "$from": "t", "$where": conditions }, Options::default());
    let removed = removed.expect("a statement");
    assert_eq!(removed.sql, r#"DELETE FROM "t" WHERE NOT ("a" IS NULL) AND NOT ("b" > $1) AND "s" ~ $2"#);
    assert_eq!(removed.values, [Bson::Int32(5), Bson::String("(?i)^jo".to_owned())]);

    // The values of what is set come first, and `null` which is set is a value.
    let changed = update(
        POSTGRESQL,
        &doc! { "$table": "t", "$set": { "a": Bson::Null, "b": 1 }, "$where": { "a": Bson::Null, "c": { "$in": [2, Bson::Null] } } },
        Options::default(),
    );
    let changed = changed.expect("a statement");
    assert_eq!(changed.sql, r#"UPDATE "t" SET "a" = $1, "b" = $2 WHERE "a" IS NULL AND ("c" IN ($3) OR "c" IS NULL)"#);
    assert_eq!(changed.values, [Bson::Null, Bson::Int32(1), Bson::Int32(2)]);
}

#[test]
fn without_inline_sql_every_value_of_a_filter_is_bound() {
    let strict = Options { allow_inline_sql: false };
    let filter = find(
        r#"{"a":{"$ne":"__:NOW()"},"$nor":[{"b":"__:1"}],"s":{"$regex":"__:x"},"$expr":{"$eq":["$c","__:2"]},"d":{"$mod":[2,0]}}"#,
    );
    assert_eq!(
        of(POSTGRESQL, &filter, strict),
        r#""a" != $1 AND NOT ("b" = $2) AND "s" ~ $3 AND "c" = $4 AND MOD(TRUNC(CAST("d" AS NUMERIC)), $5) = $6 ["__:NOW()","__:1","__:x","__:2",2,0]"#
    );
    // A column of an expression is a name, as the key of a condition is : it is quoted, not written as it is.
    let named = find(r#"{"$expr":{"$eq":["$__:c","$d"]}}"#);
    assert_eq!(of(POSTGRESQL, &named, strict), r#""__:c" = "d" []"#);
    assert_eq!(of(POSTGRESQL, &named, Options::default()), r#"c = "d" []"#);
}

#[test]
fn a_number_a_column_can_not_hold_is_told_to_be_one() {
    // PostgreSQL reads `$1` as the type of the column beside it : `1.5` would be refused as a whole number.
    check_each(
        r#"{"$expr":{"$gt":["$a",1.5]}}"#,
        [(MYSQL, "`a` > ? [1.5]"), (POSTGRESQL, r#""a" > CAST($1 AS NUMERIC) [1.5]"#)],
    );
    check(&[
        // A whole number stays one, so an index of the column is of use.
        (r#"{"$expr":{"$lt":[3000000000,"$a"]}}"#, r#"CAST($1 AS BIGINT) < "a" [3000000000]"#),
        (r#"{"$expr":{"$lt":["$a",300]}}"#, r#""a" < $1 [300]"#),
        // What the backend marked, because the column holds whole numbers of 32 bits.
        (r#"{"a":{"$gt":{"$number":1.5}}}"#, r#""a" > CAST($1 AS NUMERIC) [1.5]"#),
        (
            r#"{"a":{"$in":[1,{"$number":3000000000}],"$not":{"$between":{"$min":1,"$max":{"$number":2.5}}}}}"#,
            r#""a" IN ($1, CAST($2 AS BIGINT)) AND "a" NOT BETWEEN $3 AND CAST($4 AS NUMERIC) [1,3000000000,1,2.5]"#,
        ),
        (
            r#"{"a":{"$gt":{"$number":"x"}}}"#,
            r#"!! Error on building query. '$gt' compares with one value (a text, a number, a boolean, a date or null) : {"$number":"x"} is none."#,
        ),
        // The options of a regular expression are a part of it below `$not` too, wherever they stand.
        (
            r#"{"a":{"$not":{"$options":"i","$ne":"x","$regex":"^jo"}}}"#,
            r#"NOT ("a" != $1 AND "a" ~ $2) ["x","(?i)^jo"]"#,
        ),
        (
            r#"{"a":{"$not":{"$options":"i","$ne":"x"}}}"#,
            "!! Error on building query. Unknown Operator '$options' found.",
        ),
    ]);
}

#[test]
fn a_filter_of_many_levels_keeps_the_order_of_its_values() {
    let filter: Document = doc! {
        "status": { "$in": ["PAID", "SHIPPED"] },
        "$or": [
            { "total": { "$gte": 100, "$lt": 500 }, "coupon": Bson::Null },
            { "$and": [{ "city": { "$regex": "^Pu", "$options": "i" } }, { "$nor": [{ "blocked": true }, { "tries": { "$mod": [3, 0] } }] }] },
        ],
        "deleted_at": { "$exists": false },
    };
    for (dialect, expected) in [
        (
            MYSQL,
            r#"`status` IN (?, ?) AND ((`total` >= ? AND `total` < ? AND `coupon` IS NULL) OR (`city` REGEXP ? AND NOT (`blocked` = ? OR MOD(TRUNCATE(`tries`, 0), ?) = ?))) AND `deleted_at` IS NULL ["PAID","SHIPPED",100,500,"(?i)^Pu",true,3,0]"#,
        ),
        (
            POSTGRESQL,
            r#""status" IN ($1, $2) AND (("total" >= $3 AND "total" < $4 AND "coupon" IS NULL) OR ("city" ~ $5 AND NOT ("blocked" = $6 OR MOD(TRUNC(CAST("tries" AS NUMERIC)), $7) = $8))) AND "deleted_at" IS NULL ["PAID","SHIPPED",100,500,"(?i)^Pu",true,3,0]"#,
        ),
    ] {
        assert_eq!(of(dialect, &Bson::Document(filter.clone()), Options::default()), expected, "{}", dialect.name);
    }
}

#[test]
fn a_text_is_a_value_and_a_name_is_a_column() {
    let strict = Options { allow_inline_sql: false };
    // `~~name` is the value of another column for json-sql-builder2, `@name` a variable, and `ALL` a word of SQL.
    for (json, expected) in [
        (r#"{"password":"~~password"}"#, r#""password" = $1 ["~~password"]"#),
        (r#"{"a":{"$gt":"~~b"}}"#, r#""a" > $1 ["~~b"]"#),
        (r#"{"a":{"$in":["~~b","__:1"]}}"#, r#""a" IN ($1, $2) ["~~b","__:1"]"#),
        (r#"{"a":{"$like":"~~b%"}}"#, r#""a" LIKE $1 ["~~b%"]"#),
        (r#"{"a":{"$between":{"$min":"~~b","$max":"~~c"}}}"#, r#""a" BETWEEN $1 AND $2 ["~~b","~~c"]"#),
        (r#"{"@a":1,"ALL":2}"#, r#""@a" = $1 AND "ALL" = $2 [1,2]"#),
        // Two columns are compared with `$expr`.
        (r#"{"$expr":{"$gt":["$a","$b"]}}"#, r#""a" > "b" []"#),
    ] {
        assert_eq!(of(POSTGRESQL, &find(json), strict), expected, "{json}");
    }
    // What is written is what was sent.
    let row = doc! { "$table": "t", "$documents": { "a": "~~b", "c": "@d" } };
    let inserted = am_sql::insert(POSTGRESQL, &row, strict).expect("a statement");
    assert_eq!(inserted.sql, r#"INSERT INTO "t" ("a", "c") VALUES ($1, $2)"#);
    assert_eq!(inserted.values, [Bson::from("~~b"), Bson::from("@d")]);
    let changed = doc! { "$table": "t", "$set": { "a": "~~b" }, "$where": { "c": "~~d" } };
    let changed = update(MYSQL, &changed, strict).expect("a statement");
    assert_eq!(changed.sql, "UPDATE `t` SET `a` = ? WHERE `c` = ?");
    assert_eq!(changed.values, [Bson::from("~~b"), Bson::from("~~d")]);
}

#[test]
fn a_pattern_of_like_is_read_the_same_everywhere() {
    // `%` is any text and `_` one character : a pattern of them alone goes as it is.
    check_each(
        r#"{"a":{"$like":"B_b%"}}"#,
        [(MYSQL, r#"`a` LIKE ? ["B_b%"]"#), (POSTGRESQL, r#""a" LIKE $1 ["B_b%"]"#)],
    );
    // Behind a backslash they are themselves.
    check_each(
        r#"{"a":{"$like":"50\\% o\\_f%"}}"#,
        [(MYSQL, r#"`a` LIKE ? ESCAPE '|' ["50|% o|_f%"]"#), (POSTGRESQL, r#""a" LIKE $1 ESCAPE '|' ["50|% o|_f%"]"#)],
    );
    // A backslash before anything else is one, and so is a bracket : for a database which reads more in it, it stands
    // behind the character which says so.
    check_each(
        r#"{"a":{"$like":"C:\\dir|[x]%"}}"#,
        [
            (MYSQL, r#"`a` LIKE ? ESCAPE '|' ["C:|\\dir||[x]%"]"#),
            (POSTGRESQL, r#""a" LIKE $1 ESCAPE '|' ["C:|\\dir||[x]%"]"#),
        ],
    );
    // `$contains`, `$startsWith` and `$endsWith` take a text, not a pattern.
    check(&[
        (r#"{"a":{"$contains":"ob"}}"#, r#""a" LIKE $1 ["%ob%"]"#),
        (r#"{"a":{"$startsWith":"50%"}}"#, r#""a" LIKE $1 ESCAPE '|' ["50|%%"]"#),
        (r#"{"a":{"$endsWith":"a_b"}}"#, r#""a" LIKE $1 ESCAPE '|' ["%a|_b"]"#),
        (r#"{"a":{"$contains":""}}"#, r#""a" LIKE $1 ["%%"]"#),
        (r#"{"a":{"$not":{"$contains":"5%"}}}"#, r#""a" NOT LIKE $1 ESCAPE '|' ["%5|%%"]"#),
        (
            r#"{"a":{"$not":{"$contains":"5%","$ne":"x"}}}"#,
            r#"NOT ("a" LIKE $1 ESCAPE '|' AND "a" != $2) ["%5|%%","x"]"#,
        ),
        (r#"{"a":{"$like":5}}"#, r#"!! Error on building query. '$like' takes a text : { "$like": "Bob" }."#),
    ]);
}

#[test]
fn an_empty_text_is_a_text() {
    check(&[
        (r#"{"a":""}"#, r#""a" = $1 [""]"#),
        (r#"{"a":{"$in":["",null]}}"#, r#"("a" IN ($1) OR "a" IS NULL) [""]"#),
        (r#"{"$expr":{"$eq":["$a",""]}}"#, r#""a" = $1 [""]"#),
    ]);
}

#[test]
fn what_asks_nothing_is_left_out_or_refused_and_never_stands_alone() {
    check(&[
        // Any of no conditions is never true (as a value is never one of no values), and all of none always are.
        (r#"{"$or":[]}"#, "1 = 0 []"),
        (r#"{"$or":[],"a":1}"#, r#"1 = 0 AND "a" = $1 [1]"#),
        (r#"{"$or":[{"a":1},{"$or":[]}]}"#, r#""a" = $1 OR 1 = 0 [1]"#),
        (r#"{"$nor":[{"$or":[]}],"a":1}"#, r#"NOT (1 = 0) AND "a" = $1 [1]"#),
        (r#"{"$or":[{"$and":[{"$or":[]}]}],"b":2}"#, r#"((1 = 0)) AND "b" = $1 [2]"#),
        (r#"{"$and":[]}"#, " []"),
        (r#"{"$and":[],"$or":null}"#, " []"),
        // An empty condition is left out, wherever it stands.
        (r#"{"$and":[{"$and":[{}]},{"$nor":[{}]},{"$nor":[]},{"a":1}]}"#, r#""a" = $1 [1]"#),
        (r#"{"$or":[{},{"a":1}]}"#, r#""a" = $1 [1]"#),
        (r#"{"$or":[{}]}"#, " []"),
        (r#"{"$nor":[{"$and":[]}]}"#, " []"),
        (r#"{"$or":[{"a":1,"$nor":null}]}"#, r#"("a" = $1) [1]"#),
        // A column which stands alone would be a condition for MySQL : whether it holds a number other than zero.
        (
            r#"{"status":{}}"#,
            r#"!! Error on building query. Nothing is asked of 'status' : give it a value, or an operator ({ "$gt": 5 })."#,
        ),
        (
            r#"{"$or":[{"a":[]},{"b":1}]}"#,
            r#"!! Error on building query. Nothing is asked of 'a' : give it a value, or an operator ({ "$gt": 5 })."#,
        ),
        (
            r#"{"a":{"$gt":{}}}"#,
            "!! Error on building query. '$gt' compares with one value (a text, a number, a boolean, a date or null) : {} is none.",
        ),
        (
            r#"{"a":{"$in":[1,{"b":2}]}}"#,
            r#"!! Error on building query. '$in' compares with one value (a text, a number, a boolean, a date or null) : {"b":2} is none."#,
        ),
        (r#"{"a":{"$in":{}}}"#, r#"!! Error on building query. '$in' takes a list of values : { "$in": [1, 2] }."#),
        (
            r#"{"a":{"$between":{"$min":1}}}"#,
            r#"!! Error on building query. '$between' takes both ends of a range : { "$between": { "$min": 1, "$max": 5 } }."#,
        ),
        (r#"{"$foo":1}"#, "!! Error on building query. Unknown Operator '$foo' found."),
        (r#"{"a":1,"$size":2}"#, "!! Error on building query. Unknown Operator '$size' found."),
        (r#"{"$and":[{"$foo":1}]}"#, "!! Error on building query. Unknown Operator '$foo' found."),
        (r#"{"a":{"$and":[{"$gt":1}]}}"#, "!! Error on building query. Unknown Operator '$and' found."),
        (
            r#"{"$or":{"a":1}}"#,
            r#"!! Error on building query. '$or' takes a list of conditions : { "$or": [{ "a": 1 }, { "b": 2 }] }."#,
        ),
        (r#"{"$or":[5]}"#, r#"!! Error on building query. Every item of '$or' is a condition : { "a": 1 }."#),
    ]);
}

#[test]
fn a_regular_expression_says_the_same_in_every_database() {
    // The options in front of the expression are options.
    check_each(
        r#"{"s":{"$regex":"(?i)^ma"}}"#,
        [(MYSQL, r#"`s` REGEXP ? ["(?i)^ma"]"#), (POSTGRESQL, r#""s" ~ $1 ["(?i)^ma"]"#)],
    );
    // The ends of a word have another name in PostgreSQL.
    check_each(
        r#"{"s":{"$regex":"\\bjo\\b"}}"#,
        [(MYSQL, r#"`s` REGEXP ? ["\\bjo\\b"]"#), (POSTGRESQL, r#""s" ~ $1 ["\\yjo\\y"]"#)],
    );
    // A group which is not remembered is a group.
    check_each(
        r#"{"s":{"$regex":"^(?:jo|ja)[(?]"}}"#,
        [(MYSQL, r#"`s` REGEXP ? ["^(?:jo|ja)[(?]"]"#), (POSTGRESQL, r#""s" ~ $1 ["^(?:jo|ja)[(?]"]"#)],
    );
    check(&[
        // An expression of nothing matches every text.
        (r#"{"s":{"$regex":""}}"#, r#""s" LIKE $1 ["%"]"#),
        // A point behind a backslash, or in a list, is a point.
        (r#"{"s":{"$regex":"a\\.b[.]c."}}"#, r#""s" ~ $1 ["a\\.b[.]c[^\\n]"]"#),
        // Blanks and notes with `x`, but not in a list or behind a backslash.
        (r#"{"s":{"$regex":"a b # the start\nc[ #]d\\ e","$options":"x"}}"#, r#""s" ~ $1 ["abc[ #]d e"]"#),
        (r#"{"s":{"$regex":"[]a. ]b[[:alpha:]. ] c","$options":"x"}}"#, r#""s" ~ $1 ["[]a. ]b[[:alpha:]. ]c"]"#),
    ]);
}

#[test]
fn arithmetic_of_whole_numbers_keeps_what_is_behind_the_point() {
    check_each(
        r#"{"$expr":{"$gt":[{"$divide":["$a","$b"]},1.5]}}"#,
        [
            // A row whose `b` is zero has no value to compare : it is not returned, and fails nothing.
            (MYSQL, "(1.0 * `a` / NULLIF(`b`, 0)) > ? [1.5]"),
            (POSTGRESQL, r#"(1.0 * "a" / NULLIF("b", 0)) > CAST($1 AS NUMERIC) [1.5]"#),
        ],
    );
    check_each(
        r#"{"$expr":{"$gt":[{"$multiply":["$price",1.18]},"$budget"]}}"#,
        [(MYSQL, "(1.0 * `price` * ?) > `budget` [1.18]"), (POSTGRESQL, r#"(1.0 * "price" * $1) > "budget" [1.18]"#)],
    );
    check(&[
        (r#"{"$expr":{"$eq":[{"$divide":["$a",2]},1]}}"#, r#"(1.0 * "a" / $1) = $2 [2,1]"#),
        (r#"{"$expr":{"$eq":[{"$divide":["$a",0]},1]}}"#, r#"(1.0 * "a" / NULLIF($1, 0)) = $2 [0,1]"#),
        (r#"{"$expr":{"$eq":[{"$subtract":["$a","$b"]},1]}}"#, r#"(0.0 + "a" - "b") = $1 [1]"#),
        (
            r#"{"$expr":{"$eq":[{"$mod":["$a","$b"]},1]}}"#,
            r#"MOD(CAST("a" AS NUMERIC), NULLIF(CAST("b" AS NUMERIC), 0)) = $1 [1]"#,
        ),
        // Two numbers without a column beside them are numbers.
        (r#"{"$expr":{"$gt":[10,9]}}"#, "(0.0 + $1) > $2 [10,9]"),
        (r#"{"$expr":{"$gt":["$a",{"$abs":-5}]}}"#, r#""a" > ABS((0.0 + $1)) [-5]"#),
        (r#"{"$expr":{"$eq":[null,null]}}"#, "1 = 1 []"),
        // All of nothing are true, and none of nothing is.
        (r#"{"$expr":{"$and":[]}}"#, "1 = 1 []"),
        (r#"{"$expr":{"$or":[]}}"#, "1 = 0 []"),
        (r#"{"$expr":{"$and":{"$gt":["$a",1]}}}"#, r#"("a" > $1) [1]"#),
    ]);
}
