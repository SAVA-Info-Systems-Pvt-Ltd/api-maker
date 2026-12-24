//! Runs the test cases of an account and tells what happens (`TestCaseRunUtils`), the same way for every
//! starter : the Test Cases page of the browser, and the `/am-test-cases/:apiPath/run` route.
//!
//! A run is : the plan (every file is loaded once, without running its tests, for the names of its small tests ;
//! a file which can not even be loaded is reported at once), then the files one after the other in the sandbox
//! of the account, each with its mocks, then the summary and the code coverage of what ran meanwhile. The browser
//! tabs of the account get one event per step, and the whole result is kept as the last run of the account.
//!
//! One run per account at a time.

pub mod coverage;
pub mod map;
pub mod routes;

use std::collections::HashMap;
use std::sync::Arc;

use am_value::js::value::{is_truthy, to_text};
use bson::{Bson, Document, doc};
use parking_lot::Mutex;

use crate::app::{App, collection};
use crate::code::{CodeToRun, Exchange};
use crate::error::{Outcome, Thrown};

/// How long one file may run when the run names nothing, and at most.
const DEFAULT_TIMEOUT_MS: u64 = 60_000;
const MAX_TIMEOUT_MS: u64 = 600_000;
/// How long the last result of an account is kept, in seconds.
const LAST_RESULT_TTL_S: u64 = 30 * 24 * 3600;
/// Bigger than this, the last result is kept without the lines of its coverage.
const LAST_RESULT_MAX_CHARS: usize = 2_000_000;
/// A cancel is a key the run looks at between two files, on any server.
const CANCEL_TTL_S: u64 = 3600;
/// The kind of code a test case file is.
pub const CATEGORY: &str = "AM_TEST_CASE";

/// A run going on in this process.
#[derive(Debug, Clone)]
struct Active {
    user: String,
    cancelled: bool,
}

/// The runs of this process : by run, and the run of each account.
#[derive(Debug, Default)]
pub struct Runs {
    runs: Mutex<HashMap<String, Active>>,
    of_users: Mutex<HashMap<String, String>>,
}

impl Runs {
    /// Whether a run of the account is going on here.
    #[must_use]
    pub fn is_running(&self, user: &str) -> bool {
        self.of_users.lock().contains_key(user)
    }
}

/// What a run is asked to do, valid (`cleanOptions`).
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    /// Given by the starter which follows the run before the answer, else made here.
    pub run_id: Option<String>,
    /// The test cases to run : all the active ones of the account when empty.
    pub test_case_ids: Vec<String>,
    /// On the names of the test case, its custom API or its utility class.
    pub filter: Option<String>,
    /// Collect the code coverage.
    pub coverage: bool,
    /// Stop after the first file with a failing test.
    pub bail: bool,
    /// How long one file may run.
    pub timeout_ms: u64,
    /// `BROWSER`, `LOCAL_CLIENT` or `API`.
    pub source: String,
}

impl Options {
    /// What is not valid is dropped, the defaults are in.
    #[must_use]
    pub fn of(given: Option<&Document>) -> Self {
        let empty = Document::new();
        let given = given.unwrap_or(&empty);
        let run_id = given
            .get_str("runId")
            .ok()
            .filter(|id| {
                !id.is_empty()
                    && id.len() <= 64
                    && id.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '_' || letter == '-')
            })
            .map(str::to_owned);
        let test_case_ids = given
            .get_array("testCaseIds")
            .map(|ids| {
                ids.iter()
                    .filter_map(Bson::as_str)
                    .map(str::trim)
                    .filter(|id| id.len() == 24 && id.chars().all(|letter| letter.is_ascii_hexdigit()))
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let filter = given.get_str("filter").ok().map(str::trim).filter(|filter| !filter.is_empty()).map(str::to_owned);
        let asked = given.get("timeoutMS").map(am_value::js::value::to_number).filter(|ms| *ms > 0.0);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a positive number of milliseconds"
        )]
        let timeout_ms = asked.map_or(DEFAULT_TIMEOUT_MS, |ms| (ms.round() as u64).min(MAX_TIMEOUT_MS));
        let source = given
            .get_str("source")
            .ok()
            .filter(|source| ["BROWSER", "LOCAL_CLIENT", "API"].contains(source))
            .unwrap_or("API")
            .to_owned();
        Self {
            run_id,
            test_case_ids,
            filter,
            coverage: given.get("coverage") != Some(&Bson::Boolean(false)),
            bail: given.get("bail") == Some(&Bson::Boolean(true)),
            timeout_ms,
            source,
        }
    }
}

fn now() -> i64 {
    crate::instance::now_millis()
}

fn int(value: usize) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

