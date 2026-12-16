//! When a scheduler runs next and when it ran (`SchedulerRunsUtils`, `POST /api/sites/schedulers/run-info`) : the
//! "Schedule" panel of the form of a scheduler.
//!
//! The next runs come from the port of the `cron` package (`crate::cron`), the one schedulers fire on. The past
//! runs are what the process which ran a scheduler wrote into the Redis of the installation : its last runs, and
//! the runs which started and did not end.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_number, to_text};

use crate::app::App;
use crate::cron::{CronTime, Zone};
use crate::error::Thrown;
use crate::request::ApiRequest;

/// The recent runs of a scheduler (`keyPrefixSchedulerRuns`), a list of JSON rows.
pub(crate) const RUNS: &str = "AM:important:scheduler-runs";
/// The runs which started and did not end (`keyPrefixSchedulerRunsInProgress`), a hash by request id.
pub(crate) const RUNS_IN_PROGRESS: &str = "AM:important:scheduler-runs-now";
/// The key a process keeps while it runs a scheduler (`keyPrefixScheduler`).
pub(crate) const STATUS: &str = "AM:important:scheduler";

/// Upcoming runs per interval when the request names no count, and the most it may ask for.
const DEFAULT_COUNT: f64 = 5.0;
const MOST_COUNT: f64 = 30.0;
/// Intervals one request is answered for.
const MOST_INTERVALS: usize = 50;
/// Finished runs kept per scheduler : a scheduler which runs in every runner starts many at each moment.
const KEPT_RUNS: i64 = 100;
/// A run is taken for dead this long after its timeout.
const GRACE_MILLIS: f64 = 60_000.0;
/// The timeout of a scheduler which names none (`DEFAULT_UNDICI_TIMEOUT`).
const DEFAULT_TIMEOUT_MILLIS: f64 = 600_000.0;
/// An error is kept as its first line, this long at most.
const MOST_ERROR_LENGTH: usize = 300;

/// `runInfo` : the next runs of the intervals of the body, and with `schedulerId` the state and the runs of that
/// scheduler.
///
/// # Errors
///
/// A scheduler id which is none, or a scheduler which is not there (or of another account).
pub async fn run_info(app: &Arc<App>, request: &ApiRequest, person: Option<&Document>) -> Result<Bson, Thrown> {
    let empty = Document::new();
    let body = match &request.body {
        Bson::Document(body) => body,
        _ => &empty,
    };
    let now = bson::DateTime::now().timestamp_millis();
    let intervals = next_runs(body.get("intervals"), body.get("count"), now);
    let mut answer = doc! { "serverTime": now, "intervals": intervals };
    if let Some(id) = body.get("schedulerId").filter(|id| is_truthy(id)) {
        state_of(app, &to_text(id), person, &mut answer).await?;
    }
    Ok(Bson::Document(answer))
}

/// `getNextRuns` : for every interval (50 at most), its expression, its zone, whether it is active, and its next
/// runs; an interval which can not be evaluated says why.
fn next_runs(intervals: Option<&Bson>, count: Option<&Bson>, now: i64) -> Vec<Bson> {
    // `Math.min(Math.max(Math.floor(Number(count)) || 5, 1), 30)`
    let asked = count.map_or(f64::NAN, to_number).floor();
    let wanted = if asked.is_nan() || asked == 0.0 { DEFAULT_COUNT } else { asked };
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "from 1 to 30")]
    let wanted = wanted.clamp(1.0, MOST_COUNT) as usize;
    let items = match intervals {
        Some(Bson::Array(items)) => items.as_slice(),
        _ => &[],
    };
    let mut answered = Vec::with_capacity(items.len().min(MOST_INTERVALS));
    for interval in items.iter().take(MOST_INTERVALS) {
        let get = |name: &str| interval.as_document().and_then(|interval| interval.get(name));
        let text = |value: Option<&Bson>| value.filter(|value| is_truthy(value)).map(to_text).unwrap_or_default();
        let expression = if get("timeInterval").and_then(|kind| kind.as_str()) == Some("CUSTOM") {
            am_value::js::value::trim(&text(get("customInterval"))).to_owned()
        } else {
            am_value::js::value::trim(&text(get("timeInterval"))).to_owned()
        };
        let zone_name = text(get("timeZone"));
        let active = !matches!(get("active"), Some(Bson::Boolean(false)));
        let mut runs =
            doc! { "cron": &expression, "timeZone": &zone_name, "active": active, "valid": false, "nextRuns": [] };
        let error = if expression.is_empty() {
            Some("Please provide a cron expression.".to_owned())
        } else if zone_name.is_empty() {
            Some("Please select a time zone.".to_owned())
        } else {
            match runs_of(&expression, &zone_name, wanted, now) {
                Ok(next) => {
                    runs.insert("nextRuns", next);
                    runs.insert("valid", true);
                    None
                }
                Err(error) => Some(
                    Some(first_line(&error))
                        .filter(|line| !line.is_empty())
                        .unwrap_or_else(|| "This cron expression is not valid.".to_owned()),
                ),
            }
        };
        if let Some(error) = error {
            runs.insert("error", error);
        }
        answered.push(Bson::Document(runs));
    }
    answered
}

