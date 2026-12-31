//! Every type of every SQL database, written and read back the way the APIs of a table write and read it, on real
//! servers. First the table is described the way `g.sys.system.getTableMeta` describes it ([`Meta`]) : every column in
//! its order, the kind of value it holds, the type its database names it by, whether API Maker reads and writes it,
//! its key, whether it needs a value, the length of a text. Then a row with a value of each type is inserted
//! (`insert_statement`, `insert_rows`), and a row of `null`s ;
//! both are read as values (`find_rows`), as the JSON a request is answered with and as the JSON code gets
//! (`rendered_rows`), and as rows which arrive (`stream_rows`) ; each value is changed by the id of its row
//! (`update_statement`, `update_row`), then all of them by a query (`update_many`) ; the row is found by its values
//! and removed. What is read is compared, value by value, with what the type is read as (`Case`).
//!
//! Each kind of database runs on the scratch server its variable names, and does nothing without one :
//!
//! ```sh
//! AM_TEST_MYSQL='mysql://root:scratch@127.0.0.1:33417'              # MySQL (its VECTOR from 9.0 on)
//! AM_TEST_MARIADB='mysql://root:scratch@127.0.0.1:33418'            # MariaDB (its VECTOR from 11.7 on)
//! AM_TEST_POSTGRESQL='postgres://postgres:scratch@127.0.0.1:54417/postgres'  # vectors with pgvector installed
//!     cargo test -p am-core --lib types_live
//! ```
//!
//! A type newer than the server (a `VECTOR` of MySQL 8) is left out : the version of the server is asked first, and
//! the test says what it left out. `AM_TEST_MYSQL` may name a MariaDB, as for the other
//! tests of the engines : the test of MariaDB runs on it then.

use std::sync::Arc;

use am_value::js::date::{date_of_parts, local_to_utc};
use bson::{Bson, Document, bson, doc};

use crate::app::App;
use crate::consts::{InstanceApi, InstanceApiKind};
use crate::request::AmData;

/// A column of a type, the value a request writes into it, and what it is read back as ; with a second value it is
/// changed to, and what that is read as.
struct Case {
    name: &'static str,
    ddl: &'static str,
    write: Bson,
    read: Read,
    change: Option<(Bson, Read)>,
}

