//! The pull of a branch (`GitUtils.gitPullAndSyncBranch`, `GitPullProgressUtils`) : the items of an account replaced
//! by the ones of its branch, all in one transaction of MongoDB.
//!
//! The branch is cloned, the deployment lock of the account taken (one pull of an account at a time, in every
//! process of both backends), then, in stages, every row of each kind goes and the items of the branch are saved
//! as the panel saves them (their steps run, as a pull : `crate::db` hands the transaction to every read and write
//! on the way). A stage which reported errors stops the next ones and the transaction is rolled back; else it is
//! committed. The caches go, the sandboxes of the account are rebuilt, the tabs of the panel and the local client
//! are told. A tab which started the pull (`pullId`) is told each stage as it starts.

use std::collections::{BTreeSet, HashMap};
use std::panic::AssertUnwindSafe;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use bson::{Bson, Document, doc};
use futures_util::FutureExt as _;
use parking_lot::Mutex;

use am_value::js::value::{is_truthy, to_text};

use super::kinds::{REPO, SRC, SyncType};
use super::memfs::{MemFs, join};
use super::read::{ErrorMap, Reader};
use crate::app::App;
use crate::error::Thrown;
use crate::sites::generic::{self, Call, Operation, Origin};
use crate::sites::models::Model;

/// How long the deployment lock of a pull stays taken without being renewed (`gitPullLockLifetimeMs`).
const LOCK_LIFETIME: Duration = Duration::from_secs(120);

/// The deployment lock of the pulls of an account, in the Redis of the installation : taken while a pull writes the
/// items of the account, whichever server runs it.
#[must_use]
pub(crate) fn lock_key(user_id: &str) -> String {
    format!("AM:important:lock:git-pull-started:{user_id}")
}

/// The events of the cluster this process published while a pull ran (`gitPullEventQueue`) : they wait for its end.
static QUEUE: LazyLock<Mutex<Vec<(String, serde_json::Value)>>> = LazyLock::new(|| Mutex::new(Vec::new()));

/// Keeps an event of the cluster for the end of the pull which runs in this process (`publishClusterEvent` while
/// `isGitPullStarted`). `false` when no pull runs.
pub fn queued(kind: &str, data: &serde_json::Value) -> bool {
    if !super::is_any_pulling() {
        return false;
    }
    QUEUE.lock().push((kind.to_owned(), data.clone()));
    true
}

/// The percent of a pull at the start of each stage (`stagePercent`).
fn percent_of(stage: &str) -> i32 {
    match stage {
        "SANDBOX_WARMUP" => 3,
        "LOCK" => 10,
        "CLONING" => 13,
        "TRANSACTION_START" => 28,
        "ADMIN_USER" => 32,
        "CORE_APIS" => 36,
        "UTILITY_CLASSES" => 48,
        "EVENTS_AND_MASTERS" => 55,
        "SETTINGS_AND_HOOKS" => 62,
        "SSR_WEBSITES" => 72,
        "API_USERS" => 78,
        "COMMITTING" => 82,
        "MIGRATION_SCRIPTS" => 88,
        "CACHE_RESET" => 92,
        "POST_PROCESSING" => 97,
        "COMPLETED" | "FAILED" => 100,
        _ => 0,
    }
}

/// `formatDuration` : `1m 24s`, `5s`.
fn duration_label(millis: i64) -> String {
    if millis <= 0 {
        return "0s".to_owned();
    }
    #[expect(clippy::cast_possible_truncation, clippy::cast_precision_loss, reason = "seconds of a pull")]
    let seconds = (millis as f64 / 1000.0).round() as i64;
    let (minutes, seconds) = (seconds / 60, seconds % 60);
    if minutes > 0 { format!("{minutes}m {seconds}s") } else { format!("{seconds}s") }
}

/// What the tabs of the account are told of a pull a tab started (`IGitPullReporter`) : nothing without `pullId`.
struct Reporter<'a> {
    app: &'a App,
    /// The name of this server, found once : asking the system for it starts a program.
    server: String,
    pull_id: String,
    user_id: String,
    branch: Bson,
    started_by: Bson,
    started_at: i64,
    finished: bool,
    lines: Vec<String>,
    error_log: bool,
    published: usize,
    /// What the last attempt of the transaction did besides the items, which the log of the pull keeps (the items
    /// which got a guid of their own).
    notes: Vec<String>,
}

impl Reporter<'_> {
    async fn publish(&self, mut event: Document) {
        if self.pull_id.is_empty() {
            return;
        }
        let now = chrono::Utc::now().timestamp_millis();
        let mut progress = doc! {
            "pullId": self.pull_id.as_str(),
            "at": now,
            "elapsedMS": now - self.started_at,
            "branch": self.branch.clone(),
            "startedBy": self.started_by.clone(),
            "serverName": self.server.as_str(),
        };
        progress.extend(std::mem::take(&mut event));
        super::files::publish_to_browser_tabs(
            self.app,
            &self.user_id,
            "BROWSER_GIT_PULL_PROGRESS",
            Bson::Document(progress),
        )
        .await;
    }

    async fn stage(&mut self, stage: &str, message: &str, extra: Document) {
        // The steps of a pull with their moments, for who looks for where its time goes (`AM_LOG=am_core::git::pull=debug`).
        tracing::debug!(stage, elapsed_ms = chrono::Utc::now().timestamp_millis() - self.started_at, "{message}");
        self.flush().await;
        let mut event = doc! { "eventType": "STAGE", "stage": stage, "message": message, "percent": percent_of(stage) };
        event.extend(extra);
        self.publish(event).await;
    }

    fn log(&mut self, chunk: &str, error: bool) {
        tracing::debug!(elapsed_ms = chrono::Utc::now().timestamp_millis() - self.started_at, "{chunk}");
        if self.pull_id.is_empty() || chunk.is_empty() || self.published >= 5_000 {
            return;
        }
        for line in chunk.split('\n') {
            let line = line.strip_suffix('\r').unwrap_or(line).trim_end();
            if line.is_empty() {
                continue;
            }
            let line = if line.chars().count() > 2_000 {
                format!("{} …", line.chars().take(2_000).collect::<String>())
            } else {
                line.to_owned()
            };
            self.lines.push(line);
        }
        self.error_log |= error;
    }

    async fn flush(&mut self) {
        if self.pull_id.is_empty() || self.lines.is_empty() {
            return;
        }
        let lines = std::mem::take(&mut self.lines);
        let error = std::mem::take(&mut self.error_log);
        self.published += lines.len();
        self.publish(doc! { "eventType": "LOG", "logLines": lines, "isErrorLog": error }).await;
    }

    /// `reportPullFinished` : the last stage and the outcome, once.
    async fn finished(&mut self, success: bool, message: &str, error: Option<&str>, count: i64) {
        if self.finished {
            return;
        }
        self.finished = true;
        let extra = match error {
            Some(error) => doc! { "error": error },
            None => doc! { "error": Bson::Undefined },
        };
        self.stage(if success { "COMPLETED" } else { "FAILED" }, message, extra).await;
        self.flush().await;
        let mut event = doc! { "eventType": "FINISHED", "success": success, "message": message };
        event.insert("error", error.map_or(Bson::Undefined, Bson::from));
        event.insert("errorCount", count);
        event.insert("percent", 100);
        // What else was done for the branch.
        event.insert("notes", self.notes.clone());
        self.publish(event).await;
    }
}