/// A run which goes on in this process, for as long as this value lives : taken out of the runs of the process when
/// the value goes, with the count of the lines of its account.
struct Going<'a> {
    app: &'a App,
    run_id: String,
    user_id: String,
}

impl Drop for Going<'_> {
    fn drop(&mut self) {
        // A run which ended as it should took itself out already, and stopped its count.
        if self.app.test_runs.runs.lock().remove(&self.run_id).is_none() {
            return;
        }
        let mut of_users = self.app.test_runs.of_users.lock();
        if of_users.get(&self.user_id) == Some(&self.run_id) {
            of_users.remove(&self.user_id);
        }
        drop(of_users);
        self.app.coverage.stop(&self.user_id);
    }
}

/// Runs the test cases of an account (`run`). `emit` is told every step.
///
/// # Errors
///
/// A run of the account is going on already, or a run with this id.
pub async fn run(app: &Arc<App>, user: &Document, options: Options) -> Outcome<Document> {
    run_watched(app, user, options, None).await
}

/// What follows the steps of a run besides the browser tabs of the account : the local client which started it.
pub type Watcher<'a> = &'a (dyn Fn(Document) + Send + Sync);

/// [`run`], every step told to `watcher` as well.
///
/// # Errors
///
/// See [`run`].
pub async fn run_watched(
    app: &Arc<App>,
    user: &Document,
    options: Options,
    watcher: Option<Watcher<'_>>,
) -> Outcome<Document> {
    let user_id = user.get("_id").map(to_text).unwrap_or_default();
    let run_id = options.run_id.clone().unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    {
        let mut runs = app.test_runs.runs.lock();
        let mut of_users = app.test_runs.of_users.lock();
        if runs.contains_key(&run_id) {
            return Err(Thrown::exception(format!("A run '{run_id}' is already going on.")));
        }
        if of_users.contains_key(&user_id) {
            return Err(Thrown::exception(
                "A run of the test cases of this account is already going on. Wait for it, or cancel it.",
            ));
        }
        runs.insert(run_id.clone(), Active { user: user_id.clone(), cancelled: false });
        of_users.insert(user_id.clone(), run_id.clone());
    }
    // The run goes on until this value goes, however the run ends : an account whose run panicked would be told for
    // ever that a run is going on already.
    let _going = Going { app, run_id: run_id.clone(), user_id: user_id.clone() };

    let started_at = now();
    let started_by = user
        .get("email")
        .filter(|email| is_truthy(email))
        .or_else(|| user.get("name"))
        .cloned()
        .unwrap_or(Bson::Undefined);
    let server_name = if app.settings.am.server_name.is_empty() {
        Bson::Undefined
    } else {
        Bson::String(app.settings.am.server_name.clone())
    };
    let mut result = doc! {
        "runId": &run_id,
        "status": "RUNNING",
        "source": &options.source,
        "startedAt": started_at,
        "finishedAt": 0,
        "durationMS": 0,
        "plan": [],
        "results": [],
        "summary": summarize(&[], &[], 0),
        "serverName": server_name.clone(),
        "startedBy": started_by.clone(),
    };
    let base = |event: &str, status: &str| {
        doc! {
            "runId": &run_id, "eventType": event, "at": now(), "status": status, "source": &options.source,
            "startedBy": started_by.clone(), "serverName": server_name.clone(),
        }
    };

    let mut plan: Vec<Document> = Vec::new();
    let mut results: Vec<Document> = Vec::new();
    let mut status = "RUNNING".to_owned();
    let mut error: Option<String> = None;
    let mut coverage_on = false;
    let mut total_small_tests = 0;
    let mut done = 0;
    let worked: Outcome<Option<Document>> = async {
        let test_cases = load_test_cases(app, user, &options).await?;
        for test_case in &test_cases {
            plan.push(plan_test_case(app, user, test_case, options.timeout_ms).await);
        }
        total_small_tests = plan.iter().map(|item| item.get_array("smallTests").map_or(0, Vec::len)).sum();
        let mut event = base("PLAN", &status);
        event.insert("plan", plan.clone());
        event.insert("totalSmallTests", int(total_small_tests));
        event.insert("done", int(done));
        emit(app, &user_id, event, watcher).await;

        if options.coverage {
            app.coverage.start(&user_id, &run_id);
            coverage_on = true;
        }
        for (index, test_case) in test_cases.iter().enumerate() {
            if is_cancelled(app, &run_id).await {
                "CANCELLED".clone_into(&mut status);
                break;
            }
            let planned = &plan[index];
            let id = planned.get("_id").cloned().unwrap_or(Bson::Null);
            let name = planned.get("name").cloned().unwrap_or(Bson::Null);
            let mut event = base("TEST_CASE_STARTED", &status);
            event.extend(doc! { "testCaseId": id.clone(), "testCaseName": name.clone(), "index": int(index), "done": int(done), "totalSmallTests": int(total_small_tests) });
            emit(app, &user_id, event, watcher).await;

            let file = match planned.get_str("planError") {
                Ok(problem) => file_result(test_case, Vec::new(), 0, Some(problem.to_owned()), None, None),
                Err(_) => run_test_case(app, user, test_case, options.timeout_ms).await,
            };
            let passed = file.get_bool("testCasePass").unwrap_or(false);
            let ran = file.get_array("smallTestCases").map_or(0, Vec::len);
            done += planned.get_array("smallTests").map_or(0, Vec::len).max(ran);
            let mut event = base("TEST_CASE_FINISHED", &status);
            event.extend(doc! {
                "testCaseId": id, "testCaseName": name, "index": int(index), "result": file.clone(),
                "done": int(done), "totalSmallTests": int(total_small_tests),
            });
            results.push(file);
            emit(app, &user_id, event, watcher).await;
            if options.bail && !passed {
                break;
            }
        }
        let summary = summarize(&results, &plan, now() - started_at);
        if status != "CANCELLED" {
            let failed = summary.get_i64("failed").unwrap_or(0) > 0 || summary.get_i64("testCasesFailed").unwrap_or(0) > 0;
            (if failed { "FAILED" } else { "PASSED" }).clone_into(&mut status);
        }
        result.insert("summary", summary);
        if coverage_on {
            end_coverage_in_sandbox(app, user, &run_id, options.timeout_ms).await;
            coverage_on = false;
            if let Some(session) = app.coverage.stop(&user_id) {
                return Ok(Some(coverage::report(app, user, &session).await?));
            }
        }
        Ok(None)
    }
    .await;
    match worked {
        Ok(report) => {
            if let Some(report) = report {
                result.insert("coverage", report);
            }
        }
        Err(thrown) => {
            "ERROR".clone_into(&mut status);
            error = Some(message_of_thrown(&thrown));
            result.insert("summary", summarize(&results, &plan, now() - started_at));
        }
    }
    if coverage_on {
        app.coverage.stop(&user_id);
    }
    app.test_runs.runs.lock().remove(&run_id);
    {
        let mut of_users = app.test_runs.of_users.lock();
        if of_users.get(&user_id) == Some(&run_id) {
            of_users.remove(&user_id);
        }
    }
    let finished_at = now();
    result.insert("status", status.as_str());
    result.insert("plan", plan);
    result.insert("results", results);
    result.insert("finishedAt", finished_at);
    result.insert("durationMS", finished_at - started_at);
    if let Ok(summary) = result.get_document_mut("summary") {
        summary.insert("durationMS", finished_at - started_at);
    }
    if let Some(error) = &error {
        result.insert("error", error.as_str());
    }
    save_last_result(app, &user_id, &result).await;
    let mut event = base("FINISHED", &status);
    event.insert("summary", result.get("summary").cloned().unwrap_or(Bson::Null));
    event.insert("coverage", result.get("coverage").cloned().unwrap_or(Bson::Undefined));
    event.insert("error", error.map_or(Bson::Undefined, Bson::String));
    event.insert("done", int(done));
    event.insert("totalSmallTests", int(total_small_tests));
    emit(app, &user_id, event, watcher).await;
    Ok(result)
}