/// `new CronTime(expression, zone)`, then `wanted` times `getNextDateFrom` : the zone is checked first.
fn runs_of(expression: &str, zone_name: &str, wanted: usize, now: i64) -> Result<Vec<i64>, String> {
    let zone = Zone::of(zone_name).ok_or_else(|| "Invalid timezone.".to_owned())?;
    let time = CronTime::parse(expression)?;
    let mut cursor = now;
    let mut runs = Vec::with_capacity(wanted);
    for _ in 0..wanted {
        cursor = time.next_from(cursor, zone, now)?;
        runs.push(cursor);
    }
    Ok(runs)
}

/// What is kept of an error : its first line, trimmed, cut to 300 characters.
fn first_line(text: &str) -> String {
    let line = am_value::js::value::trim(text.split('\n').next().unwrap_or_default());
    String::from_utf16_lossy(&line.encode_utf16().take(MOST_ERROR_LENGTH).collect::<Vec<u16>>())
}

/// `fillStateOfScheduler` : whether the scheduler is active, running (a process keeps its key while it runs it),
/// of a developer, and its recent runs and the runs in progress. The scheduler is looked for with the account of
/// the token of the panel; the token of the process reads any scheduler.
async fn state_of(app: &App, id: &str, person: Option<&Document>, answer: &mut Document) -> Result<(), Thrown> {
    if id.len() != 24 || !id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(Thrown::Errors(vec![
            doc! { "code": crate::consts::status::BAD_REQUEST, "message": format!("'{id}' is not a valid scheduler id.") },
        ]));
    }
    let mut filter = doc! { "_id": id };
    if let Some(user) = person.and_then(|person| person.get("_id")).filter(|user| is_truthy(user)) {
        filter.insert("user", to_text(user));
    }
    let filter = super::generic::cast_filter(super::models::Model::Schedulers, &filter)?;
    let projection =
        doc! { "isActive": 1, "isRunning": 1, "isDevUserItem": 1, "schedulerTimeoutInMinutes": 1, "runOn": 1 };
    let scheduler = super::generic::documents(app, super::models::Model::Schedulers)
        .await
        .find_one(filter)
        .projection(projection)
        .await
        .map_err(crate::engine::mongo::exception)?;
    let Some(scheduler) = scheduler else {
        return Err(Thrown::Errors(vec![
            doc! { "code": crate::consts::status::NOT_FOUND, "message": "This scheduler no longer exists." },
        ]));
    };
    // A scheduler of one server runs on the server which holds its key ; one of every server on every server which says
    // that it runs it.
    let run_on = crate::jobs::schedulers::RunOn::of(&scheduler);
    let servers = if run_on.everywhere() {
        crate::jobs::schedulers::everywhere_servers(app, id).await
    } else {
        crate::kv::get(app, &format!("{STATUS}:{id}")).await.filter(|owner| !owner.is_empty()).into_iter().collect()
    };
    let owner = servers.first().cloned();
    let running = owner.is_some();
    let minutes =
        scheduler.get("schedulerTimeoutInMinutes").filter(|minutes| is_truthy(minutes)).map_or(0.0, to_number);
    let timeout =
        Some(minutes * 60_000.0).filter(|millis| *millis != 0.0 && !millis.is_nan()).unwrap_or(DEFAULT_TIMEOUT_MILLIS);
    answer.insert("isActive", scheduler.get("isActive").is_some_and(is_truthy));
    answer.insert("isRunning", running);
    answer.insert("runOn", run_on.name());
    // The server which runs it : its id, and what it says it is ; every one of them for a scheduler of every server.
    if let Some(owner) = owner {
        let described = crate::servers::described(app, &servers).await;
        let server = |id: &String| {
            let known = described.get(id);
            doc! {
                "serverId": id,
                "serverName": known.map_or(id.as_str(), |known| known.name.as_str()),
                "address": known.map(|known| known.address.as_str()).unwrap_or_default(),
            }
        };
        answer.insert("runningOn", server(&owner));
        if run_on.everywhere() {
            answer.insert("runningOnServers", servers.iter().map(server).map(Bson::Document).collect::<Vec<Bson>>());
        }
    }
    answer.insert("isDevUserItem", scheduler.get("isDevUserItem").is_some_and(is_truthy));
    answer.insert("recentRuns", recent_runs(app, id).await);
    answer.insert("inProgress", runs_in_progress(app, id, timeout).await);
    Ok(())
}