fn hostname() -> String {
    std::process::Command::new("hostname")
        .output()
        .ok()
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .unwrap_or_default()
}

/// What a pull ends with when it fails : what the route answers (`errors` of the answer).
#[derive(Debug)]
pub enum Failed {
    /// An `Error` (`Git pull process is already in progress.`, `Deployment is already in progress.`, what a step
    /// threw) : its message.
    Message(String),
    /// The errors of the items, by their kinds (`errorMap`).
    Errors(ErrorMap),
    /// A list of errors (a clone which failed).
    List(Vec<Document>),
}

/// `gitPullAndSyncBranch` : `true` when every item of the branch was saved.
///
/// A pull is a future of 16 KB (what it read of the branch, its transaction, what it reports) : it stands on the
/// heap by itself, and the routes which start one hold where it is.
///
/// # Errors
///
/// [`Failed`] : the pull did not start, or what it reported (the transaction rolled back).
pub fn pull<'a>(
    app: &'a Arc<App>,
    user: &'a Document,
    without_secrets: bool,
    pull_id: &'a str,
) -> futures_util::future::BoxFuture<'a, Result<bool, Failed>> {
    Box::pin(pulled(app, user, without_secrets, pull_id))
}

/// [`pull`], as it is done.
async fn pulled(app: &Arc<App>, user: &Document, without_secrets: bool, pull_id: &str) -> Result<bool, Failed> {
    let user_id = user.get("_id").map(|id| to_text(&super::write::lean(id.clone()))).unwrap_or_default();
    let branch = user.get("gitBranch").cloned().unwrap_or(Bson::Undefined);
    let branch_text = to_text(&branch);
    let mut reporter = Reporter {
        app,
        server: if app.settings.am.server_name.is_empty() { hostname() } else { app.settings.am.server_name.clone() },
        pull_id: pull_id.chars().take(100).collect(),
        user_id: user_id.clone(),
        branch,
        started_by: user.get("email").cloned().unwrap_or(Bson::Undefined),
        started_at: chrono::Utc::now().timestamp_millis(),
        finished: false,
        lines: Vec::new(),
        error_log: false,
        published: 0,
        notes: Vec::new(),
    };
    // One pull at a time on a server : its future is held once. (The large futures inside it, the pull under its lock
    // and its stages in their transaction, are boxed where they start : boxing this one overflows the check of `Send`
    // of `pull_branch`.)
    let done = reported(app, user, &user_id, without_secrets, &mut reporter).await;
    if let Err(failed) = &done {
        let message = match failed {
            Failed::Message(message) => message.clone(),
            Failed::Errors(errors) => first_error(errors),
            Failed::List(list) => list.first().and_then(|error| error.get("message")).map(to_text).unwrap_or_default(),
        };
        reporter.finished(false, &format!("Git pull of branch '{branch_text}' failed"), Some(&message), 1).await;
    }
    reporter.flush().await;
    done
}

async fn reported(
    app: &Arc<App>,
    user: &Document,
    user_id: &str,
    without_secrets: bool,
    reporter: &mut Reporter<'_>,
) -> Result<bool, Failed> {
    let branch = user.get("gitBranch").map_or_else(|| "undefined".to_owned(), to_text);
    if super::is_any_pulling() {
        let busy = "Git pull process is already in progress. Please wait for few seconds.";
        reporter.finished(false, busy, Some(busy), 1).await;
        return Err(Failed::Message(busy.to_owned()));
    }
    let started = Instant::now();
    reporter.stage("QUEUED", &format!("Git pull of branch '{branch}' accepted"), Document::new()).await;
    let server = reporter.server.clone();
    reporter.log(&format!("Running on server : {server}"), false);

    reporter
        .stage(
            "SANDBOX_WARMUP",
            "Warming up a sandbox, so the pull itself does not have to wait for one",
            Document::new(),
        )
        .await;
    warm_up(app, user).await.map_err(|thrown| Failed::Message(crate::system::indexes::said(&thrown)))?;
    reporter.log("Sandbox is up and answering.", false);

    reporter.stage("LOCK", "Taking the deployment lock of this account", Document::new()).await;
    let key = lock_key(user_id);
    let Some(held) = crate::locks::try_take(&app.events, &key, LOCK_LIFETIME, 1).await else {
        let locked = "Deployment is already in progress.";
        reporter
            .finished(false, locked, Some("Another git pull of this account is holding the deployment lock."), 1)
            .await;
        return Err(Failed::Message(locked.to_owned()));
    };
    reporter.log("Deployment lock taken. No other pull of this account can start now.", false);
    let held = Arc::new(held);
    // The task which keeps the lock alive ends with this function, however it ends : a lock which is renewed for ever
    // keeps every pull of the account out, on every server.
    let keeper = {
        let app = Arc::clone(app);
        let held = Arc::clone(&held);
        crate::background::Kept::spawn(async move {
            loop {
                tokio::time::sleep(LOCK_LIFETIME / 3).await;
                crate::locks::extend(&app.events, &held, LOCK_LIFETIME).await;
            }
        })
    };
    // So does what the process says of the pull.
    let pulling = super::Pulling::of(user_id);
    // A pull which panics is a pull which failed : what it took is given back as for any other, and the caches and
    // the sandboxes are reset.
    let outcome = match AssertUnwindSafe(Box::pin(inside_lock(app, user, user_id, without_secrets, reporter, started)))
        .catch_unwind()
        .await
    {
        Ok(outcome) => outcome,
        Err(panic) => {
            let said = crate::background::said(panic.as_ref());
            tracing::error!(user = user_id, panic = %said, "a pull of git panicked : what it took is given back");
            Err(Failed::Message(format!("The pull was stopped by an error of the server : {said}")))
        }
    };
    // `cleanup` : the lock, the state of the process, the caches and the sandboxes, whatever happened. The task
    // which kept the lock alive has let go of it once it has ended : only then is the lock this function's to give
    // back (given back too early it stayed taken until its time was over, and the next pull was told a deployment
    // was in progress).
    keeper.stop().await;
    match Arc::try_unwrap(held) {
        Ok(held) => crate::locks::release(&app.events, held).await,
        Err(_) => tracing::warn!(
            user = user_id,
            "the deployment lock of a pull could not be given back : it ends with its time"
        ),
    }
    end_of_pull(app, user_id).await;
    drop(pulling);
    let (success, errors, general) = outcome?;
    finish(app, user, reporter, started, success, errors, general).await
}

