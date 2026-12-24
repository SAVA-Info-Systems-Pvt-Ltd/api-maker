//! The automatic scans of the API Security Report (`SecurityAutoScanUtils`) : the accounts which have a local client
//! connected to this process are scanned on their own, as often as their last scan allows, when what a scan reads
//! changed. A report which changed is saved and sent to the local client : the backend commits nothing to the repository
//! of the account, the person does, from the Git page or with their own tools.
//!
//! A tick (every [`super::AUTO_SCAN_TICK_MS`]) looks at the local clients of the process. An account is looked at
//! once its next run is due; one count and one date per model tell whether anything changed since the last scan.
//! One scan at a time per account. Every outcome is written to the `autoScan` state of the report for the page.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use parking_lot::Mutex;
use std::time::Duration;

use bson::oid::ObjectId;
use bson::{Bson, Document, doc};
use sha1::{Digest, Sha1};

use am_value::js::value::{is_truthy, to_text};

use super::{
    AUTO_SCAN_FORCE_AFTER_MS, AUTO_SCAN_MIN_INTERVAL_MS, AUTO_SCAN_RETRY_AFTER_MS, AUTO_SCAN_TICK_MS, auto_scan_delay,
};
use crate::app::{App, collection};
use crate::error::Thrown;
use crate::sites::models::Model;

/// Shown as the author of the scans the loop runs (`SECURITY_AUTO_SCAN_AUTHOR`).
pub const AUTHOR: &str = "Automatic scan (local client connected)";

/// The models the snapshot of a scan is built from (`FINGERPRINT_MODELS`), and the ones only this backend reads : the
/// settings of the system APIs and every piece of code the scan of the code reads. A scheduler which changes is a scan
/// which is due, also when the live databases are not listed (no scan is forced then).
const FINGERPRINT_MODELS: [(&str, Model); 21] = [
    ("Instances", Model::Instances),
    ("Schemas", Model::Schemas),
    ("Groups", Model::Groups),
    ("ApiUsers", Model::ApiUsers),
    ("AuthProviders", Model::TokenGenerators),
    ("InstanceApiSettings", Model::InstanceApiSettings),
    ("InstanceHooks", Model::InstanceHooks),
    ("DatabaseHooks", Model::DatabaseHooks),
    ("CollectionHooks", Model::CollectionHooks),
    ("InstanceApiHooks", Model::InstanceApiHooks),
    ("CustomApis", Model::CustomApis),
    ("Secrets", Model::Secrets),
    ("Users", Model::Users),
    ("SystemApiSettings", Model::SystemApiSettings),
    ("SystemApiHooks", Model::SystemApiHooks),
    ("Schedulers", Model::Schedulers),
    ("Events", Model::AmEvents),
    ("WebSocketEvents", Model::WebSocketEvents),
    ("UtilityClasses", Model::UtilityClasses),
    ("ProcessInitializers", Model::ProcessInitializers),
    ("DatabaseMigrations", Model::DatabasesMigrations),
];

/// What the loop remembers of one account between ticks (`IAutoScanMemory`).
#[derive(Debug, Default, Clone)]
struct Memory {
    running: bool,
    last_fingerprint: Option<String>,
    last_run_at: Option<i64>,
    last_duration_ms: Option<i64>,
    next_run_at: Option<i64>,
}

static MEMORIES: LazyLock<Mutex<HashMap<String, Memory>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn memory_of(user_id: &str) -> Memory {
    MEMORIES.lock().get(user_id).cloned().unwrap_or_default()
}

fn keep(user_id: &str, memory: Memory) {
    MEMORIES.lock().insert(user_id.to_owned(), memory);
}

/// Forgets what the loop remembers of an account (`forget`).
pub fn forget(user_id: &str) {
    MEMORIES.lock().remove(user_id);
}

/// What starts a cycle (`ICycleOptions`).
#[derive(Debug, Clone, Copy)]
pub enum Trigger {
    /// A tick of the loop.
    Tick,
    /// The route of the page : `force` scans even when nothing changed and when automatic scans are off.
    Route {
        /// `force`
        force: bool,
    },
}

/// A scan as short as this runs again a few seconds after a save, instead of when the loop looks the next time.
const SHORT_MS: i64 = 3_000;
/// How long after a save : the next files of the same change are there by then.
const AFTER_A_SAVE_MS: i64 = 5_000;
/// The accounts a scan after a save is on its way for.
static SOON: LazyLock<Mutex<std::collections::HashSet<String>>> = LazyLock::new(Mutex::default);