/// The text of what went wrong.
fn message_of_thrown(thrown: &Thrown) -> String {
    match thrown {
        Thrown::Errors(errors) => errors
            .first()
            .map_or_else(|| "The run failed.".to_owned(), |error| message_of(&Bson::Document(error.clone()))),
        other => crate::system::indexes::said(other),
    }
}

/// The text of an error, whatever it is (`messageOf`).
fn message_of(error: &Bson) -> String {
    match error {
        Bson::Null | Bson::Undefined => "Unknown error.".to_owned(),
        Bson::String(text) => text.clone(),
        Bson::Array(errors) => errors.first().map_or_else(|| "Unknown error.".to_owned(), message_of),
        Bson::Document(error) => match error.get("message").filter(|message| is_truthy(message)) {
            Some(message) => to_text(message),
            None => am_value::json::to_string(&Bson::Document(error.clone())),
        },
        other => to_text(other),
    }
}

/// A value as the page shows it (`printValue`) : an object as JSON with four spaces.
fn printed(value: Option<&Bson>) -> Bson {
    match value {
        None | Some(Bson::Undefined) => Bson::Undefined,
        Some(value @ (Bson::Document(_) | Bson::Array(_))) => Bson::String(am_value::json::to_string_pretty(value, 4)),
        Some(other) => other.clone(),
    }
}