/// The stages inside the lock, up to the end of the transaction : whether it was committed, the errors of the
/// items, the errors of the pull.
#[am_boxed::boxed]
async fn inside_lock(
    app: &Arc<App>,
    user: &Document,
    user_id: &str,
    without_secrets: bool,
    reporter: &mut Reporter<'_>,
    started: Instant,
) -> Result<(bool, ErrorMap, Vec<Bson>), Failed> {
    let _ = started;
    let branch = user.get("gitBranch").map_or_else(|| "undefined".to_owned(), to_text);
    reporter.stage("CLONING", &format!("Cloning branch '{branch}' from the repository"), Document::new()).await;
    let url = super::clone::url_of(user, &app.settings.am.pass_db_encrypt_decrypt);
    let cloned = match super::clone::clone(
        url.as_deref(),
        user.get("gitBranch").and_then(Bson::as_str).filter(|branch| !branch.is_empty()),
        false,
        1,
    )
    .await
    {
        Ok(cloned) => cloned,
        Err(Thrown::Errors(errors)) => {
            // A list of errors thrown : `${e}` of it.
            reporter.log("✖ [object Object]", true);
            let mut map = ErrorMap::new();
            map.insert("General", vec![Bson::Array(errors.into_iter().map(Bson::Document).collect())]);
            reporter
                .stage("COMMITTING", "Rolling the transaction back, the pull reported errors", Document::new())
                .await;
            reporter.log("✖ Nothing of this pull was stored.", true);
            reporter
                .stage(
                    "CACHE_RESET",
                    "Releasing the lock, resetting every cache and removing the sandboxes of this account",
                    Document::new(),
                )
                .await;
            return Ok((false, map, Vec::new()));
        }
        Err(other) => return Err(Failed::Message(crate::system::indexes::said(&other))),
    };
    reporter.log("Branch cloned into memory.", false);
    let recorded_before = recorder_scripts(app, user).await;

    // The indexes of API Maker's collections this server makes after its start change the collections the
    // transaction writes : they are waited for, as long as a pull can wait.
    if !crate::model_indexes::made(INDEXES_PATIENCE).await {
        reporter.log("The indexes of the collections are still being made on this server : the pull goes on.", false);
    }
    let mut attempt = 1;
    let (committed, errors, general) = loop {
        reporter.stage("TRANSACTION_START", "Opening the database transaction", Document::new()).await;
        let transaction =
            app.meta.database().start_transaction().await.map_err(|error| Failed::Message(error.to_string()))?;
        reporter.log(
            "Transaction open. Every change below is written inside it and nothing is visible until it commits.",
            false,
        );

        let mut reader = super::read::for_pull(app, cloned.fs.clone(), user, without_secrets);
        let mut general: Vec<Bson> = Vec::new();
        reporter.notes.clear();
        let (written, passing) =
            crate::db::scoped(&transaction, Box::pin(stages(app, user, user_id, &mut reader, &mut general, reporter)))
                .await;
        // The database ended the transaction itself, for a reason which passes : nothing was stored, and what the
        // writers said after that is only that their transaction was gone. The same work is done again.
        if passing && attempt < TRANSACTION_ATTEMPTS {
            if let Err(error) = transaction.abort().await {
                tracing::debug!(%error, "a transaction the database ended was not rolled back");
            }
            again(reporter, &mut attempt).await;
            continue;
        }
        let mut errors = std::mem::take(&mut reader.errors);
        if let Err(thrown) = written {
            let message = crate::system::indexes::said(&thrown);
            // `throw 'Admin user does not exist in git repository.'` : a text.
            if message == "Admin user does not exist in git repository." {
                general.push(Bson::String(message.clone()));
            } else {
                general.push(thrown_bson(thrown));
            }
            reporter.log(&format!("✖ {message}"), true);
        }
        if !general.is_empty() {
            errors.insert("General", general.clone());
        }

        let rolling = !errors.is_empty();
        reporter
            .stage(
                "COMMITTING",
                if rolling {
                    "Rolling the transaction back, the pull reported errors"
                } else {
                    "Committing the transaction"
                },
                Document::new(),
            )
            .await;
        match close(&transaction, &mut errors, &mut general).await {
            Closed::Committed => break (true, errors, general),
            Closed::RolledBack => break (false, errors, general),
            Closed::Passing(_) if attempt < TRANSACTION_ATTEMPTS => again(reporter, &mut attempt).await,
            Closed::Passing(error) => {
                let message = format!(
                    "The transaction of the git pull could not be committed, so nothing of this pull was stored. {error}"
                );
                general.push(Bson::Document(doc! { "message": message }));
                errors.insert("General", general.clone());
                break (false, errors, general);
            }
        }
    };
    reporter.log(
        if committed {
            "✔ Transaction committed. The database now holds what the branch holds."
        } else {
            "✖ Nothing of this pull was stored."
        },
        !committed,
    );
    if committed {
        for name in recorder_pulled(app, user, &recorded_before).await {
            reporter.log(
                &format!(
                    "The recorded changes of the migration script \"{name}\" changed : it is marked as not executed on this server, so its new changes are made on the next run (the ones made here already are skipped)."
                ),
                false,
            );
        }
    }
    reporter
        .stage(
            "CACHE_RESET",
            "Releasing the lock, resetting every cache and removing the sandboxes of this account",
            Document::new(),
        )
        .await;
    Ok((committed, errors, general))
}

