//! The upkeep of an installation, on clocks, as the Node.js backend does it :
//! - the logs of each administrator kept to `maxLogsCount`, the oldest removed (`startLogRemoveScheduler`), by one
//!   process at a time and started again when the settings of the root user change;
//! - on the master process of each server : the uploads older than `uploadedFileRemoveOlderThanThisTimeInSeconds`
//!   removed with the folders they leave empty (`startSchedulerToRemoveOldMulterFiles`), the consoles of the accounts
//!   which grew beyond `maxCharsToStoreInConsoleLogs` emptied; the last by one process of the installation per run.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bson::{Bson, Document, doc};
use futures_util::StreamExt as _;

use am_value::js::value::{is_truthy, to_number, to_text};

use super::clock::Clock;
use crate::app::{App, collection};
use crate::sites::generic;
use crate::sites::models::Model;

/// The lock of a removal of logs (`logRemovalLockKey`), held for three minutes.
const LOG_REMOVAL_LOCK: &str = "AM:important:lock:log";
const LOG_REMOVAL_HOLD: Duration = Duration::from_secs(3 * 60);
/// When logs are removed when the settings name no time (`logRemoveSchedulerIntervalDefault`).
const LOG_REMOVAL_DEFAULT: &str = "0 0 0 * * *";
/// The claim of the runs of the consoles (`consoleLogsTrimLockKey`), with how long it is held.
const CONSOLES_CLAIM: &str = "AM:important:lock:console-logs-trim";
const CONSOLES_CLAIM_HOLD: Duration = Duration::from_secs(25 * 60);
/// The most a console keeps when the settings name nothing (`maxCharsToStoreInConsoleLogsDefault`).
const CONSOLE_MOST: u64 = 15_000_000;
/// The folder of the uploads, in the folder of the installation (`SandboxUtils.uploads`).
const UPLOADS: &str = "uploads";
/// What every process is told on (`publishClusterEvent`), and the event of a change of the settings of the root
/// user.
const CLUSTER_CHANNEL: &str = "CLUSTER_EVENTS";
const ROOT_SETTINGS_UPDATED: &str = "ROOT_SETTINGS_UPDATED";
const RESTART_ALL: &str = "RESTART_ALL_PROCESSES";
const RESTART_TARGETED: &str = "RESTART_TARGETED_PROCESSES";