/// Told when a local client saved something of an account : where a scan is short, one runs a few seconds later. What it
/// takes of the server stays a small part : the pause between two of them is ten times what the last one took at least.
pub(crate) fn after_a_save(app: &Arc<App>, user: &Arc<Document>) {
    let (app, user) = (Arc::downgrade(app), Arc::clone(user));
    tokio::spawn(async move {
        let Some(admin) = (match app.upgrade() {
            Some(app) => crate::sites::hooks::local_client::admin_of(&app, &user).await.ok().flatten(),
            None => None,
        }) else {
            return;
        };
        let id = admin.get("_id").map(to_text).unwrap_or_default();
        let memory = memory_of(&id);
        // A long one waits for the loop. One which is on its way reads what is saved until then.
        if memory.last_duration_ms.is_some_and(|last| last > SHORT_MS) || !SOON.lock().insert(id.clone()) {
            return;
        }
        let since = memory.last_run_at.map_or(i64::MAX, |last| now_ms().saturating_sub(last));
        let pause = memory.last_duration_ms.unwrap_or(0).saturating_mul(10).saturating_sub(since);
        let wait = AFTER_A_SAVE_MS.max(pause);
        tokio::time::sleep(Duration::from_millis(u64::try_from(wait).unwrap_or(0))).await;
        SOON.lock().remove(&id);
        let Some(app) = app.upgrade() else { return };
        // While another one runs, the loop does it at its next look.
        if memory_of(&id).running || crate::git::is_pulling(&id) {
            if let Some(memory) = MEMORIES.lock().get_mut(&id) {
                memory.next_run_at = Some(now_ms());
            }
            return;
        }
        let _ = run_cycle(&app, &admin, Trigger::Tick).await;
    });
}

/// How long who asks for a scan waits for the one which runs already.
const ANOTHER_ONE_ENDS_WITHIN: Duration = Duration::from_secs(300);

