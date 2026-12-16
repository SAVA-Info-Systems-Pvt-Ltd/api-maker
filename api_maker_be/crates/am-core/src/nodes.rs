//! The servers of an installation and the machines they run on : the page of the servers of the admin panel
//! (`GET /api/sites/instances/:apiPath/get-full-system-information`).
//!
//! Every server runs one process of API Maker. The other servers are asked over Redis (`crate::servers`), each
//! answers what it is ([`this_server`]), and this server adds itself.

use std::sync::Arc;
use std::time::Duration;

use bson::{Bson, Document};
use serde_json::json;

use crate::app::App;
use crate::error::Outcome;
use crate::machine::{self, MB};

/// How long the other servers are waited for.
const WAIT: Duration = Duration::from_millis(3000);

/// What every server of the installation is, this one first, the others by their names.
///
/// # Errors
///
/// When MongoDB fails.
pub async fn full_system_information(app: &Arc<App>, api_path: &str) -> Outcome<Bson> {
    let user = app.account_of_path(api_path).await?;
    // The root user has no account of an API path : the servers then name no connection of an account.
    let user_id = user.as_ref().and_then(|user| user.get_object_id("_id").ok()).map(|id| id.to_hex());
    let question = user_id.clone().map_or_else(|| json!({}), |id| json!({ "userId": id }));
    let (mine, (_, theirs)) = tokio::join!(
        this_server(app, user_id.as_deref()),
        crate::servers::ask_others(app, crate::servers::Question::Information, question, WAIT)
    );
    let mut others: Vec<Document> =
        theirs.into_iter().filter_map(|answer| am_value::json5::from_json(answer).as_document().cloned()).collect();
    let name = |server: &Document| server.get_str("hostName").unwrap_or_default().to_owned();
    others.sort_by_key(name);
    Ok(Bson::Array(std::iter::once(mine).chain(others).map(Bson::Document).collect()))
}

/// What the page of this server at `/` gets : only that the server runs. That page is public, so it tells nothing
/// that helps to find what is inside : no name, version, runtime, host, system, memory or sandboxes.
pub async fn this_process_page(_app: &Arc<App>) -> Document {
    bson::doc! { "status": "running" }
}

/// What this server is, with the pools of connections it holds for the instances of `user`. The connection pools here
/// count no idle or shared connections : those numbers are 0.
pub async fn this_server(app: &Arc<App>, user: Option<&str>) -> Document {
    let runtimes = app.sandboxes.reported();
    let app = Arc::clone(app);
    let user = user.unwrap_or_default().to_owned();
    tokio::task::spawn_blocking(move || described(&app, &user, &runtimes)).await.unwrap_or_default()
}

fn described(app: &App, user: &str, runtimes: &[(String, String)]) -> Document {
    let settings = &app.settings;
    let am = &settings.am;
    let server = &app.server;
    let facts = machine::facts();
    let free = machine::free_memory().unwrap_or(0);
    let to_mb = |bytes: u64| bytes.div_ceil(MB);
    let rounded_mb = |bytes: u64| (bytes + MB / 2) / MB;
    let rss = machine::resident_memory().unwrap_or(0);
    let (swap_total, swap_used) = machine::swap_mb();
    let redis_external = app.answers.settings();
    let redis_external = redis_external.as_ref();
    let runtimes: Vec<serde_json::Value> =
        runtimes.iter().map(|(language, runtime)| json!({ "language": language, "runtime": runtime })).collect();
    let useful_env = json!({
        "envPath": settings.env_path.as_ref().map(|path| path.display().to_string()).unwrap_or_default(),
        "logFilePath": am.log_file_path,
        "sandbox__sandboxMaxOldSpaceMB": machine::sandbox_max_old_space_mb(am.sandbox.sandbox_max_old_space_mb),
        "logs__enable": am.logs.enable_logs,
        "logs__logRemoveSchedulerInterval": am.logs.log_remove_scheduler_interval,
        "logs__maxLogsCount": am.logs.max_logs_count,
        "externalResiProvided": redis_external.is_some_and(|redis| !redis.nodes.is_empty()),
        "redisExternal__redisValueExpireInSeconds": redis_external.and_then(|redis| redis.redis_value_expire_in_seconds),
        "redisExternal__maxCharsResToCache": redis_external.and_then(|redis| redis.max_chars_res_to_cache),
        "jwtOptions__expiresIn": am.jwt_options.expires_in,
        "jwtOptions__issuer": am.jwt_options.issuer,
        "feTransferDataValidityInSecondsDefault": am.fe_transfer_data_validity_in_seconds_default,
        "refreshTokenValidForS": am.refresh_token_valid_for_s,
        "compressThreshold": am.compress_threshold,
        "bodyLimit": am.body_limit,
        "cron_job_time_zone": am.cron_job_time_zone,
        "maximum_test_user_count": am.maximum_test_user_count,
        "uploadedFileCleaningSchedulerCron": am.uploaded_file_cleaning_scheduler_cron,
        "uploadedFileRemoveOlderThanThisTimeInSeconds": am.uploaded_file_remove_older_than_this_time_in_seconds,
        "redisInternal__maxCharsToStoreInConsoleLogs": am.redis_internal.max_chars_to_store_in_console_logs.filter(|most| *most > 0).unwrap_or(15_000_000),
    });
    let process_seconds = (crate::instance::now_millis() - server.started_at).max(0) / 1000;
    let value = json!({
        "serverId": server.id,
        "serverName": server.name,
        "uniqueServerId": server.id,
        "uniqueProcessId": server.process,
        "threads": server.threads,
        "startedAt": server.started_at,
        "processUpTime": machine::format_up_time(u64::try_from(process_seconds).unwrap_or(0)),
        "runtime": format!("Rust : server {}", env!("CARGO_PKG_VERSION")),
        "sandboxRuntimes": runtimes,
        "cpuModel": facts.cpu_model,
        "version": am.version,
        "hostName": if am.server_name.is_empty() { facts.host_name.clone() } else { am.server_name.clone() },
        "machineName": facts.host_name,
        "beHostPort": am.be_host_port,
        "platform": facts.platform,
        "osType": facts.os_type,
        "osRelease": facts.os_release,
        "osVersion": facts.os_version,
        "homeDir": facts.home_dir,
        "tempDir": facts.temp_dir,
        "countCPUs": facts.cpu_count.to_string(),
        "freeMemory": format!("{} MB", group_indian(to_mb(free))),
        "totalMemory": format!("{} GB", facts.total_memory.div_ceil(MB * 1024)),
        "freeMemoryMB": to_mb(free),
        "totalMemoryMB": to_mb(facts.total_memory),
        "usedMemoryMB": to_mb(facts.total_memory.saturating_sub(free)),
        "upTime": machine::format_up_time(machine::up_time().unwrap_or(0)),
        "memory": {
            "rss": format!("{} MB", rounded_mb(rss)),
            "rssMB": rounded_mb(rss),
        },
        "dbConnections": app
            .pool_owners
            .of_account(user)
            .into_iter()
            .map(|owner| {
                json!({ "type": owner.kind, "instanceName": owner.instance_name, "databaseName": owner.database, "cAvailable": 0, "cMax": owner.max, "cShared": 0 })
            })
            .collect::<Vec<_>>(),
        "usefulEnv": useful_env,
        "dataStore": data_store(app),
        "swapTotalMB": swap_total,
        "swapUsedMB": swap_used,
    });
    let Bson::Document(out) = am_value::json5::from_json(value) else { return Document::new() };
    out
}