/// The stages of the writes, in the transaction.
#[am_boxed::boxed]
async fn stages(
    app: &Arc<App>,
    user: &Document,
    user_id: &str,
    reader: &mut Reader<'_>,
    general: &mut Vec<Bson>,
    reporter: &mut Reporter<'_>,
) -> Result<(), Thrown> {
    // The command which opens the transaction on the server, alone.
    let users = app.meta.database().collection::<Document>(crate::app::collection::USERS);
    let filter = generic::cast_filter(Model::Users, &doc! { "_id": user_id })?;
    users.find_one(filter).await.map_err(crate::engine::mongo::exception)?;

    reporter.stage("ADMIN_USER", "Writing the admin user", Document::new()).await;
    let admin = crate::sites::hooks::local_client::admin_of(app, &Arc::new(user.clone())).await?;
    reader.read_kind(SyncType::AdminUser).await?;
    reporter.log(
        &format!(
            "✔ Admin user '{}'",
            admin.as_ref().and_then(|admin| admin.get("name")).map_or_else(|| "undefined".to_owned(), to_text)
        ),
        false,
    );

    reporter.stage("CORE_APIS", "Writing instances and custom APIs", Document::new()).await;
    let mut failed = 0;
    for (label, kind) in [("Instances", SyncType::Instances), ("Custom APIs", SyncType::CustomApis)] {
        settle(reader, kind, label, general, reporter, &mut failed).await;
    }
    reporter.stage("UTILITY_CLASSES", "Writing utility classes", Document::new()).await;
    settle(reader, SyncType::UtilityClasses, "Utility classes", general, reporter, &mut failed).await;
    // The id of the stage stays the one the panel knows.
    reporter.stage("EVENTS_AND_MASTERS", "Writing events and websocket events", Document::new()).await;
    for (label, kind) in [("WebSocket events", SyncType::EventsWs), ("Events", SyncType::Events)] {
        settle(reader, kind, label, general, reporter, &mut failed).await;
    }
    report_renewed(reader, reporter);
    if failed + count_errors(&reader.errors) > 0 {
        return Ok(());
    }

    reporter
        .stage(
            "SETTINGS_AND_HOOKS",
            "Writing schemas, groups, test cases, schedulers, settings and hooks",
            Document::new(),
        )
        .await;
    for (label, kind) in [
        ("Groups", SyncType::Groups),
        ("Test cases", SyncType::TestCases),
        ("API testing states", SyncType::ApiTestingStates),
    ] {
        settle(reader, kind, label, general, reporter, &mut failed).await;
    }
    let started = Instant::now();
    match security_skips(app, user, &reader.fs).await {
        Ok(()) => reporter
            .log(&format!("✔ API security report (skipped findings) · {}", duration_label(elapsed(started))), false),
        Err(thrown) => {
            let mut list = match reader.errors.get(SyncType::SecurityReport.name()) {
                Some(Bson::Array(list)) => list.clone(),
                _ => Vec::new(),
            };
            list.push(Bson::Document(doc! { "name": crate::security::REPORT_NAME, "errors": thrown_list(thrown) }));
            reader.errors.insert(SyncType::SecurityReport.name(), list);
        }
    }
    for (label, kind) in [
        ("Schedulers", SyncType::Schedulers),
        ("Schemas", SyncType::Schemas),
        ("Instance API settings", SyncType::InstanceApiSettings),
        ("Instance API hooks", SyncType::InstanceApiHooks),
        ("Instance hooks", SyncType::InstanceHooks),
        ("Database hooks", SyncType::DatabaseHooks),
        ("Collection hooks", SyncType::CollectionHooks),
        ("System API settings", SyncType::SystemApiSettings),
        ("System API hooks", SyncType::SystemApiHooks),
        ("Auth providers", SyncType::AuthProviders),
        ("Log profiles", SyncType::LogProfiles),
        ("Database migrations", SyncType::DbMigrations),
        ("Process initializers", SyncType::ProcessInitializers),
    ] {
        settle(reader, kind, label, general, reporter, &mut failed).await;
    }
    report_renewed(reader, reporter);
    if failed + count_errors(&reader.errors) > 0 {
        return Ok(());
    }
    // The hooks of an instance, of its databases, of their tables and of the APIs of a table run for the same
    // request : each document was checked for itself while it was written, all of them together are checked now
    // that the branch is written.
    if let Some(refused) = crate::sites::hooks::one_language::of_account(app, user).await? {
        reporter.log(&format!("✖ Hooks — {refused}"), true);
        general.push(thrown_bson(crate::sites::hooks::common::bad_request(refused)));
        return Ok(());
    }

    // The websites read the tables and the auth providers written above : they come after them.
    reporter.stage("SSR_WEBSITES", "Writing SSR websites", Document::new()).await;
    settle(reader, SyncType::SsrWebsites, "SSR websites", general, reporter, &mut failed).await;

    reporter.stage("API_USERS", "Writing API users and auto increments", Document::new()).await;
    settle(reader, SyncType::ApiUsers, "API users", general, reporter, &mut failed).await;
    report_renewed(reader, reporter);
    let started = Instant::now();
    match auto_increments(app, user, admin.as_deref(), &reader.fs).await {
        Ok(()) => reporter.log(&format!("✔ Auto increments · {}", duration_label(elapsed(started))), false),
        Err(thrown) => {
            reporter.log(&format!("✖ Auto increments — {}", crate::system::indexes::said(&thrown)), true);
            general.push(thrown_bson(thrown));
        }
    }
    // Every item of the branch is saved : the states of the API testing page of the items it has no more go now.
    if failed + count_errors(&reader.errors) == 0 && general.is_empty() {
        reader.drop_states_of_gone_items().await;
    }
    Ok(())
}

