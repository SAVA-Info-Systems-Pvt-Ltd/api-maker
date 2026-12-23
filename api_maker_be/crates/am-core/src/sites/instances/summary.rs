//! `GET /summary-dashboard` (`SummaryDashboardUtils.main`) : the two Redis of the installation (how many keys of
//! API Maker they hold, their memory, how long a `GET` and a `SET` take), statistics, the database of the logs, and
//! the store of API Maker's data (its kind, its size, its file : never its URL).
//! A part which can not be made is left out, as `Promise.allSettled` leaves it.

use bson::{Bson, Document, doc};
use redis::aio::ConnectionManager;

use am_value::js::number::{string_to_number, to_fixed};
use am_value::json5::number_value;

use crate::app::App;
use crate::error::Thrown;

/// The page.
pub(super) async fn dashboard(app: &App) -> Result<Bson, Thrown> {
    let (redis, logs, store) = tokio::join!(redis_overview(app), logs_information(app), store_information(app));
    let mut dashboard = Document::new();
    if let Some(redis) = redis {
        dashboard.insert("redisOverview", redis);
    }
    dashboard.insert("statistics", statistics());
    if let Some(logs) = logs {
        dashboard.insert("logInformation", logs);
    }
    if let Some(store) = store {
        dashboard.insert("storeInformation", store);
    }
    Ok(Bson::Document(dashboard))
}

/// The numbers the page shows as statistics : fixed ones, as the Node.js backend gives them.
fn statistics() -> Document {
    doc! {
        "metric": 50, "error400": 20, "error500": 20, "catchHitCount": 25, "catchMissCount": 11, "totalCount": 100,
        "activeDBConnections": 80, "latency": { "average": 10, "minimum": 20, "maximum": 30 },
    }
}

async fn redis_overview(app: &App) -> Option<Document> {
    let internal = app.events.connection().await;
    let external = app.answers.connection().await;
    let (internal_keys, external_keys, internal_info, external_info) =
        tokio::join!(count_keys(internal.clone()), count_keys(external.clone()), info_of(internal), info_of(external),);
    if external_info.is_none() {
        app.answers.doubt();
    }
    // What the Node.js backend reads of them : a Redis which gave no answer leaves the whole part out.
    let (internal_info, external_info) = (internal_info?, external_info?);
    let memory = |info: &Document, name: &str| -> Option<Bson> {
        Some(info.get_document("Memory").ok()?.get(name).cloned().unwrap_or(Bson::Undefined))
    };
    let per_call = |info: &Document, command: &str| -> f64 {
        let value = info
            .get_document("Commandstats")
            .ok()
            .and_then(|stats| stats.get_document(command).ok())
            .and_then(|stats| stats.get("usec_per_call"))
            .and_then(am_value::js::value::as_number)
            .unwrap_or(0.0);
        if value.is_nan() { 0.0 } else { value }
    };
    let latency = |get: f64, set: f64| number_value(string_to_number(&to_fixed((get + set) / 2.0, 2)));
    Some(doc! {
        "internalTotalRedisKeys": internal_keys,
        "internalTotalRedisCatchAvailable": memory(&internal_info, "total_system_memory_human")?,
        "internalTotalUsedCatch": memory(&internal_info, "used_memory_human")?,
        "internalAvgLatency": latency(per_call(&internal_info, "cmdstat_get"), per_call(&internal_info, "cmdstat_set")),
        "externalTotalRedisKeys": external_keys,
        "externalTotalRedisCatchAvailable": memory(&external_info, "total_system_memory_human")?,
        "externalTotalUsedCatch": memory(&external_info, "used_memory_human")?,
        // The `SET` of the internal one, as the Node.js backend reads it.
        "externalAvgLatency": latency(per_call(&external_info, "cmdstat_get"), per_call(&internal_info, "cmdstat_set")),
    })
}

/// How many keys of API Maker a Redis holds (`countRedisKeys(redis, 'AM:*')`). `0` without a Redis.
async fn count_keys(connection: Option<ConnectionManager>) -> Bson {
    let Some(mut connection) = connection else { return Bson::Int32(0) };
    let mut cursor: u64 = 0;
    let mut count: i64 = 0;
    loop {
        let page: redis::RedisResult<(u64, Vec<String>)> = redis::cmd("SCAN")
            .arg(cursor)
            .arg("MATCH")
            .arg("AM:*")
            .arg("COUNT")
            .arg(1000)
            .query_async(&mut connection)
            .await;
        let Ok((next, keys)) = page else { return Bson::Undefined };
        count += i64::try_from(keys.len()).unwrap_or(0);
        if next == 0 {
            #[expect(clippy::cast_precision_loss, reason = "a number of keys")]
            return number_value(count as f64);
        }
        cursor = next;
    }
}

/// `INFO all` of a Redis, read as `ParseRedisInfoOutput` reads it. `None` without a Redis or an answer.
async fn info_of(connection: Option<ConnectionManager>) -> Option<Document> {
    let mut connection = connection?;
    let text: String = redis::cmd("INFO").arg("all").query_async(&mut connection).await.ok()?;
    parse_info(&text)
}