// ───────────────────────────────── cancel ─────────────────────────────────

fn cancel_key(run_id: &str) -> String {
    format!("AM:temp:internal:test-run-cancel:{run_id}")
}

/// Cancels a run between two of its files, here or on another server (`cancel`). Says whether it was running here.
pub async fn cancel(app: &App, run_id: &str, user: &str) -> bool {
    if run_id.is_empty() {
        return false;
    }
    let here = {
        let mut runs = app.test_runs.runs.lock();
        match runs.get_mut(run_id) {
            Some(active) => {
                if active.user == user {
                    active.cancelled = true;
                }
                true
            }
            None => false,
        }
    };
    if let Some(mut connection) = app.events.connection().await {
        let _: redis::RedisResult<()> = redis::cmd("SET")
            .arg(cancel_key(run_id))
            .arg(user)
            .arg("EX")
            .arg(CANCEL_TTL_S)
            .query_async(&mut connection)
            .await;
    }
    here
}

async fn is_cancelled(app: &App, run_id: &str) -> bool {
    if app.test_runs.runs.lock().get(run_id).is_some_and(|active| active.cancelled) {
        return true;
    }
    let Some(mut connection) = app.events.connection().await else { return false };
    let value: redis::RedisResult<Option<String>> =
        redis::cmd("GET").arg(cancel_key(run_id)).query_async(&mut connection).await;
    let cancelled = matches!(value, Ok(Some(value)) if !value.is_empty());
    if cancelled && let Some(active) = app.test_runs.runs.lock().get_mut(run_id) {
        active.cancelled = true;
    }
    cancelled
}

// ───────────────────────────────── the last result ─────────────────────────────────

fn last_key(user: &str) -> String {
    format!("AM:temp:internal:test-run-last:{user}")
}

/// What is kept of a run as the last run of its account, as JSON : the whole run, or, bigger than
/// [`LAST_RESULT_MAX_CHARS`], the run without the lines of the files of its coverage (their totals stay), which says so.
fn kept_json(result: &Document) -> String {
    let json = am_value::json::document_to_string(result);
    if json.len() <= LAST_RESULT_MAX_CHARS {
        return json;
    }
    let Ok(coverage) = result.get_document("coverage") else { return json };
    let mut slim = result.clone();
    let mut coverage = coverage.clone();
    if let Ok(files) = coverage.get_array_mut("files") {
        for file in files.iter_mut() {
            if let Bson::Document(file) = file {
                file.insert("lines", Document::new());
            }
        }
    }
    if let Ok(warnings) = coverage.get_array_mut("warnings") {
        warnings.push(Bson::String("The lines of the coverage were not kept with this run : the report was too big. Run the tests again to see them.".to_owned()));
    }
    slim.insert("coverage", coverage);
    am_value::json::document_to_string(&slim)
}

async fn save_last_result(app: &App, user: &str, result: &Document) {
    let json = kept_json(result);
    let Some(mut connection) = app.events.connection().await else { return };
    let _: redis::RedisResult<()> = redis::cmd("SET")
        .arg(last_key(user))
        .arg(json)
        .arg("EX")
        .arg(LAST_RESULT_TTL_S)
        .query_async(&mut connection)
        .await;
}

/// The last run of the account, `null` when there was none (`getLastResult`).
pub async fn last_result(app: &App, user: &str) -> Bson {
    let Some(mut connection) = app.events.connection().await else { return Bson::Null };
    let value: redis::RedisResult<Option<String>> =
        redis::cmd("GET").arg(last_key(user)).query_async(&mut connection).await;
    match value {
        Ok(Some(json)) => am_value::json::parse(&json).unwrap_or(Bson::Null),
        _ => Bson::Null,
    }
}

/// Forgets the last run of the account, or only its coverage (`clearLastResult`). Says whether there was
/// something to forget.
pub async fn clear_last_result(app: &App, user: &str, coverage_only: bool) -> bool {
    let Some(mut connection) = app.events.connection().await else { return false };
    let key = last_key(user);
    if !coverage_only {
        let removed: redis::RedisResult<i64> = redis::cmd("DEL").arg(&key).query_async(&mut connection).await;
        return matches!(removed, Ok(count) if count > 0);
    }
    let Bson::Document(mut last) = last_result(app, user).await else { return false };
    if last.remove("coverage").is_none() {
        return false;
    }
    let ttl: i64 = redis::cmd("TTL").arg(&key).query_async(&mut connection).await.unwrap_or(-1);
    let ttl = u64::try_from(ttl).ok().filter(|ttl| *ttl > 0).unwrap_or(LAST_RESULT_TTL_S);
    let _: redis::RedisResult<()> = redis::cmd("SET")
        .arg(&key)
        .arg(am_value::json::document_to_string(&last))
        .arg("EX")
        .arg(ttl)
        .query_async(&mut connection)
        .await;
    true
}