/// What a value is read back as.
enum Read {
    /// This value, as JSON writes it.
    Is(Bson),
    /// A value this says is the one (a text which depends on the settings of the server).
    Like(&'static str, fn(&Bson) -> bool),
}

impl Read {
    fn check(&self, column: &str, found: &Bson, how: &str) {
        match self {
            Self::Is(expected) => assert_eq!(
                am_value::json::to_string(found),
                am_value::json::to_string(expected),
                "{column}, read {how}"
            ),
            Self::Like(said, holds) => assert!(holds(found), "{column}, read {how} : {said}, not {found:?}"),
        }
    }
}

fn case(name: &'static str, ddl: &'static str, write: Bson, read: Bson) -> Case {
    Case { name, ddl, write, read: Read::Is(read), change: None }
}

fn changed(name: &'static str, ddl: &'static str, write: Bson, read: Bson, change: Bson, after: Bson) -> Case {
    Case { name, ddl, write, read: Read::Is(read), change: Some((change, Read::Is(after))) }
}

/// A date as BSON.
fn at(millis: i64) -> Bson {
    Bson::DateTime(bson::DateTime::from_millis(millis))
}

/// The `Buffer` of JSON bytes are read as.
fn buffer(bytes: &[u8]) -> Bson {
    let data: Vec<Bson> = bytes.iter().map(|byte| Bson::Int32(i32::from(*byte))).collect();
    Bson::Document(doc! { "type": "Buffer", "data": data })
}

/// A moment with milliseconds : 2024-02-29T15:05:23.456Z.
const MOMENT: i64 = 1_709_219_123_456;
/// A moment without parts of a second : 2024-02-29T15:05:23Z.
const SECOND: i64 = 1_709_219_123_000;

/// The start of 2024-02-29 in the time zone of the process : what a date without a time is read as.
fn local_day() -> Bson {
    at(local_to_utc(date_of_parts(2024, 1, 29)))
}

/// The request of an API of the table `table` of the database `database` of an instance, as a generated API makes it.
fn request(app: &App, instance: Document, database: &str, table: &str, kind: InstanceApiKind) -> AmData {
    let mut common = crate::request::Common::of_account(Arc::new(doc! { "apiPath": "types" }));
    common.base_params = doc! { "apiPath": "types", "dbUser": database, "database": database, "collection": table };
    let engine = app.engines.of_instance(&instance).cloned().expect("the engine of the instance");
    AmData {
        common,
        kind: InstanceApi { kind, schema: false },
        schema: None,
        instance: Arc::new(instance),
        engine,
        deep_errors: Vec::new(),
        to_caller: false,
        to_code: false,
        rendered: None,
        fills: crate::instance::fills::Fills::default(),
    }
}

/// A statement of the test, as an account sends one (`plain`) : its rows, or what the server said about it.
async fn plain(app: &App, am: &AmData, sql: &str) -> Bson {
    let database = am.common.base_param("dbUser").to_owned();
    am.engine
        .plain(app, am, &database, &Bson::String(sql.to_owned()))
        .await
        .unwrap_or_else(|thrown| panic!("{sql} : {thrown:?}"))
}

/// The first value of the first row of a statement : the rows are the answer.
async fn first_value(app: &App, am: &AmData, sql: &str) -> Bson {
    let rows = plain(app, am, sql).await;
    rows.as_array()
        .and_then(|rows| rows.first())
        .and_then(Bson::as_document)
        .and_then(|row| row.values().next())
        .cloned()
        .unwrap_or_else(|| panic!("{sql} : no value in {rows:?}"))
}

/// The rows of the table, in the order of their ids, read in every way the APIs read them : as values, as the JSON of
/// an answer, as the JSON of code, as rows which arrive. All four say the same; the values are given.
async fn read_all(app: &App, am: &AmData, find: Document) -> Vec<Document> {
    let query = || doc! { "find": find.clone(), "sort": { "id": 1 } };
    let values = crate::instance::sql::find_rows(app, am, &mut query(), None, false).await.expect("the rows");
    let values: Vec<Document> = values.into_iter().filter_map(|row| row.as_document().cloned()).collect();
    let as_json =
        |rows: &[Document]| am_value::json::to_string(&Bson::Array(rows.iter().cloned().map(Bson::Document).collect()));
    let expected = as_json(&values);

    let json = crate::instance::sql::rendered_rows(app, am, &mut query(), None, false, am_value::json::raw::Form::Json)
        .await
        .expect("the rows as JSON");
    let text = String::from_utf8(json.json).expect("JSON");
    let parsed = am_value::json::parse(&text).expect("the JSON of the rows");
    assert_eq!(am_value::json::to_string(&parsed), expected, "the rows as an answer of a request");

    let tagged =
        crate::instance::sql::rendered_rows(app, am, &mut query(), None, false, am_value::json::raw::Form::Tagged)
            .await
            .expect("the rows as code gets them");
    let tagged = am_value::json::parse(&String::from_utf8(tagged.json).expect("JSON")).expect("tagged JSON");
    let of_code = am_sandbox::value::read(tagged);
    assert_eq!(am_value::json::to_string(&of_code), expected, "the rows as code gets them");

    // As they arrive : as values, and as the JSON an answer or code gets, which a driver can write itself.
    let mut streamed = Vec::new();
    for form in [None, Some(am_value::json::raw::Form::Json), Some(am_value::json::raw::Form::Tagged)] {
        let made = crate::instance::sql::stream_rows(app, am, &mut query(), None, false, form).await;
        let mut found = Vec::new();
        match made.expect("a stream") {
            crate::rows::Arriving::Values(mut bunches) => loop {
                let bunch = bunches.next().await.expect("a bunch");
                if bunch.is_empty() {
                    break;
                }
                found.extend(bunch);
            },
            crate::rows::Arriving::Written(mut bunches, of) => loop {
                assert_eq!(Some(of), form);
                let bunch = bunches.next().await.expect("a bunch");
                if bunch.ends.is_empty() {
                    break;
                }
                let row = |text: &[u8]| am_value::json::parse(&String::from_utf8_lossy(text)).expect("a row as JSON");
                let is_tagged = of == am_value::json::raw::Form::Tagged;
                found.extend(
                    bunch.rows().map(row).map(|row| if is_tagged { am_sandbox::value::read(row) } else { row }),
                );
            },
        }
        assert_eq!(
            am_value::json::to_string(&Bson::Array(found.clone())),
            expected,
            "the rows as they arrive, {form:?}"
        );
        if form.is_none() {
            streamed = found;
        }
    }
    assert_eq!(streamed.len(), values.len());
    values
}

/// What every kind does with its cases : the table is made by `ddl` (its columns after `id`), rows are written and
/// read every way, values changed and the rows found and removed. `more` runs on the made table before it is
/// removed.
/// What `getTableMeta` answers for the table of the cases (`id`, then a column per case) : what each column is told
/// as. The kinds are the ones of the Node.js backend, which the schemas of the tables are written with : a few are
/// not the kind of the values a column holds (written down where they are), and stay so, as a schema written of
/// them checks what is sent so.
struct Meta {
    /// The kind of value of each column (`Number`, `String`, `Date`, `Boolean`, `Array`).
    kind: fn(&str) -> &'static str,
    /// The columns after the ones of the cases.
    more: &'static [&'static str],
    /// The columns API Maker does not read and write.
    unsupported: &'static [&'static str],
    /// The columns besides `id` which need a value.
    required: &'static [&'static str],
    /// The longest text of each column of texts, in characters.
    lengths: &'static [(&'static str, i64)],
    /// The columns whose length counts no characters (bytes, large objects) : no longest text.
    not_counted: &'static [&'static str],
}