/// Where this server keeps API Maker's data : the embedded store (its file and its size) or MongoDB (its hosts and
/// its database). Never a URL : a password may be in it.
fn data_store(app: &App) -> serde_json::Value {
    let store = app.meta.database();
    match store.kind() {
        am_internal_db::Kind::Embedded => {
            let file = store.file().map(|file| file.display().to_string()).unwrap_or_default();
            let bytes: u64 = store
                .file()
                .map(|file| {
                    ["", "-wal"]
                        .iter()
                        .filter_map(|suffix| std::fs::metadata(format!("{}{suffix}", file.display())).ok())
                        .map(|metadata| metadata.len())
                        .sum()
                })
                .unwrap_or(0);
            json!({
                "kind": "embedded", "label": "SQLite (embedded)", "database": store.name(),
                "file": if store.is_temporary() { String::new() } else { file },
                "sizeMB": format!("{:.2}", bytes as f64 / MB as f64),
            })
        }
        am_internal_db::Kind::MongoDb => json!({
            "kind": "mongodb", "label": "MongoDB", "database": store.name(),
            "hosts": mongodb_hosts(app.settings.am.store_url()),
        }),
        am_internal_db::Kind::Remote => {
            json!({ "kind": "remote", "label": "Through its server", "database": store.name() })
        }
    }
}

/// The hosts of a MongoDB URL, without its user, its password, its database and its options.
fn mongodb_hosts(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let hosts = rest.rsplit_once('@').map_or(rest, |(_, hosts)| hosts);
    hosts.split(['/', '?']).next().unwrap_or_default().to_owned()
}

/// A whole number written as `toLocaleString('en-IN')` writes it : `12,34,567`.
fn group_indian(number: u64) -> String {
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
    fn the_hosts_of_the_store_are_told_without_the_password() {
        assert_eq!(mongodb_hosts("mongodb://admin:secret@h1:27017,h2/am?replicaSet=rs0"), "h1:27017,h2");
        assert_eq!(mongodb_hosts("mongodb+srv://cluster.example.net/am"), "cluster.example.net");
    }

    #[test]
    fn numbers_are_grouped_the_indian_way() {
        assert_eq!(group_indian(0), "0");
        assert_eq!(group_indian(735), "735");
        assert_eq!(group_indian(1_234), "1,234");
        assert_eq!(group_indian(12_345), "12,345");
        assert_eq!(group_indian(1_234_567), "12,34,567");
        assert_eq!(group_indian(123_456_789), "12,34,56,789");
    }

    #[tokio::test]
    async fn the_public_page_says_nothing_of_the_server() {
        let (app, _root) = crate::testing::app().await;
        // The page at `/` is public : nothing of what the server is.
        let page = this_process_page(&app).await;
        assert_eq!(page, bson::doc! { "status": "running" });
    }
}