/// Which server runs each scheduler of the account of the panel (the token of the process : of every account) :
/// `{ <id of the scheduler>: { serverId, serverName, address } }`, and for a scheduler of every server `runOn` and
/// `servers`, every server which runs it (the first one above). A scheduler which runs nowhere is not in it.
///
/// # Errors
///
/// When MongoDB fails.
pub async fn running_on(app: &App, person: Option<&Document>) -> Result<Bson, Thrown> {
    let mut filter = doc! { "active": true };
    if let Some(user) = person.and_then(|person| person.get("_id")).filter(|user| is_truthy(user)) {
        filter.insert("user", to_text(user));
    }
    let filter = super::generic::cast_filter(super::models::Model::Schedulers, &filter)?;
    let found = app.find_projected(crate::app::collection::SCHEDULERS, filter, doc! { "_id": 1, "runOn": 1 }).await?;
    let mut ids = Vec::new();
    let mut everywhere = Vec::new();
    for scheduler in found.iter() {
        let Some(id) = scheduler.get("_id").map(to_text) else { continue };
        let run_on = crate::jobs::schedulers::RunOn::of(scheduler);
        if run_on.everywhere() {
            let servers = crate::jobs::schedulers::everywhere_servers(app, &id).await;
            everywhere.push((id, run_on, servers));
        } else {
            ids.push(id);
        }
    }
    let owners = crate::jobs::schedulers::owners(app, &ids).await;
    let mut servers: Vec<String> =
        owners.values().cloned().chain(everywhere.iter().flat_map(|(_, _, servers)| servers.iter().cloned())).collect();
    servers.sort_unstable();
    servers.dedup();
    let described = crate::servers::described(app, &servers).await;
    let server = |id: &String| {
        let known = described.get(id);
        doc! {
            "serverId": id,
            "serverName": known.map_or(id.as_str(), |known| known.name.as_str()),
            "address": known.map(|known| known.address.as_str()).unwrap_or_default(),
        }
    };
    let mut answer = Document::new();
    for id in &ids {
        if let Some(owner) = owners.get(id) {
            answer.insert(id.as_str(), server(owner));
        }
    }
    for (id, run_on, servers) in &everywhere {
        let Some(first) = servers.first() else { continue };
        let mut entry = server(first);
        entry.insert("runOn", run_on.name());
        entry.insert("servers", servers.iter().map(server).map(Bson::Document).collect::<Vec<Bson>>());
        answer.insert(id.as_str(), entry);
    }
    Ok(Bson::Document(answer))
}

/// A row of runs as it was written : an object with a number `startedAt`, else nothing.
fn parsed(row: &str) -> Option<(f64, Bson)> {
    let value = am_value::json::parse(row).ok()?;
    let started = match value.as_document()?.get("startedAt")? {
        Bson::Int32(number) => f64::from(*number),
        Bson::Int64(number) => *number as f64,
        Bson::Double(number) => *number,
        _ => return None,
    };
    Some((started, value))
}