/// The table of the cases as `getTableMeta` describes it : the catalog of its database, without what is its own
/// business ([`super::catalog::NOT_ANSWERED`]), as the system API answers.
async fn meta_of_every_type(app: &App, am: &AmData, cases: &[Case], meta: &Meta) {
    let (database, table) = (am.common.base_param("dbUser"), am.common.base_param("collection"));
    let mut fields = am
        .engine
        .catalog()
        .fields(app, am, database, table)
        .await
        .unwrap_or_else(|thrown| panic!("the fields of {table} : {thrown:?}"));
    for field in &mut fields {
        for name in super::catalog::NOT_ANSWERED {
            field.remove(name);
        }
    }
    let names: Vec<&str> = fields.iter().map(|field| field.get_str("name").unwrap_or_default()).collect();
    let mut expected = vec!["id"];
    expected.extend(cases.iter().map(|case| case.name));
    expected.extend(meta.more);
    assert_eq!(names, expected, "the columns of {table}, in their order");
    // Every column is looked at, and what is wrong with each is said at once.
    let mut wrong = Vec::new();
    for field in &fields {
        let name = field.get_str("name").unwrap_or_default();
        let mut check = |holds: bool, what: &str| {
            if !holds {
                wrong.push(format!("{name} : {what} : {field}"));
            }
        };
        check(field.get_str("type").ok() == Some((meta.kind)(name)), &format!("not {}", (meta.kind)(name)));
        check(field.get_str("originalDBType").is_ok_and(|said| !said.is_empty()), "no type of its database");
        let supported = !meta.unsupported.contains(&name);
        check(field.get_bool("isDBTypeSupportedByAM").ok() == Some(supported), "whether API Maker reads it");
        check(field.get_bool("isPrimaryKey").ok() == (name == "id").then_some(true), "its key");
        check(!field.contains_key("isAutoIncrementByDB"), "numbered by nobody");
        let required = name == "id" || meta.required.contains(&name);
        let said = field.get_document("validations").ok().and_then(|validations| validations.get_bool("required").ok());
        check(said == required.then_some(true), "whether it needs a value");
        let longest = field
            .get_document("validations")
            .ok()
            .and_then(|validations| validations.get("maxLength"))
            .map(am_value::js::value::to_number);
        if let Some((_, length)) = meta.lengths.iter().find(|(column, _)| *column == name) {
            #[expect(clippy::cast_precision_loss, reason = "a length of a few characters")]
            let length = *length as f64;
            check(longest == Some(length), &format!("its longest text is {length}"));
        }
        if meta.not_counted.contains(&name) {
            check(longest.is_none(), "its length counts no characters");
        }
        // What is the business of the catalog alone is not answered.
        check(super::catalog::NOT_ANSWERED.iter().all(|hidden| !field.contains_key(hidden)), "answers too much");
    }
    assert!(wrong.is_empty(), "getTableMeta of {table} :\n{}", wrong.join("\n"));
}

async fn round_trip(
    app: &App,
    template: &AmData,
    cases: &[Case],
    meta: &Meta,
    made: impl Fn(&str) -> Vec<String>,
    gone: &str,
) {
    let columns: Vec<String> = cases.iter().map(|case| case.ddl.to_owned()).collect();
    let am_of = |kind| {
        let mut am = request(
            app,
            (*template.instance).clone(),
            template.common.base_param("dbUser"),
            template.common.base_param("collection"),
            kind,
        );
        am.common.base_params = template.common.base_params.clone();
        am
    };
    for sql in made(&columns.join(", ")) {
        plain(app, &am_of(InstanceApiKind::GetAll), &sql).await;
    }
    meta_of_every_type(app, &am_of(InstanceApiKind::GetAll), cases, meta).await;

    // A row with a value of each type, and a row of `null`s.
    let mut full = doc! { "id": 1 };
    let mut empty = doc! { "id": 2 };
    for case in cases {
        full.insert(case.name, case.write.clone());
        empty.insert(case.name, Bson::Null);
    }
    for row in [full, empty] {
        let mut am = am_of(InstanceApiKind::BulkInsert);
        let row = Bson::Document(row);
        let insert = crate::instance::sql::insert_statement(app, &am, &row, false)
            .await
            .unwrap_or_else(|thrown| panic!("the insert of {row} : {thrown:?}"));
        crate::instance::sql::insert_rows(app, &mut am, &insert, &row)
            .await
            .unwrap_or_else(|thrown| panic!("the insert of {row} : {thrown:?}"));
    }

    let rows = read_all(app, &am_of(InstanceApiKind::GetAll), doc! {}).await;
    assert_eq!(rows.len(), 2, "{rows:?}");
    for case in cases {
        let found = rows[0].get(case.name).unwrap_or_else(|| panic!("{} is read : {:?}", case.name, rows[0]));
        case.read.check(case.name, found, "after the insert");
        assert_eq!(rows[1].get(case.name), Some(&Bson::Null), "{} of the row of nulls", case.name);
    }

    // Each value changed by the id of its row.
    let mut all = Document::new();
    for case in cases {
        let Some((change, after)) = &case.change else { continue };
        let mut am = am_of(InstanceApiKind::UpdateById);
        let columns = doc! { case.name: change.clone() };
        let (statement, _) =
            crate::instance::sql::update_statement(app, &am, Some("id"), &Bson::Int32(1), &columns, None)
                .await
                .unwrap_or_else(|thrown| panic!("the update of {} : {thrown:?}", case.name));
        crate::instance::sql::update_row(app, &mut am, &statement)
            .await
            .unwrap_or_else(|thrown| panic!("the update of {} : {thrown:?}", case.name));
        let row = read_all(app, &am_of(InstanceApiKind::GetById), doc! { "id": 1 }).await;
        after.check(case.name, row[0].get(case.name).expect("the column"), "after its update by id");
        all.insert(case.name, case.write.clone());
    }

    // Every value back to the first one, by a query.
    if !all.is_empty() {
        let mut am = am_of(InstanceApiKind::UpdateMany);
        let changed = crate::instance::sql::update_many(app, &mut am, &Bson::Document(all), &bson!({ "id": 1 }))
            .await
            .unwrap_or_else(|thrown| panic!("the update of many : {thrown:?}"));
        assert!(changed <= 1, "{changed}");
        let row = read_all(app, &am_of(InstanceApiKind::Query), doc! { "id": { "$in": [1] } }).await;
        for case in cases.iter().filter(|case| case.change.is_some()) {
            case.read.check(case.name, row[0].get(case.name).expect("the column"), "after the update of many");
        }
    }

    // The rows are removed.
    let mut am = am_of(InstanceApiKind::QueryDelete);
    crate::instance::sql::delete_many(app, &mut am, &bson!({ "id": { "$in": [1, 2] } })).await.expect("the rows go");
    assert!(read_all(app, &am_of(InstanceApiKind::GetAll), doc! {}).await.is_empty());
    plain(app, &am_of(InstanceApiKind::GetAll), gone).await;
    let kind = template.instance.get_str("type").unwrap_or_default();
    let changed = cases.iter().filter(|case| case.change.is_some()).count();
    eprintln!("{kind} : {} types written, read and found, {changed} of them changed", cases.len());
}