/// Starts the upkeep of the process.
pub fn start(app: &Arc<App>) {
    log_removal(app);
    // Every server is the one process of its machine : what is done once per machine is done by each.
    {
        super::every(app, &app.settings.am.uploaded_file_cleaning_scheduler_cron.clone(), |app| async move {
            // A moment of the minute of this server : the servers do not all walk the folder at once.
            let wait = u64::from(uuid::Uuid::new_v4().as_bytes()[0]) * 60_000 / 255;
            tokio::time::sleep(Duration::from_millis(wait)).await;
            let folder = std::path::absolute(&app.settings.app_root)
                .unwrap_or_else(|_| app.settings.app_root.clone())
                .join(UPLOADS);
            let older_than = Duration::from_secs(app.settings.am.uploaded_file_remove_older_than_this_time_in_seconds);
            if let Err(error) =
                tokio::task::spawn_blocking(move || clean_uploads(&folder, older_than, SystemTime::now())).await
            {
                tracing::warn!(%error, "the uploads could not be cleaned");
            }
        });
        super::every(app, "0 */30 * * * *", |app| async move {
            let process = app.settings.identity.unique_process_id.clone();
            if crate::locks::claim(&app.events, CONSOLES_CLAIM, &process, CONSOLES_CLAIM_HOLD).await {
                trim_consoles(&app).await;
            }
        });
    }
    // The settings of the root user changed : the removal of logs starts again with them.
    let state = Arc::downgrade(app);
    crate::background::forever("the news every process is told (settings of the root user, restarts)", move || {
        let state = state.clone();
        async move {
            loop {
                let Some(app) = state.upgrade() else { return };
                let subscribed = app.events.subscribe(&[CLUSTER_CHANNEL]).await;
                drop(app);
                if let Some(mut messages) = subscribed {
                    while let Some(message) = messages.next().await {
                        let Some(app) = state.upgrade() else { return };
                        let Ok(event) = message.get_payload::<String>() else { continue };
                        let Ok(serde_json::Value::Object(event)) = serde_json::from_str::<serde_json::Value>(&event)
                        else {
                            continue;
                        };
                        match event.get("type").and_then(serde_json::Value::as_str) {
                            Some(ROOT_SETTINGS_UPDATED) => log_removal(&app),
                            // Every process starts again (`restartProcess`), or the ones of a server, or one of them.
                            Some(RESTART_ALL) => {
                                tracing::info!("[SYS] 👉 Restarting the process as requested by user from UI.");
                                app.restart.ask();
                            }
                            Some(RESTART_TARGETED) => {
                                let data = event.get("data");
                                let given = |name: &str| {
                                    data.and_then(|data| data.get(name))
                                        .and_then(serde_json::Value::as_str)
                                        .filter(|given| !given.is_empty())
                                };
                                let server = given("targetServerId").is_some_and(|server| server == app.server.id);
                                let process =
                                    given("targetProcessId").is_none_or(|process| process == app.server.process);
                                if server && process {
                                    tracing::info!("[SYS] 👉 Restarting the process as requested by user from UI.");
                                    app.restart.ask();
                                }
                            }
                            _ => {}
                        }
                    }
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }
    });
}

/// The clock of the removal of logs : one at a time, started again when the settings change.
static LOG_REMOVAL: parking_lot::Mutex<Option<Clock>> = parking_lot::Mutex::new(None);

/// (Re)starts the removal of logs with the settings as they are (`startLogRemoveScheduler`), two seconds from now.
fn log_removal(app: &Arc<App>) {
    let state = Arc::downgrade(app);
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let Some(app) = state.upgrade() else { return };
        // Without a database of the logs there is nothing to remove.
        if app.logs.database(&app).await.is_none() {
            return;
        }
        let logs = &app.settings.am.logs;
        let mut interval = Some(logs.log_remove_scheduler_interval.clone())
            .filter(|interval| !interval.is_empty())
            .unwrap_or_else(|| LOG_REMOVAL_DEFAULT.to_owned());
        let mut most = logs.max_logs_count;
        if let Ok(Some(root)) = app.find_one(collection::ROOT_USER_SETTINGS, doc! { "active": true }).await {
            if let Some(given) = root.get("logRemoveSchedulerInterval").filter(|given| is_truthy(given)) {
                interval = to_text(given);
            }
            if let Some(given) = root.get("maxLogsCount").filter(|given| is_truthy(given)) {
                #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a count of entries")]
                let given = to_number(given).trunc().max(0.0) as u64;
                most = given;
            }
        }
        tracing::info!("Logs remove scheduler started [{interval}], maxLogsCount: {most}.");
        let zone = app.settings.am.cron_job_time_zone.clone();
        let state = Arc::downgrade(&app);
        let clock = Clock::start(&interval, &zone, move |_| {
            let app = state.upgrade();
            async move {
                if let Some(app) = app {
                    remove_old_logs(&app, most).await;
                }
            }
        });
        match clock {
            // The one before stops with the replacement.
            Ok(clock) => *LOG_REMOVAL.lock() = Some(clock),
            Err(error) => tracing::error!(%error, interval, "the removal of logs could not be started"),
        }
    });
}

/// The logs of each administrator beyond `most`, the oldest first, removed under the lock of the installation.
async fn remove_old_logs(app: &Arc<App>, most: u64) {
    let Some(held) = crate::locks::try_take(&app.events, LOG_REMOVAL_LOCK, LOG_REMOVAL_HOLD, 3).await else { return };
    if let Err(error) = remove_logs_beyond(app, most).await {
        tracing::error!(%error, "old logs could not be removed");
    }
    crate::locks::release(&app.events, held).await;
}

async fn remove_logs_beyond(app: &Arc<App>, most: u64) -> Result<(), String> {
    let Some(database) = app.logs.database(app).await else { return Ok(()) };
    let entries = database.collection::<Document>("am_logs");
    let people = generic::documents(app, Model::Users).await;
    let mut admins =
        people.find(doc! { "userType": "ADMIN", "active": true }).await.map_err(|error| error.to_string())?;
    while let Some(admin) = admins.next().await {
        let admin = admin.map_err(|error| error.to_string())?;
        let Some(id) = admin.get("_id").cloned() else { continue };
        let total = entries.count_documents(doc! { "user": id.clone() }).await.map_err(|error| error.to_string())?;
        let more = total.saturating_sub(most);
        if more == 0 {
            continue;
        }
        let oldest = entries
            .find(doc! { "user": id.clone() })
            .sort(doc! { "_id": 1 })
            .limit(i64::try_from(more).unwrap_or(i64::MAX))
            .projection(doc! { "_id": 1 })
            .await
            .map_err(|error| error.to_string())?;
        let ids: Vec<Bson> = futures_util::TryStreamExt::try_collect::<Vec<Document>>(oldest)
            .await
            .map_err(|error| error.to_string())?
            .into_iter()
            .filter_map(|entry| entry.get("_id").cloned())
            .collect();
        let count = ids.len();
        entries.delete_many(doc! { "_id": { "$in": ids } }).await.map_err(|error| error.to_string())?;
        tracing::info!("Old {count} logs removed of admin '{}'.", admin.get("name").map(to_text).unwrap_or_default());
    }
    Ok(())
}