fn elapsed(started: Instant) -> i64 {
    i64::try_from(started.elapsed().as_millis()).unwrap_or(i64::MAX)
}

/// The items read so far which got a guid of their own, the branch giving theirs to another item of their part
/// ([`super::read::Renewed`]) : said in the log of the pull, and to the panel with what else the pull did.
fn report_renewed(reader: &mut Reader<'_>, reporter: &mut Reporter<'_>) {
    for renewed in std::mem::take(&mut reader.renewed) {
        let line = renewed.line();
        reporter.log(&line, false);
        reporter.notes.push(line);
    }
}

/// One writer of a stage, reported as it settles (`settleAll`) : a writer which threw counts as an error of the pull.
async fn settle(
    reader: &mut Reader<'_>,
    kind: SyncType,
    label: &str,
    general: &mut Vec<Bson>,
    reporter: &mut Reporter<'_>,
    failed: &mut usize,
) {
    let started = Instant::now();
    match reader.read_kind(kind).await {
        Ok(()) => reporter.log(&format!("✔ {label} · {}", duration_label(elapsed(started))), false),
        Err(thrown) => {
            reporter.log(&format!("✖ {label} — {}", crate::system::indexes::said(&thrown)), true);
            general.push(thrown_bson(thrown));
            *failed += 1;
        }
    }
}

/// How many items failed (`increaseErrorCounter`).
fn count_errors(errors: &ErrorMap) -> usize {
    errors.values().map(|items| items.as_array().map_or(0, Vec::len)).sum()
}

/// What a writer threw, as the error map holds it : a list of errors, or an error.
fn thrown_bson(thrown: Thrown) -> Bson {
    match thrown {
        Thrown::Errors(errors) => Bson::Array(errors.into_iter().map(Bson::Document).collect()),
        other => Bson::Document(doc! { "message": crate::system::indexes::said(&other) }),
    }
}

fn thrown_list(thrown: Thrown) -> Vec<Bson> {
    match thrown_bson(thrown) {
        Bson::Array(list) => list,
        other => vec![other],
    }
}

/// How often the transaction of a pull is opened : the database can end one by itself for a reason which passes (a
/// collection it writes got an index meanwhile, another write took a document first), and the same work then goes
/// through in a new one.
const TRANSACTION_ATTEMPTS: u32 = 5;

/// How long a pull waits for the indexes this server makes after its start.
const INDEXES_PATIENCE: Duration = Duration::from_secs(60);

/// Says that the transaction is opened again, and waits before it is : half a second, then twice as long each time.
async fn again(reporter: &mut Reporter<'_>, attempt: &mut u32) {
    let wait = Duration::from_millis(500 * 2_u64.pow(*attempt - 1));
    tracing::warn!(
        "[GIT_PULL] : The database ended the transaction while its collections changed, trying it again ({attempt}/{TRANSACTION_ATTEMPTS})."
    );
    reporter.log(
        &format!(
            "The database ended the transaction while its collections were changing (an index was being made, or another write came first). Nothing was stored. Trying again in {} ms ({attempt}/{TRANSACTION_ATTEMPTS}).",
            wait.as_millis()
        ),
        false,
    );
    tokio::time::sleep(wait).await;
    *attempt += 1;
}

/// How the transaction of a pull ended.
enum Closed {
    /// Its writes are stored.
    Committed,
    /// The pull reported errors, or the commit failed for good (the error is noted) : nothing is stored.
    RolledBack,
    /// The database ended it at the commit for a reason which passes : nothing is stored, the same work can be done
    /// again.
    Passing(am_internal_db::Error),
}

/// `closeTransactionOfPull` : committed when nothing failed, else rolled back. A commit which fails is an error of
/// the pull, unless what failed passes.
async fn close(transaction: &crate::db::Transaction, errors: &mut ErrorMap, general: &mut Vec<Bson>) -> Closed {
    if !errors.is_empty() {
        if let Err(error) = transaction.abort().await {
            tracing::info!(%error, "the transaction of a failed pull could not be rolled back");
        }
        return Closed::RolledBack;
    }
    // A commit whose answer was lost is tried again by the store (`UnknownTransactionCommitResult`).
    match transaction.commit().await {
        Ok(()) => Closed::Committed,
        Err(error) if crate::db::is_passing(&error) => Closed::Passing(error),
        Err(error) => {
            let message = format!(
                "The transaction of the git pull could not be committed, so nothing of this pull was stored. {error}"
            );
            general.push(Bson::Document(doc! { "message": message }));
            errors.insert("General", general.clone());
            Closed::RolledBack
        }
    }
}

/// `endGitPullProcess` : the state of the process, every cache, the sandboxes of the accounts the pull changed and
/// the languages of their native code (the events which waited, one of each per account). The transaction is over :
/// what the servers are told of is what they read.
pub(super) async fn end_of_pull(app: &App, user_id: &str) {
    super::set_pulling(user_id, false);
    let queue = std::mem::take(&mut *QUEUE.lock());
    crate::sites::hooks::common::flush_internal_caches(app).await;
    // The answers which were kept were made with what the account defined before.
    if let Ok(account) = bson::oid::ObjectId::parse_str(user_id) {
        crate::sites::definitions::everything_changed(app, account).await;
    }
    let mut admins: BTreeSet<String> = BTreeSet::new();
    let mut languages: BTreeSet<String> = BTreeSet::new();
    for (kind, data) in queue {
        let admin = data.get("adminId").map(ToString::to_string).unwrap_or_default();
        match kind.as_str() {
            "REMOVE_SANDBOX_OF_ADMIN_USER" => {
                if admins.insert(admin) {
                    app.events.cluster_event(&kind, data).await;
                }
            }
            crate::native_languages::CHANGED_IN_PULL => {
                if languages.insert(admin) {
                    crate::native_languages::tell(app, &data).await;
                }
            }
            _ => {}
        }
    }
}