// ───────────────────────────────── one test case ─────────────────────────────────

async fn load_test_cases(app: &App, user: &Document, options: &Options) -> Outcome<Vec<Document>> {
    use futures_util::TryStreamExt as _;
    let user_id = user.get_object_id("_id").map_err(|_| Thrown::exception("The user has no id."))?;
    let mut find = doc! { "user": user_id, "active": true };
    if !options.test_case_ids.is_empty() {
        let ids: Vec<Bson> = options
            .test_case_ids
            .iter()
            .filter_map(|id| bson::oid::ObjectId::parse_str(id).ok())
            .map(Bson::ObjectId)
            .collect();
        find.insert("_id", doc! { "$in": ids });
    }
    let mut test_cases: Vec<Document> = app
        .meta
        .database()
        .collection::<Document>(collection::TEST_CASES)
        .find(find)
        .await
        .map_err(crate::engine::mongo::exception)?
        .try_collect()
        .await
        .map_err(crate::engine::mongo::exception)?;
    let text = |test_case: &Document, name: &str| {
        test_case.get(name).filter(|value| is_truthy(value)).map(to_text).unwrap_or_default()
    };
    if let Some(filter) = &options.filter {
        let filter = filter.to_lowercase();
        test_cases.retain(|test_case| {
            format!("{} {} {}", text(test_case, "name"), text(test_case, "customApiName"), target_of(test_case))
                .to_lowercase()
                .contains(&filter)
        });
    }
    test_cases.sort_by(|a, b| crate::sorting::locale_compare(&text(a, "name"), &text(b, "name")));
    if !options.test_case_ids.is_empty() {
        let order: HashMap<&str, usize> =
            options.test_case_ids.iter().enumerate().map(|(index, id)| (id.as_str(), index)).collect();
        test_cases.sort_by_key(|test_case| order.get(text(test_case, "_id").as_str()).copied().unwrap_or(0));
    }
    Ok(test_cases)
}

/// The target of a test case : its custom API or its utility class, with the folder of the class when the test case says it
/// (`cloud/AccessUtils`).
fn target_of(test_case: &Document) -> String {
    let given = |name: &str| test_case.get(name).filter(|value| is_truthy(value)).map(to_text);
    given("customApiName").unwrap_or_else(|| {
        let folder = given(crate::sites::hooks::utility_classes::CLASS_FOLDER).unwrap_or_default();
        given("utilityClassName").map(|name| format!("{folder}{name}")).unwrap_or_default()
    })
}

/// The file loaded without running its tests, for their names (`planTestCase`). `timeout_ms` : how long it may take.
async fn plan_test_case(app: &Arc<App>, user: &Document, test_case: &Document, timeout_ms: u64) -> Document {
    let mut item = doc! {
        "_id": test_case.get("_id").map(to_text).unwrap_or_default(),
        "name": test_case.get("name").cloned().unwrap_or(Bson::Null),
        "testCaseType": test_case.get("testCaseType").cloned().unwrap_or(Bson::Undefined),
        "target": target_of(test_case),
        "smallTests": [],
    };
    match run_in_sandbox(app, user, test_case, timeout_ms, true).await {
        Ok(res) => match res.get("output") {
            Some(Bson::Array(tests)) => {
                let names: Vec<Bson> = tests
                    .iter()
                    .map(|test| test.as_document().and_then(|test| test.get("name")).cloned().unwrap_or(Bson::Null))
                    .collect();
                item.insert("smallTests", names);
            }
            _ => {
                item.insert("planError", NO_TESTS_HINT);
            }
        },
        Err(thrown) => {
            item.insert("planError", message_of_thrown(&thrown));
        }
    }
    item
}

/// What is said of a test case which gives no list of tests : how its tests are written.
const NO_TESTS_HINT: &str = "The test case does not export an array of tests : `module.exports = [{ name: '...', code: async (g) => { ... } }]`.";

async fn run_test_case(app: &Arc<App>, user: &Document, test_case: &Document, timeout_ms: u64) -> Document {
    let started_at = now();
    match run_in_sandbox(app, user, test_case, timeout_ms, false).await {
        Ok(res) => {
            let small: Vec<Document> = match res.get("output") {
                Some(Bson::Array(tests)) => tests.iter().map(small_test_result).collect(),
                _ => Vec::new(),
            };
            let logs = res.get_array("logs").ok().cloned();
            file_result(test_case, small, now() - started_at, None, None, logs)
        }
        Err(thrown) => {
            let error = match &thrown {
                Thrown::Errors(errors) => errors.first().cloned().map(Bson::Document),
                _ => None,
            };
            file_result(test_case, Vec::new(), now() - started_at, Some(message_of_thrown(&thrown)), error, None)
        }
    }
}

