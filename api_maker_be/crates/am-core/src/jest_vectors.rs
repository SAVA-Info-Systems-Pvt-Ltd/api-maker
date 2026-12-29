//! The scenarios of the jest tests of the Node.js backend (`npm run test-algo`), replayed on what this crate does in
//! place of the algorithms they test.
//!
//! Every call a jest test makes to a method of an algorithm (`algorithms/**`) was written down with what the method
//! gave back, and the calls of the methods replayed here are kept (`tests/data/jest/<Algorithm>.jsonl`, recorded
//! from the Node.js edition). Each test below gives the arguments of every call
//! to the function of this crate which does the same work, and compares what it gives with what the method of
//! the Node.js backend gave, as JSON (with marks for what JSON has not : `decoded` below reads them).
//!
//! A call this crate is known to answer otherwise is listed with the reason, in the test of its algorithm.

use std::fmt::Write as _;

use bson::{Bson, Document, doc};

/// One recorded call.
struct Call {
    /// The method.
    method: String,
    /// The arguments as they were given.
    args: Vec<Bson>,
    /// The arguments after the call, when the method changed one.
    after: Option<Vec<Bson>>,
    /// What it gave back.
    result: Option<Bson>,
    /// The message of what it threw.
    error: Option<String>,
    /// What it threw when it was no error (a list of errors of an answer).
    thrown: Option<Bson>,
    /// The line, to show.
    line: String,
}

/// The calls recorded for an algorithm.
fn calls(name: &str) -> Vec<Call> {
    let path = format!("{}/tests/data/jest/{name}.jsonl", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path} : {error}"));
    text.lines()
        .filter(|line| !line.is_empty())
        .map(|line| {
            let Ok(Bson::Document(call)) = am_value::json::parse(line) else { panic!("a call is an object : {line}") };
            let list = |name: &str| match call.get(name) {
                Some(Bson::Array(items)) => Some(items.iter().map(decoded).collect::<Vec<_>>()),
                _ => None,
            };
            Call {
                method: call.get_str("f").unwrap_or_default().to_owned(),
                args: list("a").unwrap_or_default(),
                after: list("m"),
                result: call.get("r").map(decoded),
                error: call.get_str("e").ok().map(str::to_owned),
                thrown: call.get("ev").map(decoded),
                line: line.chars().take(600).collect(),
            }
        })
        .collect()
}

/// A recorded value, with what its marks stand for.
fn decoded(value: &Bson) -> Bson {
    match value {
        Bson::Document(object) => {
            if object.len() == 1 && object.contains_key("$u") {
                return Bson::Undefined;
            }
            if object.len() == 1
                && let Some(date) = object.get("$date")
            {
                return match date {
                    Bson::String(text) => am_value::js::date::parse(text)
                        .map_or(Bson::Null, |millis| Bson::DateTime(bson::DateTime::from_millis(millis))),
                    _ => Bson::Null,
                };
            }
            if object.len() == 1
                && let Ok(hex) = object.get_str("$oid")
            {
                return bson::oid::ObjectId::parse_str(hex).map_or(Bson::Null, Bson::ObjectId);
            }
            if object.len() == 2
                && let (Ok(pattern), Ok(flags)) = (object.get_str("$regex"), object.get_str("$flags"))
            {
                // A RegExp of JavaScript, as the driver of MongoDB sends it (`g` as `s`) : the form this crate keeps.
                return am_value::js::value::js_regex(pattern, flags);
            }
            if object.len() == 1
                && let Ok(number) = object.get_str("$num")
            {
                return Bson::Double(match number {
                    "NaN" => f64::NAN,
                    "Infinity" => f64::INFINITY,
                    "-Infinity" => f64::NEG_INFINITY,
                    _ => -0.0,
                });
            }
            Bson::Document(object.iter().map(|(key, value)| (key.clone(), decoded(value))).collect())
        }
        Bson::Array(items) => Bson::Array(items.iter().map(decoded).collect()),
        other => other.clone(),
    }
}

/// A value as `JSON.stringify` writes it, with the marks of `record.js` for dates, ids, expressions and the
/// numbers JSON has not : two values are the same for JavaScript when these texts are.
fn canon(value: &Bson) -> String {
    let mut out = String::new();
    write_canon(value, &mut out);
    out
}