/// After the commit : the declarations of the utility classes, a sandbox warmed again, the tabs and the local
/// client told, the log of the pull; the answer.
async fn finish(
    app: &Arc<App>,
    user: &Document,
    reporter: &mut Reporter<'_>,
    started: Instant,
    success: bool,
    errors: ErrorMap,
    general: Vec<Bson>,
) -> Result<bool, Failed> {
    let _ = general;
    let user_id = user.get("_id").map(|id| to_text(&super::write::lean(id.clone()))).unwrap_or_default();
    let branch = user.get("gitBranch").map_or_else(|| "undefined".to_owned(), to_text);
    reporter.log("✔ Caches, database connection pools and sandboxes reset.", false);
    if success {
        reporter
            .stage("POST_PROCESSING", "Rebuilding type definitions and warming a fresh sandbox", Document::new())
            .await;
        let app_for_later = Arc::clone(app);
        let user_later = user.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(1)).await;
            declarations_again(&app_for_later, &user_later).await;
            tokio::time::sleep(Duration::from_secs(4)).await;
            if let Err(thrown) = warm_up(&app_for_later, &user_later).await {
                tracing::info!(
                    "a sandbox could not be warmed after a pull : {}",
                    crate::system::indexes::said(&thrown)
                );
            }
        });
        super::files::publish_to_browser_tabs(app, &user_id, "BROWSER_GIT_PULL_HAPPENED", Bson::Null).await;
        let app_later = Arc::clone(app);
        let user_arc = Arc::new(user.clone());
        tokio::spawn(async move {
            let admin = Arc::clone(&user_arc);
            super::files::send_everything_to_listeners(&app_later, &user_arc, &admin, super::files::origin("git-pull"))
                .await;
        });
    }
    let label = duration_label(elapsed(started));
    if errors.is_empty() {
        let message = format!("Git pull of branch '{branch}' completed in {label}");
        reporter.finished(true, &message, None, 0).await;
        let mut log = format!("Git pull successfully done of branch '{branch}'.");
        for line in &reporter.notes {
            log.push('\n');
            log.push_str(line);
        }
        save_log(app, &user_id, success, &log, "").await;
        Ok(true)
    } else {
        let message = format!("Git pull of branch '{branch}' finished with errors in {label}");
        let count = i64::try_from(count_errors(&errors)).unwrap_or(i64::MAX);
        reporter.finished(false, &message, Some(&first_error(&errors)), count).await;
        save_log(app, &user_id, success, "", &am_value::json::to_string_pretty(&Bson::Document(errors.clone()), 4))
            .await;
        Err(Failed::Errors(errors))
    }
}

/// `firstErrorOfPull` : the first thing which went wrong, for the line the page shows.
fn first_error(errors: &ErrorMap) -> String {
    if let Some(Bson::Array(general)) = errors.get("General")
        && let Some(message) = general.iter().find_map(|error| {
            error.as_document().and_then(|error| error.get("message")).filter(|message| is_truthy(message))
        })
    {
        return to_text(message);
    }
    for (kind, items) in errors {
        for item in items.as_array().into_iter().flatten() {
            let Some(item) = item.as_document() else { continue };
            let message = item
                .get_array("errors")
                .ok()
                .and_then(|list| {
                    list.iter().find_map(|error| {
                        error.as_document().and_then(|error| error.get("message")).filter(|message| is_truthy(message))
                    })
                })
                .or_else(|| item.get("message").filter(|message| is_truthy(message)));
            if let Some(message) = message {
                let name = item
                    .get("name")
                    .filter(|name| is_truthy(name))
                    .map(|name| format!(" › {}", to_text(name)))
                    .unwrap_or_default();
                return format!("{kind}{name} : {}", to_text(message));
            }
        }
    }
    String::new()
}

/// `saveGitPullLog` : a row of the system logs of the account (`GIT_PULL_HISTORY`).
async fn save_log(app: &App, user_id: &str, success: bool, log: &str, error: &str) {
    let user = bson::oid::ObjectId::parse_str(user_id).map_or(Bson::String(user_id.to_owned()), Bson::ObjectId);
    let now = bson::DateTime::now();
    let row = doc! {
        "systemLogType": "GIT_PULL_HISTORY",
        "successOfImageBuild": success,
        "user": user,
        "logStr": crate::logs::sanitize(log),
        "errorStr": crate::logs::sanitize(error),
        "createdAt": now,
        "updatedAt": now,
        "__v": 0,
    };
    let logs = app.meta.database().collection::<Document>(Model::AmSystemLogs.spec().collection);
    if let Err(error) = logs.insert_one(row).await {
        tracing::warn!(%error, "the log of a pull could not be saved");
    }
}

/// How long the sandbox of an account may take to say hello after a pull : its image may have to be built first.
const WARM_UP_MS: u64 = 300_000;

/// `runSampleHelloWorldInSandboxBeforeGitPull` : code which says hello run in a sandbox of the account, the one its
/// JavaScript runs in by default, so that the first request after a pull finds it there. (The settings of the items
/// a pull saves need no sandbox : the server runs them itself, [`crate::sites::hooks::code`].)
async fn warm_up(app: &Arc<App>, user: &Document) -> Result<(), Thrown> {
    use crate::code::{self, CodeToRun, Exchange};

    let code = "\n            async function main(g) {\n                return 'Hello world';\n            };\n            module.exports = main;\n        ";
    let made = crate::sites::hooks::common::compiled(code).await?;
    let run = CodeToRun {
        code: am_sandbox::Code {
            api_category: "CUSTOM_APIS".to_owned(),
            code: made.code.into(),
            source_map: Some(made.map).filter(|map| !map.is_empty()).map(Into::into),
            ..am_sandbox::Code::default()
        },
        native: Bson::Boolean(false),
        ..CodeToRun::default()
    };
    let mut exchange = Exchange { req: doc! { "body": {}, "params": {}, "query": {} }, ..Exchange::default() };
    code::run(app, "CUSTOM_APIS", user, &[run], &mut exchange, WARM_UP_MS).await
}