/// The numbers of an `f32` as JSON writes them when it is read as a double.
fn float(number: f32) -> Bson {
    Bson::Double(f64::from(number))
}

/// The cases of MySQL and MariaDB : what both have, and what each has of its own.
fn mysql_family_cases(mariadb: bool, vectors: bool) -> Vec<Case> {
    let ring = bson!([{ "x": 0, "y": 0 }, { "x": 1, "y": 0 }, { "x": 1, "y": 1 }, { "x": 0, "y": 0 }]);
    let line = bson!([{ "x": 1, "y": 2 }, { "x": 3, "y": 4 }]);
    let mut cases = vec![
        changed("c_tinyint", "`c_tinyint` TINYINT", bson!(7), bson!(7), bson!(-8), bson!(-8)),
        case("c_smallint", "`c_smallint` SMALLINT", bson!(-300), bson!(-300)),
        case("c_mediumint", "`c_mediumint` MEDIUMINT", bson!(70_000), bson!(70_000)),
        case("c_int", "`c_int` INT", bson!(2_147_483_647), bson!(2_147_483_647)),
        case("c_unsigned", "`c_unsigned` INT UNSIGNED", bson!(4_294_967_295_i64), bson!(4_294_967_295_i64)),
        case("c_bigint", "`c_bigint` BIGINT", bson!(9_007_199_254_740_991_i64), bson!(9_007_199_254_740_991_i64)),
        changed("c_bit", "`c_bit` BIT(8)", buffer(&[5]), buffer(&[5]), buffer(&[3]), buffer(&[3])),
        changed("c_boolean", "`c_boolean` BOOLEAN", bson!(true), bson!(1), bson!(false), bson!(0)),
        changed("c_decimal", "`c_decimal` DECIMAL(10,2)", bson!("12.50"), bson!("12.50"), bson!(3.5), bson!("3.50")),
        case("c_float", "`c_float` FLOAT", bson!(1.5), bson!(1.5)),
        case("c_double", "`c_double` DOUBLE", bson!(12_500_000_000.25), bson!(12_500_000_000.25)),
        case("c_date", "`c_date` DATE", bson!("2024-02-29"), local_day()),
        changed("c_datetime", "`c_datetime` DATETIME(3)", at(MOMENT), at(MOMENT), at(SECOND), at(SECOND)),
        case("c_timestamp", "`c_timestamp` TIMESTAMP(3) NULL", at(MOMENT), at(MOMENT)),
        case("c_time", "`c_time` TIME", bson!("10:20:30"), bson!("10:20:30")),
        case("c_year", "`c_year` YEAR", bson!(2024), bson!(2024)),
        case("c_char", "`c_char` CHAR(3)", bson!("abc"), bson!("abc")),
        changed(
            "c_varchar",
            "`c_varchar` VARCHAR(40)",
            bson!("héllo ✓ 'it''s' \"q\" \\ ?"),
            bson!("héllo ✓ 'it''s' \"q\" \\ ?"),
            bson!("[not a list]"),
            bson!("[not a list]"),
        ),
        case("c_tinytext", "`c_tinytext` TINYTEXT", bson!("tiny"), bson!("tiny")),
        changed(
            "c_text",
            "`c_text` TEXT",
            bson!("text"),
            bson!("text"),
            bson!("{\"not\":\"an object\"}"),
            bson!("{\"not\":\"an object\"}"),
        ),
        case("c_mediumtext", "`c_mediumtext` MEDIUMTEXT", bson!("medium"), bson!("medium")),
        case("c_longtext", "`c_longtext` LONGTEXT", bson!("long"), bson!("long")),
        case("c_enum", "`c_enum` ENUM('a','b')", bson!("b"), bson!("b")),
        case("c_set", "`c_set` SET('a','b','c')", bson!("a,c"), bson!("a,c")),
        case("c_binary", "`c_binary` BINARY(4)", buffer(&[1, 2, 3, 4]), buffer(&[1, 2, 3, 4])),
        changed(
            "c_varbinary",
            "`c_varbinary` VARBINARY(10)",
            buffer(&[0, 255]),
            buffer(&[0, 255]),
            bson!(r#"{"type":"Buffer","data":[7,7]}"#),
            buffer(&[7, 7]),
        ),
        case("c_tinyblob", "`c_tinyblob` TINYBLOB", buffer(&[1]), buffer(&[1])),
        case("c_blob", "`c_blob` BLOB", buffer(&[9, 8, 7]), buffer(&[9, 8, 7])),
        case("c_mediumblob", "`c_mediumblob` MEDIUMBLOB", buffer(&[2, 3]), buffer(&[2, 3])),
        case("c_longblob", "`c_longblob` LONGBLOB", buffer(&[4]), buffer(&[4])),
        changed(
            "c_geometry",
            "`c_geometry` GEOMETRY",
            bson!({ "type": "Point", "coordinates": [1, 2] }),
            bson!({ "x": 1, "y": 2 }),
            bson!({ "type": "LineString", "coordinates": [[1, 2], [3, 4]] }),
            line.clone(),
        ),
        changed(
            "c_point",
            "`c_point` POINT",
            bson!({ "x": 1.5, "y": -2 }),
            bson!({ "x": 1.5, "y": -2 }),
            bson!(r#"{"type":"Point","coordinates":[3,4]}"#),
            bson!({ "x": 3, "y": 4 }),
        ),
        case("c_linestring", "`c_linestring` LINESTRING", line.clone(), line.clone()),
        case("c_polygon", "`c_polygon` POLYGON", bson!([ring.clone()]), bson!([ring.clone()])),
        case("c_multipoint", "`c_multipoint` MULTIPOINT", line.clone(), line.clone()),
        case(
            "c_multilinestring",
            "`c_multilinestring` MULTILINESTRING",
            bson!([line.clone(), ring.clone()]),
            bson!([line.clone(), ring.clone()]),
        ),
        case("c_multipolygon", "`c_multipolygon` MULTIPOLYGON", bson!([[ring.clone()]]), bson!([[ring]])),
        case(
            "c_collection",
            "`c_collection` GEOMETRYCOLLECTION",
            bson!({ "type": "GeometryCollection", "geometries": [
                { "type": "Point", "coordinates": [1, 2] },
                { "type": "LineString", "coordinates": [[1, 2], [3, 4]] },
            ] }),
            bson!([{ "x": 1, "y": 2 }, line]),
        ),
        // A point of the system 4326 : its longitude, then its latitude.
        Case {
            name: "c_located",
            ddl: if mariadb { "`c_located` POINT REF_SYSTEM_ID=4326" } else { "`c_located` POINT SRID 4326" },
            write: bson!({ "type": "Point", "coordinates": [20, 10] }),
            read: Read::Is(bson!({ "x": 20, "y": 10 })),
            change: Some((bson!({ "x": 21.5, "y": 11 }), Read::Is(bson!({ "x": 21.5, "y": 11 })))),
        },
    ];
    let document = bson!({ "a": [1, { "b": null }], "c": "x" });
    if mariadb {
        // JSON is a `LONGTEXT` of MariaDB : read as the text it keeps.
        cases.push(changed(
            "c_json",
            "`c_json` JSON",
            document,
            bson!(r#"{"a":[1,{"b":null}],"c":"x"}"#),
            bson!([1, "two"]),
            bson!(r#"[1,"two"]"#),
        ));
        cases.push(case(
            "c_uuid",
            "`c_uuid` UUID",
            bson!("123e4567-e89b-12d3-a456-426614174000"),
            bson!("123e4567-e89b-12d3-a456-426614174000"),
        ));
        cases.push(case("c_inet4", "`c_inet4` INET4", bson!("10.0.0.1"), bson!("10.0.0.1")));
        cases.push(case("c_inet6", "`c_inet6` INET6", bson!("2001:db8::1"), bson!("2001:db8::1")));
    } else {
        cases.push(changed(
            "c_json",
            "`c_json` JSON",
            document.clone(),
            document,
            bson!([1, "two", { "three": 3 }]),
            bson!([1, "two", { "three": 3 }]),
        ));
    }
    if vectors {
        cases.push(changed(
            "c_vector",
            "`c_vector` VECTOR(3)",
            bson!([1.5, 2, 3]),
            bson!([1.5, 2, 3]),
            bson!("[4, 5, 0.1]"),
            Bson::Array(vec![bson!(4), bson!(5), float(0.1)]),
        ));
    }
    cases
}

/// The version of a server of MySQL or MariaDB : its kind and its first two numbers.
async fn mysql_version(app: &App, am: &AmData) -> (bool, u32, u32) {
    let version = am_value::js::value::to_text(&first_value(app, am, "SELECT VERSION() AS v").await);
    let mut numbers = version.split(['.', '-']).filter_map(|part| part.parse::<u32>().ok());
    (version.contains("MariaDB"), numbers.next().unwrap_or(0), numbers.next().unwrap_or(0))
}

async fn mysql_family(server: &str) {
    let (app, _root) = crate::testing::app().await;
    let database = format!("am_types_{}", std::process::id());
    let probe = request(
        &app,
        doc! { "name": "types", "type": "MYSQL_DB", "connectionStringForTesting": server },
        "mysql",
        "x",
        InstanceApiKind::GetAll,
    );
    let (mariadb, major, minor) = mysql_version(&app, &probe).await;
    let kind = if mariadb { "MARIA_DB" } else { "MYSQL_DB" };
    let vectors = if mariadb { (major, minor) >= (11, 7) } else { major >= 9 };
    if !vectors {
        eprintln!("{kind} {major}.{minor} has no VECTOR : its case is left out");
    }
    let instance = doc! { "name": "types", "type": kind, "connectionStringForTesting": server };
    let template = request(&app, instance, &database, "items", InstanceApiKind::GetAll);
    let cases = mysql_family_cases(mariadb, vectors);
    let made = |columns: &str| {
        vec![
            format!("DROP DATABASE IF EXISTS `{database}`"),
            format!("CREATE DATABASE `{database}`"),
            format!("CREATE TABLE `{database}`.`items` (`id` INT PRIMARY KEY, {columns})"),
        ]
    };
    let meta = Meta {
        kind: |column| match column {
            "id" | "c_tinyint" | "c_smallint" | "c_mediumint" | "c_int" | "c_unsigned" | "c_bigint" | "c_decimal"
            | "c_float" | "c_double" | "c_year" => "Number",
            // A BOOLEAN of MySQL is a TINYINT ; a BIT is a number for the Node.js backend, its values are bytes.
            "c_boolean" | "c_bit" => "Number",
            "c_date" | "c_datetime" | "c_timestamp" => "Date",
            "c_vector" => "Array",
            _ => "String",
        },
        more: &[],
        unsupported: &[],
        required: &[],
        lengths: &[("c_char", 3), ("c_varchar", 40), ("c_tinytext", 255), ("c_text", 65_535)],
        not_counted: &["c_binary", "c_varbinary", "c_tinyblob", "c_blob", "c_mediumblob", "c_longblob"],
    };
    Box::pin(round_trip(&app, &template, &cases, &meta, made, &format!("DROP DATABASE `{database}`"))).await;
}

#[tokio::test]
async fn on_a_server_every_type_of_mysql_is_written_and_read_back() {
    let Ok(server) = std::env::var("AM_TEST_MYSQL") else { return };
    crate::boxed(mysql_family(&server)).await;
}

#[tokio::test]
async fn on_a_server_every_type_of_mariadb_is_written_and_read_back() {
    let Ok(server) = std::env::var("AM_TEST_MARIADB") else { return };
    crate::boxed(mysql_family(&server)).await;
}

#[tokio::test]
async fn on_a_server_every_type_of_postgresql_is_written_and_read_back() {
    let Ok(server) = std::env::var("AM_TEST_POSTGRESQL") else { return };
    let (app, _root) = crate::testing::app().await;
    let schema = format!("am_types_{}", std::process::id());
    let instance = doc! { "name": "types", "type": "POSTGRE_SQL_DB", "connectionStringForTesting": &server };
    let template = request(&app, instance, "postgres", &format!("{schema}.items"), InstanceApiKind::GetAll);
    // pgvector, where the server has it.
    let vectors = template
        .engine
        .plain(&app, &template, "postgres", &bson!("CREATE EXTENSION IF NOT EXISTS vector"))
        .await
        .is_ok();
    if !vectors {
        eprintln!("this PostgreSQL has no pgvector : its cases are left out");
    }
    let version = am_value::js::value::to_text(&first_value(&app, &template, "SHOW server_version_num").await);
    let multiranges = version.parse::<u32>().unwrap_or(0) >= 140_000;
    let text = |value: &str| bson!(value);
    let mut cases = vec![
        case("c_smallint", "c_smallint smallint", bson!(7), bson!(7)),
        case("c_integer", "c_integer integer", bson!(-5), bson!(-5)),
        case("c_bigint", "c_bigint bigint", bson!(9_007_199_254_740_991_i64), bson!(9_007_199_254_740_991_i64)),
        changed("c_numeric", "c_numeric numeric(10,2)", bson!("12.50"), bson!("12.50"), bson!(3.5), bson!("3.50")),
        Case {
            name: "c_money",
            ddl: "c_money money",
            write: bson!("12.34"),
            read: Read::Like("the amount, written by the server", |found| {
                found.as_str().is_some_and(|text| text.ends_with("12.34"))
            }),
            change: None,
        },
        case("c_real", "c_real real", bson!(1.5), bson!(1.5)),
        case("c_double", "c_double double precision", bson!(12_500_000_000.25), bson!(12_500_000_000.25)),
        changed("c_boolean", "c_boolean boolean", bson!(true), bson!(true), bson!(false), bson!(false)),
        case("c_varchar", "c_varchar varchar(40)", text("héllo ✓ 'q' \"q\" \\"), text("héllo ✓ 'q' \"q\" \\")),
        case("c_char", "c_char char(3)", text("abc"), text("abc")),
        changed("c_text", "c_text text", text("text"), text("text"), text("[1,2]"), text("[1,2]")),
        changed(
            "c_bytea",
            "c_bytea bytea",
            buffer(&[222, 173, 190, 239]),
            buffer(&[222, 173, 190, 239]),
            bson!(r#"{"type":"Buffer","data":[1]}"#),
            buffer(&[1]),
        ),
        case("c_bit", "c_bit bit(4)", text("1010"), text("1010")),
        case("c_varbit", "c_varbit bit varying(8)", text("101"), text("101")),
        case("c_date", "c_date date", text("2024-02-29"), local_day()),
        case("c_time", "c_time time", text("10:20:30"), text("10:20:30")),
        case("c_timetz", "c_timetz time with time zone", text("10:20:30+05:30"), text("10:20:30+05:30")),
        changed("c_timestamp", "c_timestamp timestamp(3)", at(MOMENT), at(MOMENT), at(SECOND), at(SECOND)),
        case("c_timestamptz", "c_timestamptz timestamptz(3)", at(MOMENT), at(MOMENT)),
        changed(
            "c_interval",
            "c_interval interval",
            bson!({ "days": 1, "hours": 2, "minutes": 3 }),
            bson!({ "days": 1, "hours": 2, "minutes": 3 }),
            text("3 days 04:05:06.5"),
            bson!({ "days": 3, "hours": 4, "minutes": 5, "seconds": 6, "milliseconds": 500 }),
        ),
        changed(
            "c_json",
            "c_json json",
            bson!({ "a": [1, { "b": null }], "c": "x" }),
            bson!({ "a": [1, { "b": null }], "c": "x" }),
            bson!([1, "two"]),
            bson!([1, "two"]),
        ),
        changed(
            "c_jsonb",
            "c_jsonb jsonb",
            bson!({ "a": 1, "bb": [true, null] }),
            bson!({ "a": 1, "bb": [true, null] }),
            bson!([1, { "x": "y" }]),
            bson!([1, { "x": "y" }]),
        ),
        case("c_xml", "c_xml xml", text("<a>1</a>"), text("<a>1</a>")),
        case(
            "c_uuid",
            "c_uuid uuid",
            text("a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11"),
            text("a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11"),
        ),
        case("c_inet", "c_inet inet", text("10.0.0.1/24"), text("10.0.0.1/24")),
        case("c_cidr", "c_cidr cidr", text("10.0.0.0/24"), text("10.0.0.0/24")),
        case("c_macaddr", "c_macaddr macaddr", text("08:00:2b:01:02:03"), text("08:00:2b:01:02:03")),
        case("c_macaddr8", "c_macaddr8 macaddr8", text("08:00:2b:01:02:03:04:05"), text("08:00:2b:01:02:03:04:05")),
        changed(
            "c_point",
            "c_point point",
            bson!({ "x": 1, "y": -2.5 }),
            bson!({ "x": 1, "y": -2.5 }),
            text("(3,4)"),
            bson!({ "x": 3, "y": 4 }),
        ),
        case("c_line", "c_line line", text("{1,-1,0}"), text("{1,-1,0}")),
        case("c_lseg", "c_lseg lseg", text("[(0,0),(1,1)]"), text("[(0,0),(1,1)]")),
        case("c_box", "c_box box", text("(1,1),(0,0)"), text("(1,1),(0,0)")),
        case("c_path", "c_path path", text("((0,0),(1,1),(1,0))"), text("((0,0),(1,1),(1,0))")),
        case("c_polygon", "c_polygon polygon", text("((0,0),(1,1),(1,0))"), text("((0,0),(1,1),(1,0))")),
        changed(
            "c_circle",
            "c_circle circle",
            bson!({ "x": 1, "y": 2, "radius": 3 }),
            bson!({ "x": 1, "y": 2, "radius": 3 }),
            text("<(4,5),6>"),
            bson!({ "x": 4, "y": 5, "radius": 6 }),
        ),
        case("c_int4range", "c_int4range int4range", text("[1,5)"), text("[1,5)")),
        case("c_int8range", "c_int8range int8range", text("[1,5)"), text("[1,5)")),
        case("c_numrange", "c_numrange numrange", text("[1.5,2.5)"), text("[1.5,2.5)")),
        case(
            "c_tsrange",
            "c_tsrange tsrange",
            text("[\"2024-01-01 00:00:00\",\"2024-01-02 00:00:00\")"),
            text("[\"2024-01-01 00:00:00\",\"2024-01-02 00:00:00\")"),
        ),
        Case {
            name: "c_tstzrange",
            ddl: "c_tstzrange tstzrange",
            write: text("[2024-01-01 00:00:00+00,2024-01-02 00:00:00+00)"),
            read: Read::Like("the range, in the time zone of the session", |found| {
                found.as_str().is_some_and(|text| text.starts_with("[\"2024-01-01"))
            }),
            change: None,
        },
        case("c_daterange", "c_daterange daterange", text("[2024-01-01,2024-01-02)"), text("[2024-01-01,2024-01-02)")),
        case("c_tsvector", "c_tsvector tsvector", text("a fat cat"), text("'a' 'cat' 'fat'")),
        case("c_tsquery", "c_tsquery tsquery", text("fat & cat"), text("'fat' & 'cat'")),
        case("c_pg_lsn", "c_pg_lsn pg_lsn", text("16/B374D848"), text("16/B374D848")),
        changed(
            "c_int_array",
            "c_int_array integer[]",
            bson!([1, 2, 3]),
            bson!([1, 2, 3]),
            bson!([[1, 2], [3, 4]]),
            bson!([[1, 2], [3, 4]]),
        ),
        changed(
            "c_text_array",
            "c_text_array text[]",
            bson!(["a", "b c", "d\"e"]),
            bson!(["a", "b c", "d\"e"]),
            text("{x,y}"),
            bson!(["x", "y"]),
        ),
        case("c_bool_array", "c_bool_array boolean[]", bson!([true, false, null]), bson!([true, false, null])),
        changed(
            "c_jsonb_array",
            "c_jsonb_array jsonb[]",
            bson!([{ "a": 1 }, [2, "three"]]),
            bson!([{ "a": 1 }, [2, "three"]]),
            bson!([{ "b": [null] }]),
            bson!([{ "b": [null] }]),
        ),
        case("c_bytea_array", "c_bytea_array bytea[]", bson!([buffer(&[1, 2]), null]), bson!([buffer(&[1, 2]), null])),
    ];
    if multiranges {
        cases.push(case(
            "c_int4multirange",
            "c_int4multirange int4multirange",
            text("{[1,5),[7,9)}"),
            text("{[1,5),[7,9)}"),
        ));
        cases.push(case("c_pg_snapshot", "c_pg_snapshot pg_snapshot", text("10:20:10,14,15"), text("10:20:10,14,15")));
    }
    if vectors {
        cases.push(changed(
            "c_vector",
            "c_vector vector(3)",
            bson!([1.5, 2, 3]),
            bson!([1.5, 2, 3]),
            text("[4,5,6]"),
            bson!([4, 5, 6]),
        ));
        cases.push(case("c_halfvec", "c_halfvec halfvec(3)", bson!([0.5, 1, 2]), bson!([0.5, 1, 2])));
        cases.push(changed(
            "c_sparsevec",
            "c_sparsevec sparsevec(5)",
            bson!([1.5, 0, 2, 0, 0]),
            bson!({ "dimensions": 5, "indices": [0, 2], "values": [1.5, 2] }),
            bson!({ "dimensions": 5, "indices": [4], "values": [7] }),
            bson!({ "dimensions": 5, "indices": [4], "values": [7] }),
        ));
        cases.push(case(
            "c_vector_array",
            "c_vector_array vector(2)[]",
            bson!([[1, 2], [3, 4]]),
            bson!([[1, 2], [3, 4]]),
        ));
    }
    let made = |columns: &str| {
        vec![
            format!("DROP SCHEMA IF EXISTS {schema} CASCADE"),
            format!("CREATE SCHEMA {schema}"),
            format!("CREATE TABLE {schema}.items (id integer PRIMARY KEY, {columns})"),
        ]
    };
    let meta = Meta {
        kind: |column| match column {
            "id" | "c_smallint" | "c_integer" | "c_bigint" | "c_numeric" | "c_real" | "c_double" => "Number",
            // `bit` and `money` are numbers : a string of bits, and an amount written as a text with its currency.
            "c_bit" | "c_money" => "Number",
            "c_boolean" => "Boolean",
            // A time of day is a date for the Node.js backend.
            "c_date" | "c_time" | "c_timetz" | "c_timestamp" | "c_timestamptz" => "Date",
            "c_int_array" | "c_text_array" | "c_bool_array" | "c_jsonb_array" | "c_bytea_array" | "c_vector"
            | "c_halfvec" | "c_vector_array" => "Array",
            _ => "String",
        },
        more: &[],
        unsupported: &[],
        required: &[],
        lengths: &[("c_char", 3), ("c_varchar", 40)],
        not_counted: &["c_bytea", "c_text", "c_json", "c_jsonb", "c_interval"],
    };
    Box::pin(round_trip(&app, &template, &cases, &meta, made, &format!("DROP SCHEMA {schema} CASCADE"))).await;
}