/// `getRecentRuns` : the last runs of a scheduler, the most recent first.
async fn recent_runs(app: &App, id: &str) -> Vec<Bson> {
    let rows = crate::kv::range(app, &format!("{RUNS}:{id}"), 0, KEPT_RUNS - 1).await;
    let mut runs: Vec<(f64, Bson)> = rows.iter().filter_map(|row| parsed(row)).collect();
    runs.sort_by(|left, right| right.0.partial_cmp(&left.0).unwrap_or(std::cmp::Ordering::Equal));
    runs.into_iter().map(|(_, run)| run).collect()
}

/// `getRunsInProgress` : the runs which started and did not end, the oldest first. A run whose process went away
/// (older than the timeout and a minute) is dropped, and removed for the next reader.
async fn runs_in_progress(app: &App, id: &str, timeout: f64) -> Vec<Bson> {
    let key = format!("{RUNS_IN_PROGRESS}:{id}");
    let now = bson::DateTime::now().timestamp_millis() as f64;
    let mut fields = crate::kv::fields(app, &key).await;
    // `Object.keys` of the hash : the names which are indexes of an array first, in their order.
    fields.sort_by_key(|(name, _)| am_value::json::array_index(name).map_or(u64::MAX, u64::from));
    let mut alive = Vec::new();
    let mut dead = Vec::new();
    for (request_id, row) in fields {
        match parsed(&row) {
            Some((started, run)) if now - started <= timeout + GRACE_MILLIS => alive.push((started, run)),
            _ => dead.push(request_id),
        }
    }
    crate::kv::remove_fields(app, &key, &dead).await;
    alive.sort_by(|left, right| left.0.partial_cmp(&right.0).unwrap_or(std::cmp::Ordering::Equal));
    alive.into_iter().map(|(_, run)| run).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intervals_are_answered_as_the_node_backend_answers_them() {
        let now = am_value::js::date::parse("2026-01-15T10:20:30.000Z").unwrap_or(0);
        let intervals = bson::bson!([
            { "timeInterval": "0 0 * * *", "timeZone": "Asia/Kolkata" },
            { "timeInterval": "CUSTOM", "customInterval": "  */30 * * * *  ", "timeZone": "UTC", "active": false },
            { "timeInterval": "", "timeZone": "UTC" },
            { "timeInterval": "0 0 * * *" },
            { "timeInterval": "0 0 * * *", "timeZone": "Nowhere/Invalid" },
            { "timeInterval": "nope", "timeZone": "UTC" },
            5,
        ]);
        let answered = next_runs(Some(&intervals), Some(&Bson::String("2.9".to_owned())), now);
        let text = am_value::json::to_string(&Bson::Array(answered));
        assert_eq!(
            text,
            concat!(
                r#"[{"cron":"0 0 * * *","timeZone":"Asia/Kolkata","active":true,"valid":true,"nextRuns":[1768501800000,1768588200000]},"#,
                r#"{"cron":"*/30 * * * *","timeZone":"UTC","active":false,"valid":true,"nextRuns":[1768473000000,1768474800000]},"#,
                r#"{"cron":"","timeZone":"UTC","active":true,"valid":false,"nextRuns":[],"error":"Please provide a cron expression."},"#,
                r#"{"cron":"0 0 * * *","timeZone":"","active":true,"valid":false,"nextRuns":[],"error":"Please select a time zone."},"#,
                r#"{"cron":"0 0 * * *","timeZone":"Nowhere/Invalid","active":true,"valid":false,"nextRuns":[],"error":"Invalid timezone."},"#,
                r#"{"cron":"nope","timeZone":"UTC","active":true,"valid":false,"nextRuns":[],"error":"Unknown alias: nop"},"#,
                r#"{"cron":"","timeZone":"","active":true,"valid":false,"nextRuns":[],"error":"Please provide a cron expression."}]"#,
            )
        );
        assert_eq!(next_runs(None, None, now).len(), 0);
        let many = Bson::Array(vec![Bson::Document(doc! { "timeInterval": "* * * * *", "timeZone": "UTC" }); 60]);
        let answered = next_runs(Some(&many), Some(&Bson::Int32(99)), now);
        assert_eq!(answered.len(), 50);
        assert_eq!(answered[0].as_document().and_then(|runs| runs.get_array("nextRuns").ok()).map(Vec::len), Some(30));
    }
}