/// One run of the file in the sandbox of the account, with the test case in the request so its mocks are in
/// effect (`runInSandbox`). Gives `g.res`. `timeout_ms` : how long it may take.
async fn run_in_sandbox(
    app: &Arc<App>,
    user: &Document,
    test_case: &Document,
    timeout_ms: u64,
    list_only: bool,
) -> Outcome<Document> {
    let request_id = uuid::Uuid::new_v4().to_string();
    let headers = doc! { crate::consts::header::REQUEST_ID: &request_id };
    let code = CodeToRun {
        code: am_sandbox::Code {
            api_category: CATEGORY.to_owned(),
            code: test_case.get_str("testCaseCodeJS").unwrap_or_default().to_owned(),
            source_map: test_case.get_str("testCaseCodeMap").ok().filter(|map| !map.is_empty()).map(str::to_owned),
            name: test_case.get("name").map(to_text),
            ..am_sandbox::Code::default()
        },
        // A test case runs in the language it is written in, on the runtime it names.
        language: crate::code::language_of(test_case),
        runtime: crate::code::runtime_of(test_case),
        ..CodeToRun::default()
    };
    let mut exchange = Exchange {
        req: doc! {
            "testCase": test_case.clone(),
            "testCaseListOnly": list_only,
            "headers": headers,
            "requestId": &request_id,
        },
        res: Document::new(),
        quiet: false,
        ..Exchange::default()
    };
    crate::code::run(app, CATEGORY, user, &[code], &mut exchange, timeout_ms).await?;
    Ok(exchange.res)
}

/// The last covered request of a run tells the sandbox it can stop its profiler (`endCoverageInSandbox`).
async fn end_coverage_in_sandbox(app: &Arc<App>, user: &Document, run_id: &str, timeout_ms: u64) {
    let code = CodeToRun {
        code: am_sandbox::Code {
            api_category: CATEGORY.to_owned(),
            code: coverage::COVERAGE_END_CODE.to_owned(),
            name: Some("coverage end".to_owned()),
            ..am_sandbox::Code::default()
        },
        ..CodeToRun::default()
    };
    let mut exchange = Exchange {
        req: doc! { "headers": {}, "coverage": { "sessionId": run_id, "end": true } },
        res: Document::new(),
        ..Exchange::default()
    };
    let _ = crate::code::run(app, CATEGORY, user, &[code], &mut exchange, timeout_ms).await;
}

/// One small test as the run reports it (`smallTestResult`).
fn small_test_result(out: &Bson) -> Document {
    let empty = Document::new();
    let out = out.as_document().unwrap_or(&empty);
    let passed = out.get("smallTestCasePass") == Some(&Bson::Boolean(true));
    let mut result = doc! {
        "name": out.get("name").cloned().unwrap_or(Bson::Undefined),
        "testCasePass": passed,
        "durationMS": out.get("durationMS").cloned().unwrap_or(Bson::Undefined),
        "codeMocks": out.get("mockMethods").cloned().unwrap_or(Bson::Undefined),
    };
    if !passed {
        let error = match out.get("error") {
            Some(Bson::Array(errors)) => errors.first().cloned(),
            other => other.cloned(),
        };
        let field = |name: &str| error.as_ref().and_then(Bson::as_document).and_then(|error| error.get(name)).cloned();
        result.insert("expected", printed(field("expected").as_ref()));
        result.insert("actual", printed(field("actual").as_ref()));
        result.insert("message", message_of(&error.clone().unwrap_or(Bson::Undefined)));
        result.insert("stack", field("stack").unwrap_or(Bson::Undefined));
    }
    result
}