/// `reCalculateTypeDefinitionsOfUser` : the declarations of the utility classes of the account, which a pull
/// leaves for later.
async fn declarations_again(app: &App, user: &Document) {
    let user_id = user.get("_id").cloned().unwrap_or(Bson::Null);
    let Ok(rows) = generic::find(app, Model::UtilityClasses, &doc! { "user": user_id }, None, None, None, None).await
    else {
        return;
    };
    for row in rows {
        let in_use = row.get_array("versions").ok().and_then(|versions| {
            versions
                .iter()
                .filter_map(Bson::as_document)
                .find(|version| matches!(version.get("isActive"), Some(Bson::Boolean(true))))
                .cloned()
        });
        let Some(in_use) = in_use else { continue };
        let code = in_use.get("apiCodeStr").filter(|code| is_truthy(code)).map(to_text).unwrap_or_default();
        let Ok(declared) = crate::sites::hooks::common::declarations_of(&code).await else { continue };
        let id = row.get("_id").cloned().unwrap_or(Bson::Null);
        if crate::sites::hooks::common::update_one(
            app,
            Model::UtilityClasses,
            &id,
            doc! { "utilityClassCodeTD": declared },
        )
        .await
        .is_err()
        {
            tracing::info!("the declarations of a utility class could not be saved after a pull");
        }
    }
}

/// The code of the migration scripts of the account which hold recorded changes ([`crate::recorder`]), by their names.
async fn recorder_scripts(app: &App, user: &Document) -> std::collections::HashMap<String, String> {
    let mut found = std::collections::HashMap::new();
    let user_id = user.get("_id").cloned().unwrap_or(Bson::Null);
    let Ok(filter) = generic::cast_filter(Model::DatabasesMigrations, &doc! { "user": user_id }) else { return found };
    let Ok(rows) = generic::documents(app, Model::DatabasesMigrations).await.find(filter).await else { return found };
    let rows: Vec<Document> = futures_util::TryStreamExt::try_collect(rows).await.unwrap_or_default();
    for row in rows {
        let code = row.get_str("dbMigrationScriptCode").unwrap_or_default();
        if code.contains(crate::recorder::script::START) {
            found.insert(row.get_str("name").unwrap_or_default().to_owned(), code.to_owned());
        }
    }
    found
}

/// The migration scripts with recorded changes whose code the pull changed : each runs again on this server, where
/// its changes made already are skipped and its new ones are made. Their names.
async fn recorder_pulled(
    app: &App,
    user: &Document,
    before: &std::collections::HashMap<String, String>,
) -> Vec<String> {
    let user_id = user.get("_id").cloned().unwrap_or(Bson::Null);
    let mut changed: Vec<String> = recorder_scripts(app, user)
        .await
        .into_iter()
        .filter(|(name, code)| before.get(name) != Some(code))
        .map(|(name, _)| name)
        .collect();
    changed.sort();
    let mut set = Document::new();
    for name in &changed {
        set.insert(format!("executedMigrationScripts.{name}"), false);
    }
    if set.is_empty() || crate::sites::hooks::common::update_one(app, Model::Users, &user_id, set).await.is_err() {
        return Vec::new();
    }
    changed
}

/// `writeSecurityReportSkipsToDB` : the findings the repository marks as skipped (`actions.yaml`), on the report
/// of the account.
async fn security_skips(app: &Arc<App>, user: &Document, fs: &MemFs) -> Result<(), Thrown> {
    let path = join(&[
        REPO,
        SRC,
        super::kinds::folder_in(fs, SyncType::SecurityReport),
        crate::security::render::ACTIONS_YAML,
    ]);
    let Some(content) = fs.read_text(&path) else { return Ok(()) };
    let skipped = skips_of(&content);
    // The id as a text, as the saves of the panel send it : a report made here is refused with an id of the database
    // (`Please provide user value as string.`), and the filter casts it back.
    let user_id = user.get("_id").cloned().map_or(Bson::Null, super::write::lean);
    let filter = generic::cast_filter(
        Model::AmSecurityReports,
        &doc! { "user": user_id.clone(), "name": crate::security::REPORT_NAME },
    )?;
    let documents = generic::documents(app, Model::AmSecurityReports).await;
    let existing = documents.find_one(filter).await.map_err(crate::engine::mongo::exception)?;
    let mut call = match &existing {
        Some(report) => {
            let findings: Vec<Document> = report
                .get_array("findings")
                .map(|findings| findings.iter().filter_map(Bson::as_document).cloned().collect())
                .unwrap_or_default();
            let accepted = crate::security::known::accepted(&findings, &skipped);
            let findings: Vec<Document> = findings
                .into_iter()
                .map(|mut finding| {
                    let key = finding.get("key").map(to_text).unwrap_or_default();
                    // (One which is fixed stays so : the scan did not find it any more.)
                    if let Some(skip) = accepted.get(&key) {
                        finding.insert("status", "SKIPPED");
                        finding.insert("statusAt", skip.get("at").cloned().unwrap_or(Bson::Undefined));
                        finding.insert("statusBy", skip.get("by").cloned().unwrap_or(Bson::Undefined));
                        finding.insert("statusNote", skip.get("reason").cloned().unwrap_or(Bson::Undefined));
                    } else if finding.get_str("status").ok() == Some("SKIPPED") {
                        finding.insert("status", "OPEN");
                        finding.insert("statusAt", Bson::Undefined);
                        finding.insert("statusBy", Bson::Undefined);
                        finding.insert("statusNote", Bson::Undefined);
                    }
                    finding
                })
                .collect();
            let mut summary = crate::security::report::summary(&findings);
            // How far the work is stays with it, as a scan and the actions of the page tell it.
            let history = report.get_array("history").map(Vec::as_slice).unwrap_or_default();
            if let Some(progress) = crate::security::causes::progress(history, &summary) {
                summary.insert("progress", progress);
            }
            let mut call = Call::new(Model::AmSecurityReports, Operation::Change);
            call.id = report.get("_id").map(|id| to_text(&super::write::lean(id.clone())));
            call.body = Bson::Document(doc! { "findings": findings, "skipped": skipped.clone(), "summary": summary });
            call
        }
        None => {
            let mut call = Call::new(Model::AmSecurityReports, Operation::Create);
            call.body = Bson::Document(doc! {
                "name": crate::security::REPORT_NAME,
                "formatVersion": crate::security::REPORT_FORMAT_VERSION,
                "findings": [],
                "skipped": skipped.clone(),
                "actionLog": [],
                "history": [],
                "user": user_id,
                "active": true,
            });
            call
        }
    };
    call.origin = Origin::GitPull;
    let answer = generic::run(app, &mut call).await;
    if answer.get_bool("success").ok() == Some(false) {
        let errors = answer.get_array("errors").cloned().unwrap_or_default();
        return Err(Thrown::Errors(errors.into_iter().filter_map(|error| error.as_document().cloned()).collect()));
    }
    Ok(())
}