/// The files and folders under a folder, the folders after what is in them (`GetAllFilesOfDirectory.main` :
/// every path, sorted backwards).
fn files_and_folders(folder: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    walk(folder, &mut found)?;
    found.sort_by(|left, right| right.to_string_lossy().encode_utf16().cmp(left.to_string_lossy().encode_utf16()));
    Ok(found)
}

fn walk(folder: &Path, found: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        // A link is not followed : it is a file of the folder.
        if entry.file_type()?.is_dir() {
            walk(&path, found)?;
        }
        found.push(path);
    }
    Ok(())
}

/// `cleanupUploadsDirectory` : the files older than `older_than` removed, then the folders left empty.
fn clean_uploads(folder: &Path, older_than: Duration, now: SystemTime) {
    let Ok(found) = files_and_folders(folder) else { return };
    for path in found {
        let Ok(about) = std::fs::metadata(&path) else { continue };
        if about.is_dir() {
            // Only an empty folder goes.
            let _ = std::fs::remove_dir(&path);
        } else if about.modified().is_ok_and(|modified| modified + older_than < now) {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// `clearConsoleLogsLargerThanAllowed` : the console of every account in use which reached the most it may keep,
/// emptied.
async fn trim_consoles(app: &Arc<App>) {
    let filter = doc! { "userType": { "$in": ["ADMIN", "DEVELOPER"] }, "active": true };
    let Ok(people) = app.find(collection::USERS, filter).await else { return };
    let most = app
        .settings
        .am
        .redis_internal
        .max_chars_to_store_in_console_logs
        .filter(|most| *most > 0)
        .unwrap_or(CONSOLE_MOST);
    let Some(mut connection) = app.events.connection().await else { return };
    for person in people.iter() {
        let Some(id) = person.get("_id").map(to_text) else { continue };
        let key = format!("AM:temp:internal:{id}:logs");
        let length: u64 = redis::cmd("STRLEN").arg(&key).query_async(&mut connection).await.unwrap_or(0);
        if length >= most {
            let _: redis::RedisResult<i64> = redis::cmd("DEL").arg(&key).query_async(&mut connection).await;
            tracing::info!(
                "[SYS] : Console logs removed of user : {}, because current value [{}] has reached maximum limit of [{}]",
                person.get("name").map(to_text).unwrap_or_default(),
                grouped_indian(length),
                grouped_indian(most),
            );
        }
    }
}

/// A number written as `toLocaleString('en-IN')` writes it : `1,50,00,000`.
fn grouped_indian(number: u64) -> String {
    let digits = number.to_string();
    if digits.len() <= 3 {
        return digits;
    }
    let (head, last) = digits.split_at(digits.len() - 3);
    let mut groups: Vec<&str> = Vec::new();
    let mut rest = head;
    while rest.len() > 2 {
        let (more, group) = rest.split_at(rest.len() - 2);
        groups.push(group);
        rest = more;
    }
    if !rest.is_empty() {
        groups.push(rest);
    }
    groups.reverse();
    format!("{},{last}", groups.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_uploads_go_with_the_folders_they_leave_empty() {
        let root = std::env::temp_dir().join(format!("am-uploads-{}", uuid::Uuid::new_v4()));
        let old = root.join("a").join("old.txt");
        let new = root.join("b").join("new.txt");
        std::fs::create_dir_all(old.parent().expect("a folder")).expect("folders");
        std::fs::create_dir_all(new.parent().expect("a folder")).expect("folders");
        std::fs::create_dir_all(root.join("empty")).expect("an empty folder");
        std::fs::write(&old, "old").expect("a file");
        std::fs::write(&new, "new").expect("a file");
        // An hour from now, every file is older than half an hour but the one written later.
        let later = SystemTime::now() + Duration::from_secs(3600);
        std::fs::File::options().write(true).open(&new).expect("open").set_modified(later).expect("a time");
        clean_uploads(&root, Duration::from_secs(1800), later);
        assert!(!old.exists() && !root.join("a").exists(), "the old file and its folder");
        assert!(new.exists(), "the new file");
        assert!(!root.join("empty").exists(), "an empty folder");
        assert!(root.exists(), "the folder of the uploads itself stays");
        std::fs::remove_dir_all(&root).expect("removed");
    }

    #[test]
    fn numbers_are_grouped_as_en_in_groups_them() {
        assert_eq!(grouped_indian(15_000_000), "1,50,00,000");
        assert_eq!(grouped_indian(999), "999");
        assert_eq!(grouped_indian(1_234), "1,234");
        assert_eq!(grouped_indian(123_456), "1,23,456");
    }
}