/// One file as the run reports it (`fileResult`).
fn file_result(
    test_case: &Document,
    small: Vec<Document>,
    duration_ms: i64,
    message: Option<String>,
    error: Option<Bson>,
    logs: Option<Vec<Bson>>,
) -> Document {
    let passed = message.is_none() && small.iter().all(|test| test.get_bool("testCasePass").unwrap_or(false));
    let mut result = doc! {
        "_id": test_case.get("_id").map(to_text).unwrap_or_default(),
        "name": test_case.get("name").cloned().unwrap_or(Bson::Null),
        "testCaseType": test_case.get("testCaseType").cloned().unwrap_or(Bson::Undefined),
        "target": target_of(test_case),
        "testCasePass": passed,
        "smallTestCases": small,
        "durationMS": duration_ms,
    };
    if let Some(logs) = logs.filter(|logs| !logs.is_empty()) {
        result.insert("logs", logs);
    }
    if let Some(message) = message {
        result.insert("message", message);
        if let Some(Bson::Document(error)) = error {
            result.insert("stack", error.get("stack").cloned().unwrap_or(Bson::Undefined));
            if let Some(expected) = error.get("expected").filter(|value| !matches!(value, Bson::Undefined)) {
                result.insert("expected", printed(Some(expected)));
            }
            if let Some(actual) = error.get("actual").filter(|value| !matches!(value, Bson::Undefined)) {
                result.insert("actual", printed(Some(actual)));
            }
        }
    }
    result
}

/// The numbers of a run (`summarize`) : a file which failed as a whole counts its planned tests as failed.
#[must_use]
pub fn summarize(results: &[Document], plan: &[Document], duration_ms: i64) -> Document {
    let (mut total, mut passed, mut failed, mut files_failed) = (0_i64, 0_i64, 0_i64, 0_i64);
    for result in results {
        if !result.get_bool("testCasePass").unwrap_or(false) {
            files_failed += 1;
        }
        for test in result
            .get_array("smallTestCases")
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter_map(Bson::as_document)
        {
            total += 1;
            if test.get_bool("testCasePass").unwrap_or(false) {
                passed += 1;
            } else {
                failed += 1;
            }
        }
    }
    for result in results {
        let empty = result.get_array("smallTestCases").map_or(true, Vec::is_empty);
        if result.contains_key("message") && empty {
            let id = result.get("_id");
            if let Some(planned) = plan.iter().find(|item| item.get("_id") == id) {
                let count = int(planned.get_array("smallTests").map_or(0, Vec::len));
                total += count;
                failed += count;
            }
        }
    }
    doc! {
        "total": total, "passed": passed, "failed": failed, "testCases": int(plan.len()), "testCasesFailed": files_failed,
        "durationMS": duration_ms,
    }
}