/// `parseActionsYaml` : the skipped findings of `actions.yaml`, by their keys.
fn skips_of(content: &str) -> Document {
    let Ok(Bson::Document(parsed)) = am_value::yaml_parse::parse(content) else { return Document::new() };
    let Some(Bson::Document(skipped)) = parsed.get("skipped") else { return Document::new() };
    let mut out = Document::new();
    for (key, skip) in skipped {
        let Bson::Document(skip) = skip else { continue };
        let Some(Bson::String(reason)) = skip.get("reason") else { continue };
        let at = skip
            .get("at")
            .filter(|at| is_truthy(at))
            .and_then(|at| am_value::js::date::parse(&to_text(at)))
            .map_or_else(bson::DateTime::now, bson::DateTime::from_millis);
        let mut record = doc! {
            "key": skip.get("key").filter(|value| is_truthy(value)).cloned().unwrap_or_else(|| Bson::String(key.clone())),
            "type": skip.get("type").cloned().unwrap_or(Bson::Undefined),
            "title": skip.get("title").filter(|value| is_truthy(value)).cloned().unwrap_or_else(|| Bson::String(key.clone())),
            "reason": reason.as_str(),
            "at": at,
            "by": skip.get("by").filter(|value| is_truthy(value)).cloned().unwrap_or_else(|| Bson::String(String::new())),
        };
        record.insert("target", skip.get("target").cloned().unwrap_or(Bson::Undefined));
        out.insert(key.clone(), record);
    }
    out
}

/// `writeAutoIncrementsToDB` : the counters of the repository, for the ones this installation does not have yet.
async fn auto_increments(app: &App, user: &Document, admin: Option<&Document>, fs: &MemFs) -> Result<(), Thrown> {
    let Some(admin) = admin else { return Ok(()) };
    let _ = user;
    let branch = admin.get("gitBranch").map_or_else(|| "undefined".to_owned(), to_text);
    let path = join(&[
        REPO,
        SRC,
        super::kinds::folder_in(fs, SyncType::AutoIncrements),
        &format!("{}_{branch}.yml", super::kinds::AUTO_INCREMENTS_PREFIX),
    ]);
    let Some(content) = fs.read_text(&path).filter(|content| !content.is_empty()) else { return Ok(()) };
    let Bson::Document(counters) = am_value::yaml_parse::parse_or_empty(&content) else { return Ok(()) };
    if counters.is_empty() {
        return Ok(());
    }
    let admin_id = admin.get("_id").map(|id| to_text(&super::write::lean(id.clone()))).unwrap_or_default();
    let api_path = admin.get("apiPath").map_or_else(|| "undefined".to_owned(), to_text);
    let instances = app
        .find(
            crate::app::collection::INSTANCES,
            generic::cast_filter(Model::Instances, &doc! { "user": admin_id.as_str() })?,
        )
        .await?;
    let mut known: HashMap<String, String> = HashMap::new();
    for instance in instances.iter() {
        known.insert(
            instance.get("name").map(to_text).unwrap_or_default(),
            instance.get("_id").map(|id| to_text(&super::write::lean(id.clone()))).unwrap_or_default(),
        );
    }
    for (key, value) in &counters {
        let mut with_id = format!("AM:important:auto-increment:{api_path}:{}", key.replace(" 👉 ", ":"));
        for (name, id) in &known {
            with_id = with_id.replacen(&format!(":{admin_id}:{name}:"), &format!(":{admin_id}:{id}:"), 1);
        }
        let number = am_value::js::value::to_number(value);
        if number.is_nan() {
            continue;
        }
        if crate::kv::get(app, &with_id).await.is_none_or(|existing| existing.is_empty()) {
            crate::kv::set(app, &with_id, &am_value::js::number::number_to_string(number), 0).await;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_read_as_the_page_shows_them() {
        assert_eq!(duration_label(0), "0s");
        assert_eq!(duration_label(1_400), "1s");
        assert_eq!(duration_label(84_000), "1m 24s");
    }

    #[test]
    fn skips_are_read_from_the_actions_file() {
        let skips = skips_of(
            "skipped:\n  a:\n    reason: fine\n    at: 2026-01-01T00:00:00.000Z\n  b:\n    title: no reason\n",
        );
        assert_eq!(skips.keys().collect::<Vec<_>>(), ["a"]);
        assert_eq!(skips.get_document("a").ok().and_then(|a| a.get_str("title").ok()), Some("a"));
        assert!(skips_of("not: [").is_empty());
    }

    #[test]
    fn the_first_error_is_found_where_it_is() {
        let errors = doc! { "Custom APIs": [{ "name": "x", "errors": [{ "message": "bad" }] }] };
        assert_eq!(first_error(&errors), "Custom APIs › x : bad");
        let errors = doc! { "General": [{ "message": "gone" }] };
        assert_eq!(first_error(&errors), "gone");
    }
}