/// The sections of the answer of `INFO`, their lines as keys and values : a value is a number when `Number`
/// reads one, an object of its pairs when it holds `=`, else a text. `None` where JavaScript throws (a line
/// without `:`, a pair without `=`).
fn parse_info(text: &str) -> Option<Document> {
    let mut out = Document::new();
    let mut section: Option<String> = None;
    let value_of = |text: &str| -> Bson {
        let number = string_to_number(text);
        if number.is_nan() { Bson::String(text.to_owned()) } else { number_value(number) }
    };
    for line in text.split('\n') {
        if line.trim().is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix("# ") {
            let name = name.trim().to_owned();
            out.insert(name.clone(), Document::new());
            section = Some(name);
            continue;
        }
        let mut parts = line.split(':');
        let key = parts.next().unwrap_or_default().trim().to_owned();
        let value = parts.next()?.trim();
        let parsed = if string_to_number(value).is_nan() && value.contains('=') {
            let mut nested = Document::new();
            for pair in value.split(',') {
                if pair.trim().is_empty() {
                    continue;
                }
                let mut halves = pair.split('=');
                let name = halves.next().unwrap_or_default().trim().to_owned();
                let inner = halves.next()?.trim();
                nested.insert(name, value_of(inner));
            }
            Bson::Document(nested)
        } else {
            value_of(value)
        };
        // A line before any section goes to an object nobody keeps.
        if let Some(section) = &section
            && let Ok(holder) = out.get_document_mut(section)
        {
            holder.insert(key, parsed);
        }
    }
    Some(out)
}

/// The store of API Maker's data : `embedded` (SQLite, its file and its format) or `mongodb` (its database), its
/// size and its collections. Never its URL : a password may be in it.
async fn store_information(app: &App) -> Option<Document> {
    let info = app.meta.database().info().await.ok()?;
    let kilobytes = |name: &str| {
        info.get(name)
            .and_then(am_value::js::value::as_number)
            .map_or(Bson::Undefined, |size| Bson::String(format!("{}KB", to_fixed(size / 1024.0, 2))))
    };
    let mut store = doc! {
        "kind": info.get_str("kind").unwrap_or_default(),
        "database": info.get_str("database").unwrap_or_default(),
        "dataSize": kilobytes("dataSize"),
        "storageSize": kilobytes("storageSize"),
        "indexSize": kilobytes("indexSize"),
        "collections": i64::try_from(info.get_array("collections").map(Vec::len).unwrap_or(0)).unwrap_or(0),
    };
    for name in ["file", "format", "madeBy"] {
        if let Some(value) = info.get(name).filter(|value| !matches!(value, Bson::Null)) {
            store.insert(name, value.clone());
        }
    }
    Some(store)
}

/// The database of the logs : how many entries it holds and what it takes (`getLogsInfo`).
async fn logs_information(app: &App) -> Option<Document> {
    let database = app.logs.database(app).await?;
    let count = database.collection::<Document>(crate::logs::store::ENTRIES).count_documents(doc! {}).await;
    // `dbStats` on MongoDB ; the same numbers of the file of an embedded store.
    let stats = database.info().await.ok()?;
    let number = |name: &str| stats.get(name).and_then(am_value::js::value::as_number).unwrap_or(f64::NAN);
    let mut information = Document::new();
    if let Ok(count) = count {
        #[expect(clippy::cast_precision_loss, reason = "a number of entries")]
        information.insert("totalLogs", number_value(count as f64));
    }
    information.insert("storage", format!("{}KB", to_fixed(number("dataSize") / 1024.0, 2)));
    information.insert("indexCount", stats.get("indexes").cloned().unwrap_or(Bson::Undefined));
    information.insert("indexSize", format!("{}KB", to_fixed(number("indexSize") / 1024.0, 2)));
    information.insert("dbName", stats.get("database").cloned().unwrap_or(Bson::Undefined));
    Some(information)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_store_is_told_by_its_kind_and_size_never_by_its_url() {
        let Some((app, _root)) = crate::testing::app_on_store_with("summary_store", &[]).await else { return };
        app.meta
            .database()
            .collection::<Document>("am_users")
            .insert_one(doc! { "name": "a" })
            .await
            .expect("inserted");
        let store = store_information(&app).await.expect("the store");
        let kind = store.get_str("kind").expect("a kind");
        assert!(kind == "embedded" || kind == "mongodb", "{store}");
        assert!(store.get_i64("collections").expect("a count") >= 1);
        assert!(store.get_str("dataSize").expect("a size").ends_with("KB"));
        let text = store.to_string();
        assert!(!text.contains("mongodb://") && !text.contains("sqlite:"), "never a URL : {text}");
        if kind == "embedded" {
            // A temporary store (the tests') has no file to tell.
            assert!(store.get_i64("format").is_ok(), "{store}");
        }
        crate::testing::drop_database(&app).await;
    }

    #[test]
    fn the_answer_of_info_is_read_as_the_node_backend_reads_it() {
        let text = "# Server\r\nredis_version:7.0.9\r\nexecutable:/usr/local/bin/redis-server\r\nconfig_file:\r\n\r\n# Memory\r\nused_memory_human:1.04M\r\ntotal_system_memory_human:7.75G\r\n\r\n# Commandstats\r\ncmdstat_get:calls=10,usec=25,usec_per_call=2.50,rejected_calls=0\r\n";
        let info = parse_info(text).expect("an answer");
        assert_eq!(
            info.get_document("Server").ok().and_then(|server| server.get_str("redis_version").ok()),
            Some("7.0.9")
        );
        // `Number('')` is 0.
        assert_eq!(
            info.get_document("Server")
                .ok()
                .and_then(|server| server.get("config_file"))
                .and_then(am_value::js::value::as_number),
            Some(0.0)
        );
        assert_eq!(
            info.get_document("Memory").ok().and_then(|memory| memory.get_str("used_memory_human").ok()),
            Some("1.04M")
        );
        let get = info
            .get_document("Commandstats")
            .ok()
            .and_then(|stats| stats.get_document("cmdstat_get").ok())
            .expect("the stats of GET");
        assert_eq!(get.get("usec_per_call").and_then(am_value::js::value::as_number), Some(2.5));
        assert!(parse_info("# Server\r\nno colon here\r\n").is_none());
    }
}