/// Every browser tab of the account is told a step of a run (`notifyBrowserOnTestRunProgress`) : on the key of
/// each of their sockets, in the Redis of the installation.
async fn emit(app: &App, user: &str, progress: Document, watcher: Option<Watcher<'_>>) {
    if let Some(watcher) = watcher {
        watcher(progress.clone());
    }
    let Some(mut connection) = app.events.connection().await else { return };
    let keys = crate::ws::registry::tabs_of(app, user).await;
    if keys.is_empty() {
        return;
    }
    let message = am_value::json::document_to_string(&doc! {
        "type": "BROWSER_DATA_REQ_RES",
        "response": { "eventType": "BROWSER_TEST_RUN_PROGRESS", "eventData": progress },
    });
    for key in keys {
        let _: redis::RedisResult<i64> =
            redis::cmd("PUBLISH").arg(&key).arg(&message).query_async(&mut connection).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_run_which_panics_is_not_going_on_for_ever() {
        let (app, _root) = crate::testing::app().await;
        let begin = |run: &str, user: &str| {
            app.test_runs.runs.lock().insert(run.to_owned(), Active { user: user.to_owned(), cancelled: false });
            app.test_runs.of_users.lock().insert(user.to_owned(), run.to_owned());
        };
        // A run which panics : the account may start another one.
        begin("run_1", "account");
        assert!(app.test_runs.is_running("account"));
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _going = Going { app: &app, run_id: "run_1".to_owned(), user_id: "account".to_owned() };
            panic!("on purpose");
        }));
        assert!(panicked.is_err());
        assert!(!app.test_runs.is_running("account"));
        assert!(app.test_runs.runs.lock().is_empty());
        // A run which ended as it should took itself out : the run the account started since is not touched.
        begin("run_2", "account");
        drop(Going { app: &app, run_id: "run_1".to_owned(), user_id: "account".to_owned() });
        assert!(app.test_runs.is_running("account"));
        assert_eq!(app.test_runs.of_users.lock().get("account").map(String::as_str), Some("run_2"));
    }

    #[test]
    fn options_keep_what_is_valid() {
        let options = Options::of(Some(&doc! {
            "runId": "run_1", "testCaseIds": ["6ac32e8816cc3165e8583d73", "nope", 5], "filter": "  orders ",
            "timeoutMS": 999_999, "source": "BROWSER", "bail": true,
        }));
        assert_eq!(options.run_id.as_deref(), Some("run_1"));
        assert_eq!(options.test_case_ids, vec!["6ac32e8816cc3165e8583d73".to_owned()]);
        assert_eq!(options.filter.as_deref(), Some("orders"));
        assert_eq!(options.timeout_ms, MAX_TIMEOUT_MS);
        assert!(options.coverage && options.bail);
        let defaults =
            Options::of(Some(&doc! { "runId": "a b", "coverage": false, "source": "ELSEWHERE", "timeoutMS": -1 }));
        assert_eq!(defaults.run_id, None);
        assert!(!defaults.coverage);
        assert_eq!(defaults.source, "API");
        assert_eq!(defaults.timeout_ms, DEFAULT_TIMEOUT_MS);
    }

    #[test]
    fn a_file_which_failed_as_a_whole_counts_its_planned_tests() {
        let plan = vec![doc! { "_id": "a", "smallTests": ["x", "y"] }, doc! { "_id": "b", "smallTests": ["z"] }];
        let results = vec![
            doc! { "_id": "a", "testCasePass": false, "smallTestCases": [], "message": "boom" },
            doc! { "_id": "b", "testCasePass": true, "smallTestCases": [{ "testCasePass": true }] },
        ];
        let summary = summarize(&results, &plan, 5);
        assert_eq!(summary.get_i64("total").ok(), Some(3));
        assert_eq!(summary.get_i64("failed").ok(), Some(2));
        assert_eq!(summary.get_i64("passed").ok(), Some(1));
        assert_eq!(summary.get_i64("testCasesFailed").ok(), Some(1));
    }

    #[test]
    fn a_very_large_last_run_is_kept_with_the_totals_of_its_coverage_not_its_lines() {
        let file = |path: &str, count: usize| {
            let lines: Document = (1..=count).map(|line| (line.to_string(), Bson::Int64(1))).collect();
            doc! { "path": path, "totals": { "lines": int(count), "covered": int(count), "percent": 100 }, "lines": lines }
        };
        let small = doc! { "status": "PASSED", "coverage": { "files": [file("src/a.ts", 3)], "warnings": [] } };
        assert_eq!(kept_json(&small), am_value::json::document_to_string(&small), "kept as it is");

        let large = doc! {
            "status": "PASSED",
            "coverage": { "files": [file("src/a.ts", 250_000), file("src/b.py", 2)], "totals": { "lines": 250_002 }, "warnings": ["w"] },
        };
        assert!(am_value::json::document_to_string(&large).len() > LAST_RESULT_MAX_CHARS);
        let Ok(Bson::Document(kept)) = am_value::json::parse(&kept_json(&large)) else { panic!("JSON") };
        assert!(am_value::json::document_to_string(&kept).len() < LAST_RESULT_MAX_CHARS);
        let coverage = kept.get_document("coverage").expect("the coverage");
        let files: Vec<&Document> =
            coverage.get_array("files").expect("its files").iter().filter_map(Bson::as_document).collect();
        assert_eq!(files.len(), 2, "every file stays");
        assert!(files.iter().all(|file| file.get_document("lines").is_ok_and(Document::is_empty)), "without its lines");
        assert_eq!(
            files[0]
                .get_document("totals")
                .ok()
                .and_then(|totals| totals.get("lines"))
                .and_then(am_value::js::value::as_number),
            Some(250_000.0),
            "with its totals"
        );
        let warnings: Vec<&str> =
            coverage.get_array("warnings").expect("warnings").iter().filter_map(Bson::as_str).collect();
        assert_eq!(warnings.len(), 2);
        assert!(warnings[1].starts_with("The lines of the coverage were not kept with this run"), "{warnings:?}");
        // A large run without coverage is kept as it is.
        let mut without = large;
        without.remove("coverage");
        without.insert("plan", "x".repeat(LAST_RESULT_MAX_CHARS));
        assert_eq!(kept_json(&without), am_value::json::document_to_string(&without));
    }

    #[test]
    fn a_failed_small_test_shows_what_was_expected() {
        let out = Bson::Document(doc! {
            "name": "adds", "smallTestCasePass": false, "durationMS": 3,
            "error": { "message": "Expected values to be strictly equal", "expected": { "a": 1 }, "actual": 2, "stack": "AssertionError ..." },
        });
        let result = small_test_result(&out);
        assert_eq!(result.get_bool("testCasePass").ok(), Some(false));
        assert_eq!(result.get_str("expected").ok(), Some("{\n    \"a\": 1\n}"));
        assert_eq!(result.get_i32("actual").ok(), Some(2));
        assert_eq!(result.get_str("message").ok(), Some("Expected values to be strictly equal"));
        let passed = small_test_result(&Bson::Document(doc! { "name": "ok", "smallTestCasePass": true }));
        assert!(!passed.contains_key("message"));
    }
}