fn write_canon(value: &Bson, out: &mut String) {
    match value {
        Bson::Null | Bson::Undefined => out.push_str("null"),
        Bson::Boolean(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Bson::Int32(number) => {
            let _ = write!(out, "{number}");
        }
        Bson::Int64(number) => {
            let _ = write!(out, "{number}");
        }
        Bson::Double(number) if number.is_nan() => out.push_str(r#"{"$num":"NaN"}"#),
        Bson::Double(number) if number.is_infinite() => {
            out.push_str(if *number > 0.0 { r#"{"$num":"Infinity"}"# } else { r#"{"$num":"-Infinity"}"# });
        }
        Bson::Double(number) => out.push_str(&am_value::js::number::number_to_string(*number)),
        Bson::String(text) => out.push_str(&serde_json::to_string(text).unwrap_or_default()),
        Bson::DateTime(date) => {
            let _ = write!(
                out,
                r#"{{"$date":{}}}"#,
                serde_json::to_string(&am_value::js::date::iso_string(date.timestamp_millis()).unwrap_or_default())
                    .unwrap_or_default()
            );
        }
        Bson::ObjectId(id) => {
            let _ = write!(out, r#"{{"$oid":"{}"}}"#, id.to_hex());
        }
        Bson::RegularExpression(regex) => {
            let (pattern, flags) = (regex.pattern.to_string(), regex.options.to_string());
            let _ = write!(
                out,
                r#"{{"$regex":{},"$flags":{}}}"#,
                serde_json::to_string(&pattern).unwrap_or_default(),
                serde_json::to_string(&flags).unwrap_or_default()
            );
        }
        Bson::Array(items) => {
            out.push('[');
            for (at, item) in items.iter().enumerate() {
                if at > 0 {
                    out.push(',');
                }
                write_canon(item, out);
            }
            out.push(']');
        }
        Bson::Document(object) => {
            out.push('{');
            let mut first = true;
            for (key, value) in object {
                // `JSON.stringify` leaves out what is undefined.
                if matches!(value, Bson::Undefined) {
                    continue;
                }
                if !first {
                    out.push(',');
                }
                first = false;
                out.push_str(&serde_json::to_string(key).unwrap_or_default());
                out.push(':');
                write_canon(value, out);
            }
            out.push('}');
        }
        other => out.push_str(&am_value::json::to_string(other)),
    }
}

/// What the calls of an algorithm show, compared one by one.
#[derive(Default)]
struct Replay {
    compared: usize,
    differ: Vec<String>,
}

impl Replay {
    /// Compares what this crate gives with what the method gave.
    fn same(&mut self, call: &Call, wanted: &Bson, made: &Bson) {
        self.compared += 1;
        let (wanted, made) = (canon(wanted), canon(made));
        if wanted != made {
            // Where they part, with what comes before and after it.
            let at = wanted.chars().zip(made.chars()).take_while(|(a, b)| a == b).count();
            let window = |text: &str| text.chars().skip(at.saturating_sub(120)).take(360).collect::<String>();
            self.differ.push(format!(
                "{}\n    wanted {}\n    made   {}\n    from the letter {at} on :\n    wanted …{}\n    made   …{}",
                call.line,
                cut(&wanted),
                cut(&made),
                window(&wanted),
                window(&made)
            ));
        }
    }

    /// Compares what this crate threw with what the method threw : the errors of the answer, or the message.
    fn thrown(&mut self, call: &Call, thrown: &crate::error::Thrown) {
        self.compared += 1;
        let made = match thrown {
            crate::error::Thrown::Errors(errors) => Bson::Array(errors.iter().cloned().map(Bson::Document).collect()),
            other => Bson::String(crate::system::indexes::said(other)),
        };
        let wanted = match (&call.thrown, &call.error) {
            (Some(value), _) => value.clone(),
            (None, Some(message)) => Bson::String(message.clone()),
            (None, None) => Bson::String("no error".to_owned()),
        };
        // An error of the answer has a message ; the code of the errors is compared when the method gave one.
        let messages = |value: &Bson| match value {
            Bson::Array(errors) => errors
                .iter()
                .filter_map(Bson::as_document)
                .map(|error| error.get("message").map(text).unwrap_or_default())
                .collect::<Vec<_>>()
                .join(" | "),
            other => text(other),
        };
        if messages(&wanted) != messages(&made) {
            self.differ.push(format!(
                "{}\n    wanted the error {}\n    made   the error {}",
                call.line,
                canon(&wanted),
                canon(&made)
            ));
        }
    }

    /// Compares the result of a call.
    fn result(&mut self, call: &Call, made: &Bson) {
        let wanted = call.result.clone().unwrap_or(Bson::Undefined);
        self.same(call, &wanted, made);
    }

    /// Compares an argument the method changed.
    fn changed(&mut self, call: &Call, at: usize, made: &Bson) {
        let wanted = call.after.as_ref().map_or_else(|| call.args[at].clone(), |after| after[at].clone());
        self.same(call, &wanted, made);
    }

    fn done(self, name: &str) {
        assert!(self.compared > 0, "{name} : no call was compared");
        assert!(
            self.differ.is_empty(),
            "{name} : {} of {} calls differ :\n{}",
            self.differ.len(),
            self.compared,
            self.differ.join("\n")
        );
    }
}

fn cut(text: &str) -> String {
    text.chars().take(700).collect()
}

fn arg(call: &Call, at: usize) -> Bson {
    call.args.get(at).cloned().unwrap_or(Bson::Undefined)
}

fn text(value: &Bson) -> String {
    am_value::js::value::to_text(value)
}

fn document(value: &Bson) -> Document {
    value.as_document().cloned().unwrap_or_default()
}

fn defined(value: Bson) -> Option<Bson> {
    (!matches!(value, Bson::Undefined)).then_some(value)
}

/// The time zone of the machine the calls were recorded on : a date which names no zone (`'2022-02-02'` for a column
/// of dates) is read in the zone of the process, by Node.js as by this crate.
const ZONE_OF_THE_RECORDING: &str = "Asia/Kolkata";

/// Runs a test again in a process of its own with `TZ` naming the zone of the recording, unless this process is in
/// it : the test passes when that one passes. Gives whether the test was run elsewhere.
fn ran_in_the_zone_of_the_recording(test: &str) -> bool {
    if std::env::var("TZ").is_ok_and(|zone| zone.trim_start_matches(':') == ZONE_OF_THE_RECORDING) {
        return false;
    }
    let program = std::env::current_exe().expect("the program of the tests is known");
    let done = std::process::Command::new(program)
        .args(["--exact", test, "--test-threads=1"])
        .env("TZ", ZONE_OF_THE_RECORDING)
        .output()
        .expect("the program of the tests runs again");
    let printed = String::from_utf8_lossy(&done.stdout);
    // `--exact` with a name which is no test runs nothing, and passes.
    assert!(
        done.status.success() && printed.contains("test result: ok. 1 passed;"),
        "{test} with TZ={ZONE_OF_THE_RECORDING} :\n{printed}{}",
        String::from_utf8_lossy(&done.stderr)
    );
    true
}

#[test]
fn sort_object_by_keys() {
    let mut replay = Replay::default();
    for call in calls("SortObjectByKeys") {
        let replace = defined(arg(&call, 1));
        replay.result(&call, &crate::sorting::sorted(&arg(&call, 0), replace.as_ref()));
    }
    replay.done("SortObjectByKeys");
}

#[test]
fn get_object_without_values() {
    let mut replay = Replay::default();
    for call in calls("GetObjectWithoutValues") {
        replay.result(&call, &crate::sorting::sorted(&arg(&call, 0), Some(&Bson::String(String::new()))));
    }
    replay.done("GetObjectWithoutValues");
}

#[test]
fn process_sort_for_aqp() {
    let mut replay = Replay::default();
    for call in calls("ProcessSortForAQPUtils") {
        replay.result(&call, &Bson::String(crate::aqp::tidy_names(&text(&arg(&call, 0)))));
    }
    replay.done("ProcessSortForAQPUtils");
}

#[test]
fn get_sort_for_query() {
    let mut replay = Replay::default();
    for call in calls("GetSortForQuery") {
        let query = document(&arg(&call, 0));
        replay.result(&call, &Bson::Document(crate::instance::read::sort_of(query.get("sort"))));
    }
    replay.done("GetSortForQuery");
}

#[test]
fn merge_api_and_collection_settings() {
    let mut replay = Replay::default();
    for call in calls("access.MergeApiAndCollectionSettings") {
        let of = |at: usize| arg(&call, at).as_document().cloned();
        let (api, table, database) = (of(0), of(1), of(2));
        let merged = crate::instance::context::merge_settings(api.as_ref(), table.as_ref(), database.as_ref());
        replay.result(&call, &Bson::Document(merged));
    }
    replay.done("MergeApiAndCollectionSettings");
}

#[test]
fn get_value_from_schema() {
    let mut replay = Replay::default();
    for call in calls("GetValueFromSchema") {
        let path = text(&arg(&call, 1));
        let found = match call.method.as_str() {
            "main" => {
                let schema = document(&arg(&call, 0));
                let properties = schema.get("properties").cloned().unwrap_or(Bson::Undefined);
                crate::instance::schema::value_at(&properties, &path).cloned()
            }
            _ => crate::instance::schema::value_at(&arg(&call, 0), &path).cloned(),
        };
        replay.result(&call, &found.unwrap_or(Bson::Undefined));
    }
    replay.done("GetValueFromSchema");
}

#[test]
fn encode_pass_in_connection_string() {
    let mut replay = Replay::default();
    for call in calls("EncodePassInConnectionString") {
        replay.result(&call, &Bson::String(crate::engine::mongo::encode_password(&text(&arg(&call, 0)))));
    }
    replay.done("EncodePassInConnectionString");
}

#[test]
fn find_object_id_and_convert() {
    let mut replay = Replay::default();
    for call in calls("FindObjectIdAndConvert") {
        let mut value = arg(&call, 0);
        crate::instance::convert::ids_dates_and_regexes(&mut value);
        replay.changed(&call, 0, &value);
    }
    replay.done("FindObjectIdAndConvert");
}

#[test]
fn set_value_in_object() {
    let mut replay = Replay::default();
    for call in calls("SetValueInObject") {
        let mut holder = arg(&call, 0);
        let keys: Vec<String> = text(&arg(&call, 1)).split('.').map(str::to_owned).collect();
        crate::system::external::set(&mut holder, &keys, &arg(&call, 2));
        replay.changed(&call, 0, &holder);
    }
    replay.done("SetValueInObject");
}

#[test]
fn change_response_case() {
    let mut replay = Replay::default();
    for call in calls("ChangeResponseCase") {
        let mut data = arg(&call, 0);
        if let Some(case) = crate::instance::shape::Case::parse(&text(&arg(&call, 1))) {
            crate::instance::shape::change_case(&mut data, case);
        }
        replay.changed(&call, 0, &data);
    }
    replay.done("ChangeResponseCase");
}

#[test]
fn make_flat_object_for_response() {
    let mut replay = Replay::default();
    for call in calls("MakeFlatObjectForResponse") {
        let kind = defined(arg(&call, 1)).map(|kind| text(&kind));
        replay.result(&call, &crate::instance::shape::flat(arg(&call, 0), kind.as_deref()));
    }
    replay.done("MakeFlatObjectForResponse");
}

#[test]
fn make_flat_object_for_query() {
    let mut replay = Replay::default();
    for call in calls("MakeFlatObjectForQuery") {
        let mut query = arg(&call, 0);
        let strict = am_value::js::value::is_truthy(&arg(&call, 1));
        match crate::instance::flat::flatten(&mut query, strict) {
            Ok(flat) => replay.result(&call, &Bson::Document(flat)),
            Err(thrown) => replay.thrown(&call, &thrown),
        }
    }
    replay.done("MakeFlatObjectForQuery");
}

#[test]
fn projection_from_schema() {
    let mut replay = Replay::default();
    for call in calls("ProjectionFromSchema") {
        let schema = document(&arg(&call, 0));
        let parents = am_value::js::value::is_truthy(&arg(&call, 1));
        // The method gives the projection : every path with 1.
        let paths = crate::instance::schema::all_paths(&schema, parents);
        replay.result(&call, &Bson::Document(paths.into_iter().map(|path| (path, Bson::Int32(1))).collect()));
    }
    replay.done("ProjectionFromSchema");
}

#[test]
fn get_array_from_path() {
    let mut replay = Replay::default();
    for call in calls("GetArrayFromPath") {
        let data = arg(&call, 0);
        let found = crate::instance::path::values_at(&data, &text(&arg(&call, 1)));
        replay.result(&call, &Bson::Array(found.into_iter().map(std::borrow::Cow::into_owned).collect()));
    }
    replay.done("GetArrayFromPath");
}

#[test]
fn fill_object_in_path() {
    use crate::instance::path::Targets;
    let mut replay = Replay::default();
    for call in calls("FillObjectInPath") {
        let Bson::Document(map) = arg(&call, 2) else { continue };
        if map.contains_key("$map") {
            // A Map of the rows : the index the method builds itself, not replayed through its plain object.
            continue;
        }
        let many = map.values().any(|rows| matches!(rows, Bson::Array(_)));
        let targets = if many {
            Targets::Many(
                map.iter().map(|(key, rows)| (key.clone(), rows.as_array().cloned().unwrap_or_default())).collect(),
            )
        } else {
            Targets::One(map.iter().map(|(key, row)| (key.clone(), row.clone())).collect())
        };
        let number = |at: usize| defined(arg(&call, at)).map_or(0.0, |number| am_value::js::value::to_number(&number));
        let mut data = arg(&call, 0);
        crate::instance::path::fill(&mut data, &text(&arg(&call, 1)), targets, number(3), number(4));
        replay.changed(&call, 0, &data);
    }
    replay.done("FillObjectInPath");
}

#[test]
fn set_missing_fields_to_null_or_empty_string_in_array() {
    let mut replay = Replay::default();
    for call in calls("SetMissingFieldsToNullOrEmptyStringInArray") {
        let schema = arg(&call, 2).as_document().cloned();
        let keep = defined(arg(&call, 3)).is_none_or(|keep| am_value::js::value::is_truthy(&keep));
        let mut rows = arg(&call, 1);
        // What JavaScript throws for a row which is no object is a call the recordings do not hold.
        let _thrown = crate::instance::write::set_missing_fields(schema.as_ref(), &mut rows, keep);
        replay.changed(&call, 1, &rows);
    }
    replay.done("SetMissingFieldsToNullOrEmptyStringInArray");
}

#[test]
fn has_any_field_which_depends_on_given_schema() {
    let mut replay = Replay::default();
    for call in calls("HasAnyFieldWhichDependsOnGivenSchema") {
        let (parent, child) = (crate::instance::after::table_of(&document(&arg(&call, 0))), arg(&call, 1));
        let found =
            child.as_document().and_then(|child| crate::instance::after::table_of_referring(&parent, child, None));
        let made: Vec<Bson> = found
            .into_iter()
            .map(|(instance, database, collection)| {
                Bson::Document(doc! { "instance": instance, "database": database, "collection": collection })
            })
            .collect();
        replay.result(&call, &Bson::Array(made));
    }
    replay.done("HasAnyFieldWhichDependsOnGivenSchema");
}

#[test]
fn is_query_valid_silent() {
    let mut replay = Replay::default();
    for call in calls("IsQueryValidSilent") {
        match crate::instance::join::is_valid(&arg(&call, 0)) {
            Ok(valid) => replay.result(&call, &Bson::Boolean(valid)),
            Err(thrown) => replay.thrown(&call, &thrown),
        }
    }
    replay.done("IsQueryValidSilent");
}

#[test]
fn convert_object_to_schema() {
    use crate::instance::to_row::{Mode, Secret, With, rows};
    use crate::instance::to_schema::{Table, query};
    use futures_util::FutureExt as _;
    if ran_in_the_zone_of_the_recording("jest_vectors::convert_object_to_schema") {
        return;
    }
    let mut replay = Replay::default();
    let mut not_here = 0;
    for call in calls("ConvertObjectToSchema") {
        let am = document(&arg(&call, 2));
        let schema = am.get_document("schema").cloned().unwrap_or_default();
        let kind = am
            .get_document("instance")
            .ok()
            .and_then(|instance| instance.get_str("type").ok())
            .unwrap_or("MONGO_DB")
            .to_owned();
        let family = if kind == "MONGO_DB" { crate::engine::Family::Documents } else { crate::engine::Family::Sql };
        let table = Table { schema: &schema, family };
        let keys = am.get_document("secret").ok().and_then(|secret| secret.get_document("keysParsedObj").ok()).cloned();
        let secret = match &keys {
            Some(keys) => Secret::Keys(Some(keys)),
            None => Secret::Missing,
        };
        let mut data = arg(&call, 3);
        let outcome = match text(&arg(&call, 1)).as_str() {
            "SAVE" => rows(table, Mode::Save, &mut data, With { functions: None, secret: Some(secret), json: &[] })
                .now_or_never(),
            "UPDATE" => rows(table, Mode::Update, &mut data, With { functions: None, secret: Some(secret), json: &[] })
                .now_or_never(),
            "QUERY" => Some(query(table, &mut data)),
            // The data on its way to the caller : this crate converts it where the answer is made.
            _ => continue,
        };
        let Some(outcome) = outcome else { continue };
        match outcome {
            Ok(()) if call.error.is_none() && call.thrown.is_none() => replay.changed(&call, 3, &data),
            Err(crate::error::Thrown::NotDone(_)) => not_here += 1,
            Err(thrown) => replay.thrown(&call, &thrown),
            Ok(()) => {
                replay.compared += 1;
                replay.differ.push(format!("{}\n    wanted an error\n    made   {}", call.line, cut(&canon(&data))));
            }
        }
    }
    eprintln!("ConvertObjectToSchema : {not_here} calls need what is done by the Node.js backend");
    replay.done("ConvertObjectToSchema");
}

/// The lists of a period or a group as the method reads them : from the maps it keeps on the object itself once it
/// read the lists, when it has them (see `should_save_api_hit`).
fn lists_as_read(mut holder: Document) -> Document {
    if let Ok(maps) = holder.get_document("queryParamsMap").cloned() {
        let lists: Document = maps
            .iter()
            .map(|(name, map)| {
                let names: Vec<Bson> = map
                    .as_document()
                    .map(|map| {
                        map.iter()
                            .filter(|(_, on)| am_value::js::value::is_truthy(on))
                            .map(|(name, _)| Bson::String(name.clone()))
                            .collect()
                    })
                    .unwrap_or_default();
                (name.clone(), Bson::Array(names))
            })
            .collect();
        holder.insert("queryParams", lists);
    }
    holder
}

#[test]
fn check_api_access() {
    use crate::consts::{AccessType, ApiCategory};
    let mut replay = Replay::default();
    for call in calls("access.CheckAPIAccess") {
        let given = document(&arg(&call, 0));
        // A request for a table without an API is refused before its access is looked at, where its route is
        // found ("This API is not supported.").
        let Ok(api) = given.get_document("api").cloned() else { continue };
        let field = |name: &str| {
            api.get(name).filter(|value| !matches!(value, Bson::Undefined | Bson::Null)).map(text).unwrap_or_default()
        };
        let category = match given.get_str("apiCategory").unwrap_or_default() {
            "INSTANCES" => ApiCategory::Instances,
            "SYSTEM_APIS" => ApiCategory::SystemApis,
            "CUSTOM_APIS" => ApiCategory::CustomApis,
            // Events of web sockets are no APIs of this crate.
            _ => continue,
        };
        if api.get_str("customApiId").ok() == Some("/test-hook") {
            continue;
        }
        let mut am = crate::request::Common::of_account(std::sync::Arc::new(Document::new()));
        // The groups are noted after the ones the request noted already.
        am.meta = given.get_document("meta").cloned().unwrap_or_default();
        am.api_category = category;
        am.api.id = field("id");
        am.api.name = field("name");
        am.api.unique_id = field("_id");
        am.api.instance_name = field("instanceName");
        am.api.database_name = field("databaseName");
        am.api.collection_name = field("collectionName");
        am.api.collection_id =
            format!("{}:{}:{}", field("instanceName"), field("databaseName"), field("collectionName"));
        am.api.access_type = AccessType::parse(&field("apiAccessType")).unwrap_or(AccessType::Token);
        let groups: Vec<std::sync::Arc<Document>> = arg(&call, 1)
            .as_array()
            .map(|groups| {
                groups
                    .iter()
                    .filter_map(Bson::as_document)
                    .map(|group| std::sync::Arc::new(lists_as_read(group.clone())))
                    .collect()
            })
            .unwrap_or_default();
        let has = crate::instance::access::has_api_access(&mut am, &groups);
        replay.result(&call, &Bson::Boolean(has));
        // What the groups gave is noted in the meta data of the answer, when the request has one.
        if !given.get("meta").is_some_and(am_value::js::value::is_truthy) {
            continue;
        }
        if let Some(after) = call.after.as_ref().and_then(|after| after.first()).and_then(Bson::as_document)
            && let Ok(meta) = after.get_document("meta")
        {
            let wanted = meta.get("apiAccessGroups").cloned().unwrap_or(Bson::Array(Vec::new()));
            let made = am.meta.get("apiAccessGroups").cloned().unwrap_or(Bson::Array(Vec::new()));
            replay.same(&call, &wanted, &made);
        }
    }
    replay.done("CheckAPIAccess");
}

#[test]
fn get_project_for_query() {
    let mut replay = Replay::default();
    for call in calls("GetProjectForQuery") {
        let made = match call.method.as_str() {
            "isAllZero" => Bson::Boolean(crate::instance::schema::is_all_zero(&document(&arg(&call, 0)))),
            "makeSelectObjFromString" => {
                Bson::Document(crate::instance::schema::selection_of_names(&text(&arg(&call, 0))))
            }
            other => panic!("no replay for {other}"),
        };
        replay.result(&call, &made);
    }
    replay.done("GetProjectForQuery");
}

#[test]
fn group_array_by_continuity_of_field() {
    let mut replay = Replay::default();
    for call in calls("GroupArrayByContinuityOfField") {
        let items: Vec<Bson> = arg(&call, 0).as_array().cloned().unwrap_or_default();
        let native = |item: &Bson| {
            item.as_document().and_then(|item| item.get("runOnNativeProcess")).cloned().unwrap_or(Bson::Undefined)
        };
        let groups = crate::code::continuous_groups(&items, |item, first| {
            am_value::js::value::strict_equals(&native(item), &native(first))
        });
        let made = Bson::Array(groups.into_iter().map(|range| Bson::Array(items[range].to_vec())).collect());
        replay.result(&call, &made);
    }
    replay.done("GroupArrayByContinuityOfField");
}

#[test]
fn check_field_access() {
    use crate::instance::columns::{Sending, of_table};
    let mut replay = Replay::default();
    for call in calls("access.CheckFieldAccess") {
        let sending = match text(&arg(&call, 0)).as_str() {
            "USER" => Sending::User,
            // The conditions of a query are held to what may be read here (`instance::asked`), and to what may be written
            // there.
            "QUERY" => continue,
            // An update is a write, as a save is.
            _ => Sending::Save,
        };
        let instance = arg(&call, 1)
            .as_document()
            .and_then(|instance| instance.get_str("name").ok())
            .unwrap_or_default()
            .to_owned();
        let schema = document(&arg(&call, 2));
        let mut data = arg(&call, 3);
        let api_user = document(&arg(&call, 4));
        let groups: Vec<std::sync::Arc<Document>> = api_user
            .get_array("groupsDB")
            .map(|groups| groups.iter().filter_map(Bson::as_document).cloned().map(std::sync::Arc::new).collect())
            .unwrap_or_default();
        let api_user = crate::request::ApiUser { document: std::sync::Arc::new(api_user), groups: groups.into() };
        match of_table(Some(&api_user), &instance, &schema, sending, &mut data) {
            Ok(()) => {
                replay.result(&call, &Bson::Undefined);
                replay.changed(&call, 3, &data);
            }
            Err(thrown) => replay.thrown(&call, &thrown),
        }
    }
    replay.done("CheckFieldAccess");
}

/// `GetValueFromObject` with flat data, the way the virtual fields of `deep` use it : the objects a path leads to.
/// What else it gives (values which are no objects, and the form without flat data) is used by nothing here.
#[test]
fn get_value_from_object() {
    let mut replay = Replay::default();
    for call in calls("GetValueFromObject").into_iter().filter(|call| arg(call, 2) == Bson::Boolean(true)) {
        let mut value = arg(&call, 0);
        let path = text(&arg(&call, 1));
        let keys: Vec<&str> = path.split('.').collect();
        let mut found = Vec::new();
        crate::instance::deep::objects_at(&mut value, &keys, &mut |object| found.push(Bson::Document(object.clone())));
        let wanted: Vec<Bson> = call
            .result
            .clone()
            .and_then(|result| result.as_array().cloned())
            .unwrap_or_default()
            .into_iter()
            .filter(|item| matches!(item, Bson::Document(_)))
            .collect();
        replay.same(&call, &Bson::Array(wanted), &Bson::Array(found));
    }
    replay.done("GetValueFromObject");
}

#[test]
fn security_hook_analyzer() {
    use crate::security::hook_analyzer::{Analysis, Stored as _, analyze_now as analyze};
    let mut replay = Replay::default();
    // The writes the Node.js backend took for scoping and this crate does not : here a write of a filter, or of the
    // body, scopes rows when the person behind the request reaches what is written.
    let mut stricter: Vec<String> = Vec::new();
    for call in calls("security.SecurityHookAnalyzer") {
        match call.method.as_str() {
            "analyzeSource" => {
                let source = text(&arg(&call, 0));
                let made = analyze(&source).to_document();
                let mut wanted = document(call.result.as_ref().expect("an analysis"));
                // TypeScript reads on after an error of the syntax, swc stops : the error is all there is to compare.
                if wanted.contains_key("parseError") {
                    replay.compared += 1;
                    if made.get("parseError").is_none() {
                        replay.differ.push(format!("{}\n    wanted an error of the syntax", call.line));
                    }
                    continue;
                }
                for key in ["scopesQueryFind", "scopesBodyFind", "scopesCountBody", "stampsBody", "stampsUpdateData"] {
                    if wanted.get_bool(key).ok() == Some(true) && made.get_bool(key).ok() == Some(false) {
                        wanted.insert(key, false);
                        let head = source.lines().find(|line| line.contains("Row scoping")).unwrap_or_default();
                        stricter.push(format!("{key} : {}", head.trim()));
                    }
                }
                replay.same(&call, &Bson::Document(wanted), &Bson::Document(made));
            }
            "getVerdict" => {
                replay.result(&call, &Bson::String(Analysis::of(&document(&arg(&call, 0))).verdict().to_owned()));
            }
            "getCoveredFamilies" => {
                let families = Analysis::of(&document(&arg(&call, 0))).covered_families();
                replay.result(
                    &call,
                    &Bson::Array(families.into_iter().map(|family| Bson::String(family.to_owned())).collect()),
                );
            }
            other => panic!("no replay for {other}"),
        }
    }
    // Two only, the same one : the row scoping hook the report wrote on 2026-10-05 gave the body a value of its own
    // (`g.req.body = g.req.body || {}`) before it scoped `body.find`, which the Node.js backend took for a scoping of
    // the body of count. It scopes count through `body.find`, as both read it.
    assert_eq!(
        stricter,
        [
            "scopesCountBody : * Row scoping pre-hook for this collection, generated by the API Security Report on 2026-10-05.",
            "scopesCountBody : * Row scoping pre-hook for this database, generated by the API Security Report on 2026-10-05.",
        ]
    );
    replay.done("SecurityHookAnalyzer");
}

#[test]
fn security_owner_column() {
    use crate::security::owner_column as owner;
    let texts = |list: Vec<String>| Bson::Array(list.into_iter().map(Bson::String).collect());
    let mut replay = Replay::default();
    for mut call in calls("security.SecurityOwnerColumn") {
        // Guesses this crate is less sure of, each with a test of its own (`owner_column`) : a column which only has the
        // name of a column of the users table (70 there), a relation whose name says nothing of an owner (100 there), and
        // who made a row (75 there), which is its owner only when nothing better is there.
        for choice in call.result.iter_mut().filter_map(Bson::as_array_mut).flatten().filter_map(Bson::as_document_mut)
        {
            let reason = choice.get_str("reason").unwrap_or_default().to_owned();
            if reason.starts_with("Also a column of the users table") {
                choice.insert("score", 30);
            } else if choice.get_str("name").ok() == Some("buyer") && reason.starts_with("References the users table") {
                choice.insert("score", 80);
            } else if choice.get_str("name").ok() == Some("createdBy") {
                choice.insert("score", 60);
                choice.insert(
                    "reason",
                    format!("{reason} It says who made the row : the owner when no other column says it."),
                );
            }
        }
        let made = match call.method.as_str() {
            "suggest" => Bson::Array(
                owner::suggest(&owner::Context::of(&document(&arg(&call, 0))))
                    .iter()
                    .map(|choice| Bson::Document(choice.to_document()))
                    .collect(),
            ),
            "best" => owner::best(&owner::Context::of(&document(&arg(&call, 0))))
                .map_or(Bson::Undefined, |choice| Bson::Document(choice.to_document())),
            "looksUserOwned" => Bson::Boolean(owner::looks_user_owned(&owner::Context::of(&document(&arg(&call, 0))))),
            "normalize" => Bson::String(owner::normalize(&text(&arg(&call, 0)))),
            "singulars" => texts(owner::singulars(&text(&arg(&call, 0)))),
            "baseName" => Bson::String(owner::base_name(&text(&arg(&call, 0)))),
            "isAuditColumn" => Bson::Boolean(owner::is_audit_column(&text(&arg(&call, 0)))),
            other => panic!("no replay for {other}"),
        };
        replay.result(&call, &made);
    }
    replay.done("SecurityOwnerColumn");
}

#[test]
fn security_rules() {
    use crate::security::rules;
    let mut replay = Replay::default();
    for mut call in calls("security.SecurityRules") {
        let made = match call.method.as_str() {
            "evaluate" => {
                // The Node.js backend let a query carry SQL of its own unless its account blocked that, and found
                // so (`PLATFORM_INLINE_SQL_ALLOWED`) : here no query ever does, and nothing is found of it. Its rules
                // were also written before the tokens of a DB provider held a fingerprint of the password in its
                // place (`PROVIDER_PASSWORD_IN_TOKEN`, `PROVIDER_PASSWORD_SELECTED`) : no token carries a password.
                if let Some(Bson::Array(recorded)) = call.result.as_mut() {
                    recorded.retain(|finding| {
                        !finding.as_document().and_then(|finding| finding.get_str("type").ok()).is_some_and(|kind| {
                            ["PLATFORM_INLINE_SQL_ALLOWED", "PROVIDER_PASSWORD_IN_TOKEN", "PROVIDER_PASSWORD_SELECTED"]
                                .contains(&kind)
                        })
                    });
                }
                // The Node.js backend left a group whose `active` is false out ; a request reads the groups of its
                // API user by their names alone, whatever their state, so here such a group grants, and is found
                // with what it grants : compared on the groups the Node.js backend looked at.
                let mut snapshot = document(&arg(&call, 0));
                if let Ok(groups) = snapshot.get_array_mut("groups") {
                    groups.retain(|group| {
                        !matches!(group.as_document().and_then(|group| group.get("active")), Some(Bson::Boolean(false)))
                    });
                }
                let snapshot = rules::Snapshot::of(&snapshot);
                // It looked for the rows of persons on APIs no token is asked for (public ones, or closed ones) :
                // here the row gate is about the APIs which are called with tokens, the public ones have a finding
                // of their own.
                if let Some(Bson::Array(recorded)) = call.result.as_mut() {
                    recorded.retain(|finding| !is_about_apis_without_tokens(finding, &snapshot));
                }
                let mut found = rules::evaluate(&snapshot);
                as_the_node_backend_wrote_them(&mut found);
                Bson::Array(found.into_iter().map(Bson::Document).collect())
            }
            "tokenFieldsOfProvider" => {
                let snapshot = rules::Snapshot::of(&doc! { "authProviders": [arg(&call, 0)] });
                let fields = rules::token_fields_of_provider(&snapshot.auth_providers[0], &text(&arg(&call, 1)));
                Bson::Array(fields.into_iter().map(Bson::String).collect())
            }
            "providersForOwner" => {
                let snapshot =
                    rules::Snapshot::of(&doc! { "collections": [arg(&call, 0)], "authProviders": arg(&call, 2) });
                let providers: Vec<&rules::Provider> = snapshot.auth_providers.iter().collect();
                let ranked = rules::providers_for_owner(&snapshot.collections[0], &text(&arg(&call, 1)), &providers);
                // The providers as they were given, in the new order.
                let given = arg(&call, 2);
                let given = given.as_array().cloned().unwrap_or_default();
                Bson::Array(
                    ranked
                        .iter()
                        .map(|provider| {
                            given[providers
                                .iter()
                                .position(|known| std::ptr::eq(*known, *provider))
                                .expect("a provider")]
                            .clone()
                        })
                        .collect(),
                )
            }
            "sameCollection" => {
                Bson::Boolean(rules::same_collection(&text_or_empty(&arg(&call, 0)), &text_or_empty(&arg(&call, 1))))
            }
            "collectionId" => {
                Bson::String(rules::collection_id(&text(&arg(&call, 0)), &text(&arg(&call, 1)), &text(&arg(&call, 2))))
            }
            "hookApplies" => {
                let snapshot = rules::Snapshot::of(&doc! { "hooks": [arg(&call, 0)], "collections": [arg(&call, 1)] });
                let mut whole = rules::Snapshot::of(&document(&arg(&call, 2)));
                whole.hooks = snapshot.hooks.clone();
                Bson::Boolean(rules::hook_applies(&snapshot.hooks[0], &snapshot.collections[0], &whole))
            }
            other => panic!("no replay for {other}"),
        };
        // api_maker_be names the folders of the repository as its parts are named (`src/Groups`) : here they are the
        // folders the tools of every language take (`src/groups`). The rest of a finding is the same.
        if let Some(result) = call.result.as_mut() {
            with_paths_of_today(result);
        }
        replay.result(&call, &made);
    }
    replay.done("SecurityRules");
}

/// The findings of this crate as the rules of the Node.js backend wrote them, which knew TypeScript only and fixed
/// no hook in place : the actions this crate adds (a hook rewritten in place, the guard of the internal calls, the
/// groups of a hook, a token required, a change of the code) are taken away, the language of a new hook is left
/// out of its parameters and choices, and the new hook is recommended again where the rewrite took its place. The
/// findings only this crate makes (a later hook which throws the scoping away) are taken away too.
/// The change of the repository each fix makes (`repository` of an action, said in `report.md`) is this crate's too.
fn as_the_node_backend_wrote_them(findings: &mut Vec<Document>) {
    const ADDED: [&str; 10] = [
        "REPLACE_HOOK_CODE",
        "ADD_INTERNAL_GUARD",
        "SET_HOOK_GROUPS",
        "REQUIRE_TOKEN_ACCESS",
        "APPLY_CODE_FIX",
        // The settings which do what a hook did, and what a public API says of its callers.
        "SET_ROW_ACCESS",
        "SET_COLUMN_RULES",
        "MARK_WRITABLE_COLUMNS",
        "SET_SERVER_WRITES",
        "SET_PUBLIC_ACCESS",
    ];
    // The findings only this crate makes : a later hook which throws the scoping away, a public system API, a token
    // of Google or Azure taken for any application, a users table each person may write, the columns only the system
    // should decide, a pipeline of the caller, a closed field the generated APIs give.
    const ONLY_HERE: [&str; 8] = [
        "GROUP_AGGREGATE_APIS",
        "GROUP_CLOSED_FIELDS_OPEN",
        "ROW_SCOPE_UNDONE_BY_LATER_HOOK",
        "SYSTEM_API_PUBLIC",
        "SSO_AUDIENCE_NOT_CHECKED",
        "USERS_TABLE_WRITABLE",
        "ROW_WRITE_TRUSTED_COLUMN",
        "ROW_SCOPE_EXCEPTION_WRITABLE",
    ];
    findings.retain(|finding| !finding.get_str("type").is_ok_and(|kind| ONLY_HERE.contains(&kind)));
    for finding in findings.iter_mut() {
        // The sensitive system APIs here are more than there (the cache read, the calls the server makes for the
        // caller) : the Node.js backend said what its own list held.
        if finding.get_str("type").ok() == Some("GROUP_DANGEROUS_SYSTEM_API") {
            finding.insert("description", "\"Execute plain query\" runs any statement with the credentials of the instance, \"Get secret keys\" returns keys of the secrets and the cache APIs affect every API user of the account. An application group should not carry them.");
        }
        // A public custom API is told here with what its code checks, and whether its calls are limited.
        if finding.get_str("type").ok() == Some("CUSTOM_API_PUBLIC") {
            finding.insert("remediation", "Keep public custom APIs few, small and explicit about what they return. Everything else should be TOKEN_ACCESS.");
            finding.insert("docsUrl", Bson::Undefined);
            if let Ok(evidence) = finding.get_array_mut("evidence") {
                evidence.truncate(1);
            }
            // The Node.js backend looked for `g.sys.db` in the code of the API alone, and called that reading.
            for (part, ours, theirs) in [
                ("title", " uses the database", " reads the database"),
                ("description", "its code uses the database", "its code calls g.sys.db"),
            ] {
                let said = finding.get_str(part).unwrap_or_default().replace(ours, theirs);
                finding.insert(part, said);
            }
        }
        // It asked the default secret and the settings of the tables for a provider, and nothing else.
        if finding.get_str("type").ok() == Some("PROVIDER_UNUSED") {
            finding.insert("description", "Neither the default secret nor any database, collection or API settings name this provider, so no API asks for its token.");
            finding.insert("remediation", "Name it in common.authProviders of the default secret or in the settings of the collections it protects, or delete it.");
            if let Ok(evidence) = finding.get_array_mut("evidence") {
                evidence.retain(|line| {
                    line.as_document().and_then(|line| line.get_str("label").ok())
                        != Some("Places which were looked at")
                });
            }
        }
        // Settings which are public open the pipelines of MongoDB too : what is said of them is said here only.
        if finding.get_str("type").ok() == Some("INSTANCE_API_PUBLIC") {
            for (part, from) in
                [("description", " The aggregate API is open too."), ("remediation", " Write a custom API")]
            {
                let before =
                    finding.get_str(part).unwrap_or_default().split(from).next().unwrap_or_default().to_owned();
                finding.insert(part, before);
            }
            finding.insert("suggestedCode", Bson::Undefined);
            finding.insert("suggestedCodeLanguage", Bson::Undefined);
            if let Ok(evidence) = finding.get_array_mut("evidence") {
                evidence.truncate(1);
            }
        }
        // The examples of the Node.js backend named the APIs of schemas, also for collections of MongoDB which have
        // none : here the ones of such a collection are the ones without a schema.
        if let Some(Bson::String(attack)) = finding.get_mut("attackExample") {
            *attack = attack.replace("$BASE/api/gen/", "$BASE/api/schema/");
        }
    }
    for finding in findings.iter_mut() {
        // What findings have in common is this crate's too (`security::causes`).
        finding.remove("cause");
        if finding.remove("closes").is_some()
            && let Ok(evidence) = finding.get_array_mut("evidence")
        {
            evidence.pop();
        }
    }
    for finding in findings.iter_mut() {
        let Ok(actions) = finding.get_array_mut("actions") else { continue };
        let rewrite = actions
            .iter()
            .filter_map(Bson::as_document)
            .find(|action| action.get_str("kind").ok() == Some("REPLACE_HOOK_CODE"))
            .map(|action| action.get("isRecommended").cloned().unwrap_or(Bson::Boolean(false)));
        // The settings of the table are the fix to take where the hook was.
        let by_settings = actions.iter().filter_map(Bson::as_document).any(|action| {
            action.get_str("kind").ok() == Some("SET_ROW_ACCESS") && action.get_bool("isRecommended").unwrap_or(false)
        });
        actions.retain(|action| {
            !action
                .as_document()
                .and_then(|action| action.get_str("kind").ok())
                .is_some_and(|kind| ADDED.contains(&kind))
        });
        for action in actions.iter_mut().filter_map(Bson::as_document_mut) {
            action.remove("repository");
            if action.get_str("kind").ok() != Some("ADD_ROW_SCOPE_HOOK") {
                continue;
            }
            if by_settings {
                action.insert("isRecommended", true);
            }
            if let Some(recommended) = &rewrite {
                action.insert("isRecommended", recommended.clone());
            }
            if let Ok(params) = action.get_document_mut("params") {
                for key in ["codeLanguage", "codeRuntime", "languageLocked"] {
                    params.remove(key);
                }
            }
            if let Ok(choices) = action.get_document_mut("choices") {
                choices.remove("languages");
            }
        }
    }
}

/// Whether a finding of the row gate of the Node.js backend is about APIs which ask for no token : every API it names
/// is public or closed by the settings ([`crate::security::rules::access_of`]).
fn is_about_apis_without_tokens(finding: &Bson, snapshot: &crate::security::rules::Snapshot) -> bool {
    let Some(finding) = finding.as_document().filter(|finding| finding.get_str("category").ok() == Some("ROW_GATE"))
    else {
        return false;
    };
    let target = finding.get_document("target").cloned().unwrap_or_default();
    let apis: Vec<String> = target.get_array("apiIds").map(|ids| ids.iter().map(text).collect()).unwrap_or_default();
    let collection = crate::security::rules::Collection {
        instance_name: target.get_str("instanceName").unwrap_or_default().to_owned(),
        database_name: target.get_str("databaseName").unwrap_or_default().to_owned(),
        collection_name: target.get_str("collectionName").unwrap_or_default().to_owned(),
        ..crate::security::rules::Collection::default()
    };
    !apis.is_empty()
        && apis.iter().all(|api| {
            matches!(crate::security::rules::access_of(snapshot, &collection, api).as_str(), "NO_ACCESS" | "IS_PUBLIC")
        })
}

/// Every `gitPath` of a value as the repository of today has it ([`crate::git::hooks::path_of_today`]) :
/// `src/Instance API hooks/a b/pre-hooks/check it.ts` is `src/instance_api_hooks/check_it/check_it.ts`, a hook being
/// a folder of its own.
fn with_paths_of_today(value: &mut Bson) {
    match value {
        Bson::Document(document) => {
            for (key, value) in document.iter_mut() {
                match value {
                    Bson::String(path) if key == "gitPath" => *path = crate::git::hooks::path_of_today(path),
                    other => with_paths_of_today(other),
                }
            }
        }
        Bson::Array(items) => items.iter_mut().for_each(with_paths_of_today),
        _ => {}
    }
}

/// The text of a value, nothing for `undefined` and `null`.
fn text_or_empty(value: &Bson) -> String {
    match value {
        Bson::Null | Bson::Undefined => String::new(),
        other => text(other),
    }
}

#[test]
fn security_report_utils() {
    use crate::security::{report, rules};
    let list = |value: Bson| -> Vec<Document> {
        value.as_array().map(|items| items.iter().filter_map(Bson::as_document).cloned().collect()).unwrap_or_default()
    };
    let optional = |value: Bson| -> Option<Document> { value.as_document().cloned() };
    let mut replay = Replay::default();
    for mut call in calls("security.SecurityReportUtils") {
        // The score counts causes here (`security::causes`), 100 minus the weight of every finding there : what a summary
        // counts is the same.
        const OF_THE_SCORE: [&str; 5] = ["score", "grade", "gradeLabel", "causes", "nextGrade"];
        let without_the_score = |mut summary: Document| {
            for name in OF_THE_SCORE {
                summary.remove(name);
            }
            Bson::Document(summary)
        };
        if call.method == "computeSummary" {
            call.result =
                call.result.take().and_then(|summary| Some(without_the_score(summary.as_document()?.clone())));
        }
        let made = match call.method.as_str() {
            "computeReportDigest" => {
                Bson::String(report::digest(&list(arg(&call, 0)), optional(arg(&call, 1)).as_ref()))
            }
            "effectiveSettings" => Bson::Document(report::effective_settings(optional(arg(&call, 0)).as_ref())),
            "mergeSettings" => Bson::Document(report::merge_settings(
                optional(arg(&call, 0)).as_ref(),
                optional(arg(&call, 1)).as_ref(),
            )),
            "mergeFindings" => {
                let now = match arg(&call, 3) {
                    Bson::DateTime(date) => date,
                    other => panic!("a date : {other:?}"),
                };
                let merged = report::merge_findings(
                    optional(arg(&call, 0)).as_ref(),
                    list(arg(&call, 1)),
                    &document(&arg(&call, 2)),
                    now,
                );
                Bson::Array(merged.into_iter().map(Bson::Document).collect())
            }
            "computeSummary" => without_the_score(report::summary(&list(arg(&call, 0)))),
            "pushHistory" => {
                let Bson::DateTime(now) = arg(&call, 2) else { panic!("a date") };
                Bson::Array(report::push_history(
                    arg(&call, 0).as_array().map(Vec::as_slice).unwrap_or_default(),
                    &document(&arg(&call, 1)),
                    now,
                ))
            }
            "buildScope" => {
                let warnings: Vec<String> =
                    arg(&call, 1).as_array().map(|items| items.iter().map(text).collect()).unwrap_or_default();
                Bson::Document(report::scope(&rules::Snapshot::of(&document(&arg(&call, 0))), &warnings))
            }
            "trimActionLog" => {
                Bson::Array(report::trim_action_log(arg(&call, 0).as_array().map(Vec::as_slice).unwrap_or_default()))
            }
            other => panic!("no replay for {other}"),
        };
        replay.result(&call, &made);
    }
    replay.done("SecurityReportUtils");
}

#[test]
fn security_report_render() {
    use crate::security::render;
    let lines = |lines: Vec<String>| Bson::Array(lines.into_iter().map(Bson::String).collect());
    let mut replay = Replay::default();
    for call in calls("security.SecurityReportRender") {
        let made = match call.method.as_str() {
            "renderReadme" => {
                // The rules for the readers are the ones of the Node.js backend, in the name the menu has today ; what
                // the report checks is said as it checks it today (the code, the system APIs, no SQL in queries).
                // Where the findings are and how to fix one is said otherwise, since each open finding has a file of its
                // own and every fix is written there as the change of the repository it makes : those two bullets are
                // this crate's.
                let without = |rules: String, bullet: &str| match rules.split_once(bullet) {
                    Some((before, after)) => {
                        format!("{before}{}", after.find("\n- **").map_or("", |end| &after[end + 1..]))
                    }
                    None => rules,
                };
                let rules_of = |readme: &str| {
                    let rules = readme
                        .split("## What the report checks")
                        .next()
                        .unwrap_or_default()
                        .replace("(API Security menu)", "(Security menu)");
                    let rules = without(rules, "- **Work on the findings, not on the report.**");
                    without(rules, "- **Fix through the repository or the admin panel.**")
                };
                let wanted = call.result.as_ref().map(text).unwrap_or_default();
                replay.same(&call, &Bson::String(rules_of(&wanted)), &Bson::String(rules_of(&render::readme())));
                continue;
            }
            "renderMarkdown" => Bson::String(render::markdown(&document(&arg(&call, 0)))),
            "renderFinding" => lines(render::render_finding(&document(&arg(&call, 0)))),
            "renderActionsYaml" => Bson::String(render::actions_yaml(&document(&arg(&call, 0))).expect("YAML")),
            "toExportObject" => Bson::Document(render::export_object(&document(&arg(&call, 0)))),
            "sortBySeverity" => {
                let findings: Vec<Document> = arg(&call, 0)
                    .as_array()
                    .map(|items| items.iter().filter_map(Bson::as_document).cloned().collect())
                    .unwrap_or_default();
                Bson::Array(render::sort_by_severity(&findings).into_iter().map(Bson::Document).collect())
            }
            "date" => Bson::String(render::date(defined(arg(&call, 0)).as_ref())),
            "cell" => Bson::String(render::cell(defined(arg(&call, 0)).as_ref())),
            "compactTarget" => {
                render::compact_target(defined(arg(&call, 0)).as_ref()).map_or(Bson::Undefined, Bson::Document)
            }
            other => panic!("no replay for {other}"),
        };
        replay.result(&call, &made);
    }
    replay.done("SecurityReportRender");
}

#[test]
fn security_fix_templates() {
    use crate::security::fix_templates as templates;
    let mut replay = Replay::default();
    for call in calls("security.SecurityFixTemplates") {
        let made = match call.method.as_str() {
            "getDefaultRowScopeHookName" => templates::default_row_scope_hook_name(&text(&arg(&call, 0))),
            "buildRowScopeHookCode" => {
                templates::row_scope_hook_code(&templates::RowScopeHook::of(&document(&arg(&call, 0))))
            }
            "buildCollectionSettingsCode" => {
                let options = document(&arg(&call, 0));
                let providers: Vec<String> = options
                    .get_array("providerNames")
                    .map(|names| names.iter().map(text).collect())
                    .unwrap_or_default();
                let flag = |name: &str| options.get_bool(name).unwrap_or(false);
                // The Node.js backend wrote TOKEN_ACCESS whatever the settings said before.
                templates::collection_settings_code(
                    &text(&options.get("name").cloned().unwrap_or(Bson::Null)),
                    &providers,
                    flag("enableCaching"),
                    flag("acceptOnlyEncryptedData"),
                    "TOKEN_ACCESS",
                )
            }
            "buildSecretAuthProvidersSnippet" => {
                let providers: Vec<String> =
                    arg(&call, 0).as_array().map(|names| names.iter().map(text).collect()).unwrap_or_default();
                templates::secret_auth_providers_snippet(&providers)
            }
            other => panic!("no replay for {other}"),
        };
        // The code names the day it was made on : the day the calls were recorded is the one compared.
        let marker = "generated by the API Security Report on ";
        let recorded = call.result.as_ref().and_then(Bson::as_str).and_then(|wanted| {
            wanted.find(marker).map(|at| wanted[at + marker.len()..].chars().take(10).collect::<String>())
        });
        let made = match (recorded, made.find(marker)) {
            (Some(day), Some(at)) => {
                let start = at + marker.len();
                format!("{}{day}{}", &made[..start], &made[(start + 10).min(made.len())..])
            }
            _ => made,
        };
        replay.result(&call, &Bson::String(made));
    }
    replay.done("SecurityFixTemplates");
}

#[test]
fn the_marks_of_the_vectors_are_read_back() {
    let value = am_value::json::parse(r#"{"a":{"$u":1},"b":[{"$u":1}],"c":{"$date":"2026-01-02T03:04:05.006Z"},"d":{"$oid":"5b70ff4b5ed874047ea68629"},"e":{"$num":"NaN"}}"#)
        .expect("JSON");
    let decoded = decoded(&value);
    assert_eq!(
        canon(&decoded),
        r#"{"b":[null],"c":{"$date":"2026-01-02T03:04:05.006Z"},"d":{"$oid":"5b70ff4b5ed874047ea68629"},"e":{"$num":"NaN"}}"#
    );
    assert_eq!(canon(&Bson::Document(doc! { "n": 1.0, "m": 1.5, "i": 2_i64 })), r#"{"n":1,"m":1.5,"i":2}"#);
}

#[test]
fn schema_fields_object_to_string_new() {
    use crate::sites::instances::schema_code::code_of_fields;
    let mut replay = Replay::default();
    for call in calls("SchemaFieldsObjectToStringNew") {
        let tables = match arg(&call, 2) {
            Bson::Array(tables) => tables,
            _ => Vec::new(),
        };
        let git_name = defined(arg(&call, 3)).map(|name| text(&name));
        match code_of_fields(&text(&arg(&call, 0)), &document(&arg(&call, 1)), &tables, git_name.as_deref()) {
            Ok(code) => {
                // A column of JSON is free data (`EType.json`) ; the Node.js backend, which had no type for it, wrote a
                // list of texts.
                let wanted = call.result.as_ref().map(text).unwrap_or_default();
                let wanted = wanted.replace("t_json: [\n        EType.string\n    ]", "t_json: EType.json");
                replay.same(&call, &Bson::String(wanted), &Bson::String(code));
            }
            Err(thrown) => replay.thrown(&call, &thrown),
        }
    }
    replay.done("SchemaFieldsObjectToStringNew");
}

#[test]
fn get_kendo_tree_data_from_object() {
    use crate::sites::instances::schema_code::tree_of_properties;
    let mut replay = Replay::default();
    for call in calls("GetKendoTreeDataFromObject") {
        match tree_of_properties(&arg(&call, 0), &arg(&call, 1), &arg(&call, 2), &arg(&call, 3)) {
            Ok(items) => replay.result(&call, &Bson::Array(items)),
            Err(thrown) => replay.thrown(&call, &thrown),
        }
    }
    replay.done("GetKendoTreeDataFromObject");
}

/// The snapshots of the recorded calls of the rules, changed at random : what the rules make of whatever a
/// snapshot holds. A change takes a place of the document and makes something else of it (a switch is flipped, a
/// text becomes another text of the snapshots, a list loses or doubles one of its things, a key goes or gets the
/// value of another place), so that the snapshots stay near the ones of an account and reach what the recorded
/// ones do not : several hooks, hooks of every way to merge, groups which are not covered, providers of every
/// kind. The numbers come from a generator which is started the same way every time : a run is the same run.
pub(crate) mod changed {
    use bson::{Bson, Document, doc};

    use super::{arg, calls, document};
    use crate::security::rules;

    /// Numbers which look like chance, and are the same ones from the same start (xorshift).
    pub(crate) struct Chance(pub(crate) u64);

    impl Chance {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }

        pub(crate) fn below(&mut self, most: usize) -> usize {
            if most == 0 { 0 } else { usize::try_from(self.next() % (most as u64)).unwrap_or(0) }
        }
    }

    /// A step on the way to a place of a document.
    #[derive(Clone)]
    enum Step {
        Key(String),
        At(usize),
    }

    /// Every place of a value : the value itself, and every place of what it holds.
    fn places(value: &Bson, path: &mut Vec<Step>, out: &mut Vec<Vec<Step>>) {
        out.push(path.clone());
        match value {
            Bson::Document(document) => {
                for (key, inner) in document {
                    path.push(Step::Key(key.clone()));
                    places(inner, path, out);
                    path.pop();
                }
            }
            Bson::Array(items) => {
                for (at, inner) in items.iter().enumerate() {
                    path.push(Step::At(at));
                    places(inner, path, out);
                    path.pop();
                }
            }
            _ => {}
        }
    }

    fn at<'v>(value: &'v Bson, path: &[Step]) -> Option<&'v Bson> {
        let mut value = value;
        for step in path {
            value = match (value, step) {
                (Bson::Document(document), Step::Key(key)) => document.get(key)?,
                (Bson::Array(items), Step::At(at)) => items.get(*at)?,
                _ => return None,
            };
        }
        Some(value)
    }

    fn at_mut<'v>(value: &'v mut Bson, path: &[Step]) -> Option<&'v mut Bson> {
        let mut value = value;
        for step in path {
            value = match (value, step) {
                (Bson::Document(document), Step::Key(key)) => document.get_mut(key)?,
                (Bson::Array(items), Step::At(at)) => items.get_mut(*at)?,
                _ => return None,
            };
        }
        Some(value)
    }

    /// The short texts of a value, each once : what a text can become.
    pub(crate) fn words_of(value: &Bson, out: &mut Vec<String>) {
        match value {
            Bson::String(text) if text.len() <= 80 && !out.contains(text) => out.push(text.clone()),
            Bson::Document(document) => document.values().for_each(|inner| words_of(inner, out)),
            Bson::Array(items) => items.iter().for_each(|inner| words_of(inner, out)),
            _ => {}
        }
    }

    /// Values which stand for each other : a text which is one of them becomes another of them, often.
    const KINDS: [&[&str]; 5] = [
        &["NONE", "REPLACE", "SPREAD", "AND"],
        &["INSTANCE", "DATABASE", "COLLECTION", "API"],
        &["DB_TOKEN_GENERATOR", "CUSTOM_TOKEN_GENERATOR", "AWS", "GOOGLE", "AZURE"],
        &["authAMDB", "authCustom", "authAWS", "authGoogle", "authAzure"],
        &["MONGO_DB", "MYSQL", "MARIA_DB", "POSTGRESQL"],
    ];
    /// Keys the rules read, set where they may not be.
    const SWITCHES: [&str; 13] = [
        "isActive",
        "active",
        "guardsInternalCalls",
        "scopesQueryFind",
        "scopesBodyFind",
        "scopesCountBody",
        "stampsBody",
        "stampsUpdateData",
        "deniesUnscopable",
        "hasThrowOrForbidden",
        "usesParamsCollection",
        "usesApiId",
        "reachable",
    ];
    const PARTS: [&str; 6] = ["hooks", "apiSettings", "authProviders", "groups", "collections", "apiUsers"];

    /// One change of a document, at a place chance picks.
    pub(crate) fn change(root: &mut Bson, chance: &mut Chance, words: &[String]) {
        let mut all = Vec::new();
        places(root, &mut Vec::new(), &mut all);
        // Half of the time : a place of one part of the snapshot, so that the small parts are reached as well.
        let part = PARTS[chance.below(PARTS.len())];
        let of_part: Vec<&Vec<Step>> =
            all.iter().filter(|path| matches!(path.first(), Some(Step::Key(key)) if key == part)).collect();
        let path = if chance.below(2) == 0 && !of_part.is_empty() {
            of_part[chance.below(of_part.len())].clone()
        } else {
            all[chance.below(all.len())].clone()
        };
        let other = at(root, &all[chance.below(all.len())]).cloned().unwrap_or(Bson::Null);
        let a_word = words[chance.below(words.len())].clone();
        let Some(target) = at_mut(root, &path) else { return };
        if chance.below(12) == 0 && !path.is_empty() {
            *target = other;
            return;
        }
        match target {
            Bson::Boolean(flag) => *flag = !*flag,
            Bson::String(text) => {
                let kind = KINDS.iter().find(|kind| kind.contains(&text.as_str()));
                if let Some(kind) = kind.filter(|_| chance.below(4) != 0) {
                    *text = kind[chance.below(kind.len())].to_owned();
                } else if chance.below(5) == 0 {
                    text.clear();
                } else {
                    *text = a_word;
                }
            }
            Bson::Int32(_) | Bson::Int64(_) | Bson::Double(_) | Bson::DateTime(_) => {
                let numbers = [0, 1, 49, 50, 79, 80, 100, 3600, 86_400, 31_536_000, 315_360_000];
                *target = Bson::Int32(numbers[chance.below(numbers.len())]);
            }
            Bson::Array(items) => match chance.below(6) {
                0 => items.clear(),
                1 if !items.is_empty() => {
                    items.remove(chance.below(items.len()));
                }
                2 if !items.is_empty() => {
                    let copy = items[chance.below(items.len())].clone();
                    items.insert(chance.below(items.len() + 1), copy);
                }
                3 if items.len() > 1 => {
                    let (a, b) = (chance.below(items.len()), chance.below(items.len()));
                    items.swap(a, b);
                }
                4 => items.push(Bson::String(a_word)),
                _ => items.push(other),
            },
            Bson::Document(document) => {
                let keys: Vec<String> = document.keys().cloned().collect();
                if keys.is_empty() {
                    return;
                }
                let key = keys[chance.below(keys.len())].clone();
                match chance.below(6) {
                    0 => {
                        document.remove(&key);
                    }
                    4 => {
                        document.insert(SWITCHES[chance.below(SWITCHES.len())], chance.below(2) == 0);
                    }
                    5 => {
                        let kind = KINDS[chance.below(KINDS.len())];
                        let name = ["mergeStyle", "level", "generatorType", "identities", "instanceType", "type"];
                        let value = Bson::String(kind[chance.below(kind.len())].to_owned());
                        let key = name[chance.below(name.len())];
                        document.insert(key, if key == "identities" { Bson::Array(vec![value]) } else { value });
                    }
                    1 => {
                        document.insert(key, other);
                    }
                    2 => {
                        document.insert(key, Bson::Null);
                    }
                    _ => {
                        document.insert(key, Bson::String(a_word));
                    }
                }
            }
            _ => *target = Bson::String(a_word),
        }
    }

    /// The snapshots of the recorded calls.
    fn recorded() -> Vec<Document> {
        let mut bases: Vec<Document> = calls("security.SecurityRules")
            .iter()
            .filter(|call| call.method == "evaluate")
            .map(|call| document(&arg(call, 0)))
            .collect();
        bases.extend(of_this_crate());
        bases
    }

    /// Snapshots of what only this crate finds, so the changes reach those findings too : public system APIs, and a
    /// users table which each person reaches the own row of and may write, next to a collection closed by its
    /// settings.
    fn of_this_crate() -> Vec<Document> {
        let now = bson::DateTime::from_millis(1_790_000_000_000);
        let table = |name: &str, columns: &[&str]| {
            doc! {
                "instanceName": "mongodb", "instanceType": "MONGO_DB", "databaseName": "shop", "collectionName": name,
                "columns": columns.to_vec(), "primaryKey": "_id", "hasSchema": true, "relations": [],
                "hashedColumns": ["password"], "encryptedColumns": [], "fromLiveCatalog": false,
            }
        };
        let own_row = doc! {
            "level": "COLLECTION", "docId": "d1", "docName": "customers", "instanceName": "mongodb", "databaseName": "shop",
            "collectionName": "customers", "hookId": "h1", "name": "own row", "isActive": true, "groupNames": [], "code": "",
            "analysis": {
                "identities": ["authAMDB"], "scopesQueryFind": true, "scopesBodyFind": true, "stampsBody": true,
                "deniesUnscopable": true, "guardsInternalCalls": true, "mergeStyle": "AND",
            },
        };
        let system = |id: &str, api: &str, access: &str| doc! { "_id": id, "apiId": api, "apiAccessType": access };
        vec![
            doc! {
                "now": now, "instances": [], "collections": [], "groups": [], "apiUsers": [], "authProviders": [],
                "defaultSecretAuthProviders": Bson::Null, "apiSettings": [], "hooks": [], "customApis": [],
                "systemApiSettings": [
                    system("s1", "EXECUTE_PLAIN_QUERY", "IS_PUBLIC"),
                    system("s2", "HASH_DATA", "IS_PUBLIC"),
                    system("s3", "GET_TOKEN", "IS_PUBLIC"),
                    system("s4", "EMIT_EVENT_WS", "TOKEN_ACCESS"),
                ],
            },
            doc! {
                "now": now,
                "instances": [{ "_id": "i1", "name": "mongodb", "type": "MONGO_DB", "reachable": true, "databases": ["shop"] }],
                "collections": [table("customers", &["_id", "email", "password", "groups"]), table("orders", &["_id", "customer_id", "total"])],
                "groups": [{
                    "_id": "g1", "name": "app", "active": true, "apisRegex": {},
                    "queryParams": {
                        "instanceNames": ["mongodb"], "databaseNames": ["mongodb:shop"],
                        "collectionNames": ["mongodb:shop:customers", "mongodb:shop:orders"],
                        "supportedApiNames": [
                            "mongodb:shop:customers:SCHEMA_GET_BY_ID", "mongodb:shop:customers:SCHEMA_PUT_UPDATE_BY_ID",
                            "mongodb:shop:orders:SCHEMA_GET_ALL",
                        ],
                    },
                    "apiUserNames": ["app"],
                }],
                "apiUsers": [{ "_id": "u1", "name": "app", "username": "app", "groupNames": ["app"], "active": true }],
                "authProviders": [{
                    "_id": "p1", "name": "users_token", "generatorType": "DB_TOKEN_GENERATOR", "active": true,
                    "instance": "mongodb", "database": "shop", "collection": "customers", "usernameColumn": "email",
                    "passwordColumn": "password", "passwordChangedAtColumn": "changed", "groupsColumn": "groups",
                    "condition": { "active": true }, "expiresInSeconds": 3600, "select": { "_id": 1 },
                }],
                "defaultSecretAuthProviders": ["users_token"],
                "apiSettings": [{
                    "_id": "a1", "name": "orders", "instanceName": "mongodb", "databaseName": "shop",
                    "collectionName": "orders", "apiId": "__COLLECTION_SETTINGS__", "apiAccessType": "NO_ACCESS",
                }],
                "hooks": [own_row],
                "customApis": [],
            },
        ]
    }

    /// The texts a change can write : the ones the rules know by name, and every short text of the snapshots.
    fn words(bases: &[Document]) -> Vec<String> {
        let mut words: Vec<String> = [
            "SPREAD",
            "REPLACE",
            "AND",
            "authAMDB",
            "authAWS",
            "authGoogle",
            "authAzure",
            "_id",
            "id",
            "INSTANCE",
            "DATABASE",
            "COLLECTION",
            "API",
            "MONGO_DB",
            "MYSQL",
            "POSTGRESQL",
            "__DATABASE_SETTINGS__",
            "__COLLECTION_SETTINGS__",
            "IS_PUBLIC",
            "SCHEMA_POST_AGGREGATE",
            "SCHEMA_GET_DISTINCT",
            "SCHEMA_POST_BULK_INSERT",
            "SCHEMA_MASTER_SAVE",
            "SCHEMA_UPDATE_MANY",
            "SCHEMA_POST_QUERY_DELETE",
            "SCHEMA_GET_ALL",
            "SCHEMA_POST_QUERY",
            "SCHEMA_POST_COUNT",
            "AZURE",
            "GOOGLE",
            "AWS",
            "user_id",
            "owner_id",
            "customer_id",
            "created_by",
            "email",
        ]
        .iter()
        .map(|word| (*word).to_owned())
        .collect();
        for base in bases {
            words_of(&Bson::Document(base.clone()), &mut words);
        }
        words
    }

    /// The keys of a finding, in the order the Node.js backend writes them (`ISecurityFinding`).
    const KEYS: [&str; 18] = [
        "key",
        "type",
        "category",
        "severity",
        "title",
        "description",
        "target",
        "evidence",
        "attackExample",
        "remediation",
        "suggestedCode",
        "suggestedCodeLanguage",
        "hooksReviewed",
        "actions",
        "docsUrl",
        "status",
        "firstSeenAt",
        "lastSeenAt",
    ];

    /// Every kind of finding there is.
    const KINDS_OF_FINDINGS: [&str; 31] = [
        "API_USER_NO_GROUPS",
        "CUSTOM_API_PUBLIC",
        "GROUP_AGGREGATE_APIS",
        "GROUP_ALL_FIELDS",
        "GROUP_ALL_INSTANCES",
        "GROUP_ALL_SYSTEM_APIS",
        "GROUP_BULK_WRITE_APIS",
        "GROUP_DANGEROUS_SYSTEM_API",
        "GROUP_UNUSED",
        "INSTANCE_API_PUBLIC",
        "NO_PERSON_TOKEN_ANYWHERE",
        "PROVIDER_LONG_EXPIRY",
        "PROVIDER_NO_CONDITION",
        "PROVIDER_NO_GROUPS_COLUMN",
        "PROVIDER_PASSWORD_NOT_HASHED",
        "PROVIDER_UNUSED",
        "ROW_SCOPE_BYPASS_APIS",
        "ROW_SCOPE_GROUP_GATED",
        "ROW_SCOPE_HOOK_INACTIVE",
        "ROW_SCOPE_MISSING",
        "ROW_SCOPE_NO_INTERNAL_GUARD",
        "ROW_SCOPE_NO_PERSON_TOKEN",
        "ROW_SCOPE_OWNER_NOT_STAMPED",
        "ROW_SCOPE_PARTIAL",
        "ROW_SCOPE_WEAK_MERGE",
        "ROW_WRITE_TRUSTED_COLUMN",
        "SSO_AUDIENCE_NOT_CHECKED",
        "SSO_NO_GROUPS_SOURCE",
        "SYSTEM_API_PUBLIC",
        "USERS_TABLE_EXPOSED",
        "USERS_TABLE_WRITABLE",
    ];

    /// What is wrong with a finding, as the admin panel reads one.
    fn wrong_with(finding: &Document) -> Option<String> {
        // The finding it goes with, and how many go with it, are told of the findings which have some.
        let of_cause = ["cause", "closes"];
        let keys: Vec<&str> = finding.keys().map(String::as_str).filter(|key| !of_cause.contains(key)).collect();
        if keys != KEYS {
            return Some(format!("its keys are {keys:?}"));
        }
        let said = |cause: &Bson, name: &str| {
            cause.as_document().and_then(|cause| cause.get_str(name).ok()).is_some_and(|text| !text.is_empty())
        };
        if finding.get("cause").is_some_and(|cause| !said(cause, "key") || !said(cause, "title")) {
            return Some("a cause without its key or its title".to_owned());
        }
        let text = |key: &str| finding.get_str(key).ok().filter(|text| !text.is_empty());
        let kind = text("type")?;
        for key in ["key", "category", "severity", "title", "description", "remediation"] {
            if text(key).is_none() {
                return Some(format!("{key} is no text"));
            }
        }
        if !text("key").is_some_and(|key| key == kind || key.starts_with(&format!("{kind}|"))) {
            return Some(format!("its key does not begin with {kind}"));
        }
        // The categories and the severities of the admin panel (`ESecurityCategory`, `ESecuritySeverity`).
        if !["API_GATE", "ROW_GATE", "AUTH_PROVIDER", "PUBLIC_ACCESS", "HYGIENE"].contains(&text("category")?) {
            return Some(format!("its category is {:?}", text("category")));
        }
        if !["CRITICAL", "HIGH", "MEDIUM", "LOW", "INFO"].contains(&text("severity")?) {
            return Some(format!("its severity is {:?}", text("severity")));
        }
        if finding.get_document("target").is_err() || text("status") != Some("OPEN") {
            return Some("no target, or not open".to_owned());
        }
        let lines = finding.get_array("evidence").ok()?;
        let is_line = |line: &Bson| {
            line.as_document().is_some_and(|line| line.get_str("label").is_ok() && line.get_str("value").is_ok())
        };
        if !lines.iter().all(is_line) {
            return Some("a line of evidence without its label or its value".to_owned());
        }
        let actions = finding.get_array("actions").ok()?;
        let is_action = |action: &Bson| {
            action.as_document().is_some_and(|action| {
                action.get_str("kind").is_ok_and(|kind| !kind.is_empty()) && action.get_str("label").is_ok()
            })
        };
        if actions.is_empty() || !actions.iter().all(is_action) {
            return Some("no action, or one without its kind or its label".to_owned());
        }
        // What may be left out is there as `undefined`, and what goes with the code only with the code.
        let or_undefined = |key: &str, is: fn(&Bson) -> bool| {
            finding.get(key).is_some_and(|value| *value == Bson::Undefined || is(value))
        };
        if !or_undefined("attackExample", |value| value.as_str().is_some())
            || !or_undefined("docsUrl", |value| value.as_str().is_some_and(|url| url.starts_with("https://")))
            || !or_undefined("hooksReviewed", |value| value.as_array().is_some())
        {
            return Some("an attack, a link or the reviews of another kind".to_owned());
        }
        let code = finding.get("suggestedCode").and_then(Bson::as_str).is_some();
        if code != (finding.get_str("suggestedCodeLanguage").ok() == Some("typescript")) {
            return Some("code without its language, or a language without code".to_owned());
        }
        (finding.get_datetime("firstSeenAt").is_err() || finding.get("firstSeenAt") != finding.get("lastSeenAt"))
            .then(|| "seen at no time".to_owned())
    }

    /// The rules never give up on a snapshot, whatever it holds : they find the same in the same snapshot, every
    /// finding is one the admin panel reads, and the snapshots reach every kind of finding there is.
    #[test]
    fn the_rules_find_what_the_panel_reads_in_whatever_a_snapshot_holds() {
        let bases = recorded();
        assert!(bases.len() >= 20, "{} snapshots", bases.len());
        let words = words(&bases);
        let cases: usize = std::env::var("AM_RULES_CASES").ok().and_then(|cases| cases.parse().ok()).unwrap_or(400);
        let mut chance = Chance(0x9E37_79B9_7F4A_7C15);
        let mut reached: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        for base in &bases {
            for case in 0..cases {
                let mut value = Bson::Document(base.clone());
                for _ in 0..(case % 6) {
                    change(&mut value, &mut chance, &words);
                }
                let Bson::Document(snapshot) = &value else { continue };
                let found = rules::evaluate(&rules::Snapshot::of(snapshot));
                assert_eq!(found, rules::evaluate(&rules::Snapshot::of(snapshot)), "the same snapshot : {snapshot}");
                for finding in &found {
                    if let Some(wrong) = wrong_with(finding) {
                        panic!("a finding which is not one ({wrong}) : {finding}\nsnapshot : {snapshot}");
                    }
                    reached.insert(finding.get_str("type").unwrap_or_default().to_owned());
                }
            }
        }
        let reached: Vec<&str> = reached.iter().map(String::as_str).collect();
        assert_eq!(reached, KINDS_OF_FINDINGS);
    }
}