/// A scan a local client asks for (`npm run security`), whatever changed and whatever the settings say of automatic ones :
/// once the one which may run has ended. What came of it, with the open findings.
pub(crate) async fn asked(app: &Arc<App>, admin: &Document) -> Document {
    let started = std::time::Instant::now();
    loop {
        let ran = run_cycle(app, admin, Trigger::Route { force: true }).await;
        if ran.get_str("outcome").ok() != Some("BUSY") || started.elapsed() > ANOTHER_ONE_ENDS_WITHIN {
            let mut told = told_of(&ran);
            if let Ok(report) = ran.get_document("report") {
                told.insert("findings", super::report_files::open_findings(report));
            }
            return told;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}

/// What a local client is told of a scan : what came of it, when, and what is open.
fn told_of(ran: &Document) -> Document {
    let mut out = Document::new();
    for name in ["outcome", "message"] {
        out.insert(name, ran.get(name).cloned().unwrap_or(Bson::Null));
    }
    out.insert("at", bson::DateTime::now().try_to_rfc3339_string().unwrap_or_default());
    if let Ok(state) = ran.get_document("state") {
        out.insert("durationMs", state.get("lastDurationMs").cloned().unwrap_or(Bson::Null));
    }
    let summary =
        ran.get_document("report").and_then(|report| report.get_document("summary")).cloned().unwrap_or_default();
    for name in ["score", "grade", "open", "skipped", "fixed", "counts", "nextGrade", "progress"] {
        if let Some(value) = summary.get(name).filter(|value| !matches!(value, Bson::Null | Bson::Undefined)) {
            out.insert(name, value.clone());
        }
    }
    out
}

/// Tells the local clients of an account that a scan ran : they print it, so nobody has to guess whether the report looked
/// again.
async fn tell_local_clients(app: &Arc<App>, admin: &Document, ran: &Document) {
    let id = admin.get("_id").map(to_text);
    let message =
        doc! { "type": "LC_DATA_REQ_RES", "response": { "eventType": "LC_SECURITY_STATE", "eventData": told_of(ran) } };
    let mut told: Vec<String> = Vec::new();
    for user in app.ws_clients.local_client_users() {
        let user_id = user.get("_id").map(to_text).unwrap_or_default();
        if told.contains(&user_id) {
            continue;
        }
        let Ok(Some(of)) = crate::sites::hooks::local_client::admin_of(app, &user).await else { continue };
        if of.get("_id").map(to_text) == id {
            crate::git::files::publish_to_local_clients(app, &user_id, &message, None).await;
            told.push(user_id);
        }
    }
}

/// Starts the loop of the process.
pub fn start(app: &Arc<App>) {
    let state = Arc::downgrade(app);
    crate::background::forever("the automatic scans of security", move || {
        let state = state.clone();
        async move {
            let mut every = tokio::time::interval(Duration::from_millis(AUTO_SCAN_TICK_MS));
            every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            every.tick().await;
            loop {
                every.tick().await;
                let Some(app) = state.upgrade() else { return };
                tick(&app).await;
            }
        }
    });
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// One look at the local clients of the process (`tick`).
pub async fn tick(app: &Arc<App>) {
    let now = now_ms();
    for admin in connected_admins(app).await {
        let id = admin.get("_id").map(to_text).unwrap_or_default();
        let memory = memory_of(&id);
        if memory.running || crate::git::is_pulling(&id) || memory.next_run_at.is_some_and(|next| now < next) {
            continue;
        }
        let _ = run_cycle(app, &admin, Trigger::Tick).await;
    }
}

/// The administrators of the accounts which have a local client connected to this process (`connectedAdmins`) :
/// the connection may be the one of a developer of the account.
async fn connected_admins(app: &Arc<App>) -> Vec<Document> {
    let mut admins: Vec<Document> = Vec::new();
    for user in app.ws_clients.local_client_users() {
        let Ok(Some(admin)) = crate::sites::hooks::local_client::admin_of(app, &user).await else { continue };
        let id = admin.get("_id").map(to_text);
        if !admins.iter().any(|known| known.get("_id").map(to_text) == id) {
            admins.push(Document::clone(&admin));
        }
    }
    admins
}

/// One cycle for one account (`runCycle`) : is a scan wanted, did its inputs change, the scan. Never fails : what
/// happened is the outcome (`ISecurityAutoScanRunResponse`).
#[am_boxed::boxed]
pub async fn run_cycle(app: &Arc<App>, given: &Document, trigger: Trigger) -> Document {
    let id = given.get("_id").map(to_text).unwrap_or_default();
    // Looked at and noted in one step : two cycles of an account never start side by side.
    let begun = {
        let mut memories = MEMORIES.lock();
        let memory = memories.entry(id.clone()).or_default();
        if memory.running {
            None
        } else {
            memory.running = true;
            Some(memory.clone())
        }
    };
    let Some(mut memory) = begun else {
        return doc! { "outcome": "BUSY", "message": "A scan of this account is already running.", "state": Bson::Null, "report": Bson::Null };
    };
    // The cycle goes on until this value goes, however the cycle ends : an account whose cycle panicked would be
    // answered `BUSY` for ever.
    let cycling = Cycling(id.clone());
    let answer = cycle(app, given, trigger, &mut memory).await;
    memory.running = false;
    keep(&id, memory);
    drop(cycling);
    // A look which found nothing to do is no news.
    if matches!(answer.get_str("outcome"), Ok("CHANGED" | "UNCHANGED" | "FAILED")) {
        tell_local_clients(app, given, &answer).await;
    }
    answer
}

/// An account a cycle is going on for, for as long as this value lives.
struct Cycling(String);

impl Drop for Cycling {
    fn drop(&mut self) {
        if let Some(memory) = MEMORIES.lock().get_mut(&self.0) {
            memory.running = false;
        }
    }
}

async fn cycle(app: &Arc<App>, given: &Document, trigger: Trigger, memory: &mut Memory) -> Document {
    let now = now_ms();
    let force = matches!(trigger, Trigger::Route { force: true });
    // Fresh : the switches of the administrator are read by the scan.
    let object_id = given
        .get_object_id("_id")
        .ok()
        .or_else(|| given.get_str("_id").ok().and_then(|id| ObjectId::parse_str(id).ok()));
    let fresh = match object_id {
        Some(object_id) => app
            .meta
            .database()
            .collection::<Document>(collection::USERS)
            .find_one(doc! { "_id": object_id, "active": true })
            .await
            .ok()
            .flatten(),
        None => None,
    };
    let admin = Arc::new(fresh.unwrap_or_else(|| given.clone()));
    let report = match object_id {
        Some(object_id) => super::scan::get_report(app, object_id).await.ok().flatten(),
        None => None,
    };
    let settings =
        super::report::effective_settings(report.as_ref().and_then(|report| report.get_document("settings").ok()));
    let mut state = doc! { "runs": 0, "changedRuns": 0 };
    if let Some(Bson::Document(kept)) = report.as_ref().and_then(|report| report.get("autoScan")) {
        for (key, value) in kept {
            state.insert(key.clone(), value.clone());
        }
    }
    // What a version which committed the report left in its state : nothing commits any more.
    state.remove("commit");
    state.insert("lastCheckedAt", bson::DateTime::from_millis(now));

    if !settings.get("autoScan").is_some_and(is_truthy) && !force {
        memory.next_run_at = Some(now + AUTO_SCAN_MIN_INTERVAL_MS);
        return finish(
            app,
            report,
            state,
            memory,
            "DISABLED",
            "Automatic scans are off in the settings of the report.",
        )
        .await;
    }

    let fingerprint = fingerprint(app, &admin).await;
    let since_last_run = memory.last_run_at.map_or(i64::MAX, |last| now - last);
    // Without the live catalog the inputs are the documents alone, and their fingerprint is exact.
    let force_after =
        if settings.get("includeLiveCatalog").is_some_and(is_truthy) { AUTO_SCAN_FORCE_AFTER_MS } else { i64::MAX };
    if !force
        && report.is_some()
        && Some(&fingerprint) == memory.last_fingerprint.as_ref()
        && since_last_run < force_after
    {
        memory.next_run_at = Some(now + auto_scan_delay(memory.last_duration_ms.unwrap_or(0)));
        return finish(app, report, state, memory, "NO_INPUT_CHANGE", "Nothing changed since the last scan.").await;
    }

    let scanned =
        super::scan::scan_detailed(app, &admin, AUTHOR, Some(&settings), Vec::new(), &Document::new(), true).await;
    let scanned = match scanned {
        Ok(scanned) => scanned,
        Err(thrown) => {
            memory.last_run_at = Some(now);
            memory.next_run_at = Some(now + AUTO_SCAN_RETRY_AFTER_MS);
            state.insert("lastRunAt", bson::DateTime::from_millis(now));
            increment(&mut state, "runs");
            let message = format!("The scan failed : {}", error_message(&thrown));
            return finish(app, report, state, memory, "FAILED", &message).await;
        }
    };
    memory.last_fingerprint = Some(fingerprint);
    memory.last_run_at = Some(now);
    memory.last_duration_ms = Some(scanned.duration_ms);
    memory.next_run_at = Some(now + auto_scan_delay(scanned.duration_ms));
    state.insert("lastRunAt", bson::DateTime::from_millis(now));
    state.insert("lastDurationMs", scanned.duration_ms);
    increment(&mut state, "runs");
    let summary = scanned.report.get_document("summary").cloned().unwrap_or_default();
    let shown = |key: &str| summary.get(key).map_or_else(|| "undefined".to_owned(), to_text);
    let open = summary.get("open").map(to_text);
    let message = if scanned.changed {
        format!(
            "The report changed : score {} / 100, {} open finding{}.",
            shown("score"),
            shown("open"),
            if open.as_deref() == Some("1") { "" } else { "s" }
        )
    } else {
        "The report did not change.".to_owned()
    };
    if scanned.changed {
        increment(&mut state, "changedRuns");
        state.insert("lastChangeAt", bson::DateTime::from_millis(now));
    }
    let outcome = if scanned.changed { "CHANGED" } else { "UNCHANGED" };
    finish(app, Some(scanned.report), state, memory, outcome, &message).await
}

fn increment(state: &mut Document, key: &str) {
    let count = state.get(key).map_or(0.0, am_value::js::value::to_number);
    #[expect(clippy::cast_possible_truncation, reason = "a count of runs")]
    state.insert(key, (count + 1.0) as i32);
}

/// `errorMessage` : the messages of what a scan threw.
fn error_message(thrown: &Thrown) -> String {
    match thrown {
        Thrown::Errors(errors) => errors
            .iter()
            .map(|error| {
                error
                    .get("message")
                    .filter(|message| is_truthy(message))
                    .map_or_else(|| "[object Object]".to_owned(), to_text)
            })
            .collect::<Vec<_>>()
            .join(" ; "),
        other => crate::system::indexes::said(other),
    }
}

/// The outcome written to the state of the report (`finish`, `setAutoScanState`).
async fn finish(
    app: &App,
    report: Option<Document>,
    mut state: Document,
    memory: &Memory,
    outcome: &str,
    message: &str,
) -> Document {
    state.insert("lastOutcome", outcome);
    state.insert("lastMessage", message);
    match memory.next_run_at {
        Some(next) => state.insert("nextRunAt", bson::DateTime::from_millis(next)),
        None => state.remove("nextRunAt"),
    };
    let mut report = report;
    if let Some(report) = &mut report {
        let id = report.get("_id").cloned().unwrap_or(Bson::Null);
        let set = doc! { "$set": { "autoScan": state.clone(), "updatedAt": bson::DateTime::now() } };
        let documents = app.meta.database().collection::<Document>(super::scan::MODEL);
        if let Err(error) = documents.update_one(doc! { "_id": id }, set).await {
            tracing::warn!(%error, "the state of the automatic scans could not be kept");
        }
        crate::sites::written(app, super::scan::MODEL).await;
        report.insert("autoScan", state.clone());
    }
    doc! {
        "outcome": outcome,
        "message": message,
        "state": state,
        "report": report.map_or(Bson::Null, Bson::Document),
    }
}

/// One count and one date of the last change per model, of every model the snapshot of a scan reads, hashed
/// (`fingerprint`); the secrets, which keep no dates, by their keys.
async fn fingerprint(app: &App, admin: &Document) -> String {
    let id = admin.get("_id").cloned().unwrap_or(Bson::Null);
    let mut parts: Vec<String> = Vec::with_capacity(FINGERPRINT_MODELS.len());
    for (name, model) in FINGERPRINT_MODELS {
        let filter = if model == Model::Users {
            doc! { "_id": id.clone() }
        } else {
            doc! { "user": id.clone() }
        };
        let Ok(filter) = crate::sites::generic::cast_filter(model, &filter) else {
            parts.push(format!("{name}:-"));
            continue;
        };
        let documents = app.meta.database().collection::<Document>(model.spec().collection);
        if model == Model::Secrets {
            let rows: Vec<Document> = match documents.find(filter).projection(doc! { "keys": 1 }).await {
                Ok(cursor) => futures_util::TryStreamExt::try_collect(cursor).await.unwrap_or_default(),
                Err(_) => Vec::new(),
            };
            let mut contents: Vec<String> = rows
                .iter()
                .map(|row| row.get("keys").filter(|keys| !matches!(keys, Bson::Null)).map(to_text).unwrap_or_default())
                .collect();
            contents.sort();
            let digest = hex::encode(Sha1::digest(contents.join("\u{2}").as_bytes()));
            parts.push(format!("{name}:{}:{digest}", rows.len()));
            continue;
        }
        let count = documents.count_documents(filter.clone()).await.unwrap_or(0);
        let latest = documents
            .find_one(filter)
            .projection(doc! { "updatedAt": 1 })
            .sort(doc! { "updatedAt": -1 })
            .await
            .ok()
            .flatten();
        let updated =
            latest.and_then(|row| row.get_datetime("updatedAt").ok().map(|date| date.timestamp_millis())).unwrap_or(0);
        parts.push(format!("{name}:{count}:{updated}"));
    }
    hex::encode(Sha1::digest(parts.join("|").as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An account with a repository attached : a scan never reaches it. The repository is a port which counts who comes :
    /// a commit starts with a clone, and no scan may connect at all. What a version which committed left in the report
    /// goes with the next scan.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_scan_of_an_account_with_a_repository_never_reaches_the_repository() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let Some((app, _root)) = crate::testing::installation("auto_scan_no_commit").await else { return };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let port = listener.local_addr().expect("an address").port();
        let came = Arc::new(AtomicUsize::new(0));
        let counting = Arc::clone(&came);
        tokio::spawn(async move {
            while listener.accept().await.is_ok() {
                counting.fetch_add(1, Ordering::SeqCst);
            }
        });

        let person = crate::testing::person(&app, "ADMIN", "auto_scan_no_commit@example.com", "the password").await;
        let id = ObjectId::parse_str(person.get_str("_id").expect("an id")).expect("an id");
        let url = format!("http://tester:secret@127.0.0.1:{port}/account.git");
        let stored = am_crypto::fixed_iv::encrypt(&url, &app.settings.am.pass_db_encrypt_decrypt).expect("encrypted");
        let users = app.meta.database().collection::<Document>(collection::USERS);
        let git = doc! { "gitUrlWithCredentials": stored, "gitBranch": "main", "gitCommitUserEmail": "c@example.com" };
        users.update_one(doc! { "_id": id }, doc! { "$set": git }).await.expect("attached");

        let first = run_cycle(&app, &person, Trigger::Route { force: true }).await;
        let outcome = first.get_str("outcome").expect("an outcome").to_owned();
        assert!(outcome == "CHANGED" || outcome == "UNCHANGED", "{first}");

        // What an older version left : its switch, on, and the state of its commits.
        let reports = app.meta.database().collection::<Document>("am_security_reports");
        let left = doc! { "$set": { "settings.autoCommit": true, "autoScan.commit": { "lastCommitAt": 1 } } };
        reports.update_one(doc! { "user": id }, left).await.expect("the report of the account");

        let second = run_cycle(&app, &person, Trigger::Route { force: true }).await;
        assert_ne!(second.get_str("outcome").ok(), Some("FAILED"), "{second}");
        let report = reports.find_one(doc! { "user": id }).await.expect("read").expect("the report");
        let state = report.get_document("autoScan").expect("what the scans noted");
        assert!(!state.contains_key("commit"), "{state}");
        assert_eq!(came.load(Ordering::SeqCst), 0, "a scan connected to the repository");

        // A local client which syncs the account is no reason to commit either.
        let account = id.to_hex();
        let prefix = crate::ws::registry::local_clients_prefix(&account);
        let laptop = crate::ws::registry::Entry::listed_under(&prefix, "the laptop", "{}".to_owned());
        assert!(crate::ws::registry::keep(&app, &[&laptop], 60).await);
        assert_eq!(crate::ws::registry::local_client_channels(&app, &account, None).await.len(), 1);
        let third = run_cycle(&app, &person, Trigger::Route { force: true }).await;
        assert_ne!(third.get_str("outcome").ok(), Some("FAILED"), "{third}");
        assert_eq!(came.load(Ordering::SeqCst), 0, "a scan with a local client connected to the repository");
        crate::ws::registry::forget(&app, &[&laptop]).await;
    }

    #[test]
    fn a_cycle_which_panics_does_not_leave_its_account_busy() {
        let account = "the account of the test of a scan which panics";
        keep(account, Memory { running: true, last_run_at: Some(7), ..Memory::default() });
        let panicked = std::panic::catch_unwind(|| {
            let _cycling = Cycling(account.to_owned());
            panic!("on purpose");
        });
        assert!(panicked.is_err());
        // Not running any more, and what was known of the account is kept.
        let memory = memory_of(account);
        assert!(!memory.running);
        assert_eq!(memory.last_run_at, Some(7));
        forget(account);
        // An account nothing is known of : nothing to do.
        drop(Cycling("an account nobody scanned".to_owned()));
        assert!(!memory_of("an account nobody scanned").running);
    }

    #[test]
    fn errors_are_told_as_the_node_backend_tells_them() {
        let thrown = Thrown::Errors(vec![doc! { "message": "a" }, doc! { "code": 1 }]);
        assert_eq!(error_message(&thrown), "a ; [object Object]");
    }

    /// Every collection a scan reads (`scan::Read::of`, and the default secret) is one whose changes start the next
    /// scan : a scheduler or a public system API changed in the panel is seen at the next due scan.
    #[test]
    fn every_collection_a_scan_reads_is_watched() {
        let watched: Vec<&str> = FINGERPRINT_MODELS.iter().map(|(_, model)| model.spec().collection).collect();
        for read in [
            collection::INSTANCES,
            collection::SCHEMAS,
            collection::GROUPS,
            collection::API_USERS,
            collection::AUTH_PROVIDERS,
            collection::INSTANCE_API_SETTINGS,
            collection::INSTANCE_HOOKS,
            collection::DATABASE_HOOKS,
            collection::COLLECTION_HOOKS,
            collection::INSTANCE_API_HOOKS,
            collection::CUSTOM_APIS,
            collection::SECRETS,
            collection::USERS,
            collection::SYSTEM_API_SETTINGS,
            collection::SYSTEM_API_HOOKS,
            collection::SCHEDULERS,
            collection::EVENTS,
            collection::WEB_SOCKET_EVENTS,
            collection::UTILITY_CLASSES,
            collection::PROCESS_INITIALIZERS,
            collection::DATABASE_MIGRATIONS,
        ] {
            assert!(watched.contains(&read), "{read} is read by a scan and not watched");
        }
    }

    #[test]
    fn counts_go_up_from_what_was_kept() {
        let mut state = doc! { "runs": 2 };
        increment(&mut state, "runs");
        increment(&mut state, "changedRuns");
        assert_eq!(state, doc! { "runs": 3, "changedRuns": 1 });
    }
}
