//! The registrations of the clients of web socket events as Redis keeps them, and how they are found again.
//!
//! A registration is a key of its own ([`super::keys`]), which is also the channel its client is told on. Next to
//! the keys, the clients which wait for one event with one condition are listed in a set, and so are the tabs of
//! the admin panel of one account :
//!
//! - `AM:important:ws:cli:<account>:<event>:<shape>:<values>:<client>:<registration>` : a registration ;
//! - `AM:important:ws:idx:<account>:<event>:<shape>:<values>` : the set of the `<client>:<registration>` which wait
//!   under these ;
//! - `AM:important:ws:idx:shapes` : the set of the keys of the shapes of the conditions ;
//! - `AM:important:ws:idx:<account>:ws-local-client-sync` and `…:ws-browser-client-sync` : the local clients of an
//!   account, and the tabs of its admin panel, each by its client.
//!
//! An API which was called asks for the members of the sets of its conditions : what that costs is the number of
//! clients it finds, however many keys Redis holds. (`KEYS <prefix>*`, as the Node.js backend asks, reads every key
//! of Redis each time and keeps Redis from answering anybody else meanwhile ; it also finds the clients of a
//! condition whose hash only begins like the one which was asked for.)
//!
//! A set lives as long as the keys of its members are kept alive. A member whose key is gone (its process ended
//! without a word) is taken out of its set by whoever finds it so. What is asked of Redis goes in as few round
//! trips as there are things to ask : the commands of one question are sent together.

use std::time::Duration;

use redis::aio::ConnectionManager;

use super::keys::CLIENTS;
use crate::app::App;

/// The prefix of the sets the clients are listed in.
pub const LISTS: &str = "AM:important:ws:idx";
/// The set of the keys of the shapes of the conditions.
const SHAPES: &str = "AM:important:ws:idx:shapes";
/// What the key of a tab of the admin panel has after its account (`keyPartBrowserClientSync`).
const BROWSER_TABS: &str = "ws-browser-client-sync";
/// What the key of a local client has after its account (`keyPartLocalClientSync`), before its client.
pub(crate) const LOCAL_CLIENTS: &str = "ws-local-client-sync";
/// How long a question to Redis may take before it counts as not answered.
const PATIENCE: Duration = Duration::from_secs(10);
/// The most commands sent to Redis in one go : a longer question is asked in parts, so that Redis answers the
/// others in between.
const AT_ONCE: usize = 500;

/// One registration, as Redis keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    /// Its key : the channel its client is told on.
    pub key: String,
    /// What is kept under its key : the condition, the fields its client wants, whether it wants the data.
    pub value: String,
    /// The set it is found in, and what it is called there. A local client is found by its key alone.
    pub listed: Option<(String, String)>,
    /// The key of the shape of its condition, and the shape.
    pub shape: Option<(String, String)>,
}

impl Entry {
    /// A registration whose key is `<prefix>:<member>` : it is listed as `member` in the set of `prefix`.
    pub(crate) fn listed_under(prefix: &str, member: &str, value: String) -> Self {
        Self {
            key: format!("{prefix}:{member}"),
            value,
            listed: Some((list_of(prefix), member.to_owned())),
            shape: None,
        }
    }
}

/// The set the clients under a prefix of their keys are listed in : the prefix, among the sets.
#[must_use]
pub fn list_of(prefix: &str) -> String {
    format!("{LISTS}{}", prefix.strip_prefix(CLIENTS).unwrap_or(prefix))
}

/// The prefix of the keys of the tabs of the admin panel of an account.
#[must_use]
pub fn tabs_prefix(user_id: &str) -> String {
    format!("{CLIENTS}:{user_id}:{BROWSER_TABS}")
}

/// The prefix of the keys of the local clients of an account : several developers sync an account with its sync
/// token, each on a key of its own.
#[must_use]
pub fn local_clients_prefix(user_id: &str) -> String {
    format!("{CLIENTS}:{user_id}:{LOCAL_CLIENTS}")
}

/// Sends the commands of a pipeline together, and gives what Redis answered. `None` when Redis did not answer.
async fn asked<T: redis::FromRedisValue>(
    connection: &mut ConnectionManager,
    pipeline: &redis::Pipeline,
    what: &'static str,
) -> Option<T> {
    match tokio::time::timeout(PATIENCE, pipeline.query_async::<T>(connection)).await {
        Ok(Ok(answer)) => Some(answer),
        Ok(Err(error)) => {
            tracing::warn!(%error, "{what}");
            None
        }
        Err(_) => {
            tracing::warn!("{what} : Redis did not answer in time");
            None
        }
    }
}

/// Keeps registrations for `seconds` : their keys, the shapes of their conditions, and their places in the sets.
/// What is kept already is kept anew, so the same call keeps registrations alive, and writes again what Redis
/// lost. `false` when Redis did not take them all.
pub(crate) async fn keep(app: &App, entries: &[&Entry], seconds: u64) -> bool {
    if entries.is_empty() {
        return true;
    }
    let Some(mut connection) = app.events.connection().await else { return false };
    let mut kept = true;
    for part in entries.chunks(AT_ONCE / 4) {
        let mut pipeline = redis::pipe();
        for entry in part {
            // The key first : a member of a set always has its key.
            pipeline.cmd("SET").arg(&entry.key).arg(&entry.value).arg("EX").arg(seconds).ignore();
            if let Some((key, shape)) = &entry.shape {
                pipeline.cmd("SET").arg(key).arg(shape).arg("EX").arg(seconds).ignore();
                pipeline.cmd("SADD").arg(SHAPES).arg(key).ignore();
            }
            if let Some((list, member)) = &entry.listed {
                pipeline.cmd("SADD").arg(list).arg(member).ignore();
                pipeline.cmd("EXPIRE").arg(list).arg(seconds).ignore();
            }
        }
        pipeline.cmd("EXPIRE").arg(SHAPES).arg(seconds).ignore();
        kept &=
            asked::<()>(&mut connection, &pipeline, "registrations of clients of web socket events could not be kept")
                .await
                .is_some();
    }
    kept
}

/// Forgets registrations : their keys and their places in the sets. The keys of the shapes stay : other clients
/// may wait with them, and they expire. Gives the registrations Redis did not take, for who asks again.
pub(crate) async fn forget<'a>(app: &App, entries: &[&'a Entry]) -> Vec<&'a Entry> {
    if entries.is_empty() {
        return Vec::new();
    }
    let Some(mut connection) = app.events.connection().await else { return entries.to_vec() };
    let mut kept = Vec::new();
    for part in entries.chunks(AT_ONCE / 2) {
        let mut pipeline = redis::pipe();
        for entry in part {
            pipeline.cmd("DEL").arg(&entry.key).ignore();
            if let Some((list, member)) = &entry.listed {
                pipeline.cmd("SREM").arg(list).arg(member).ignore();
            }
        }
        let removed = asked::<()>(
            &mut connection,
            &pipeline,
            "registrations of clients of web socket events could not be removed",
        )
        .await;
        if removed.is_none() {
            kept.extend_from_slice(part);
        }
    }
    kept
}

/// The clients which wait under prefixes of their keys, for each prefix in its order : the key of each client and
/// what it registered. Empty lists when Redis can not be asked.
pub(crate) async fn clients(app: &App, prefixes: &[String]) -> Vec<Vec<(String, String)>> {
    let mut found: Vec<Vec<(String, String)>> = vec![Vec::new(); prefixes.len()];
    if prefixes.is_empty() {
        return found;
    }
    let Some(mut connection) = app.events.connection().await else { return found };
    // The members of the sets : one question for all the prefixes.
    let mut listed: Vec<(usize, String)> = Vec::new();
    for (start, part) in prefixes.chunks(AT_ONCE).enumerate() {
        let mut pipeline = redis::pipe();
        for prefix in part {
            pipeline.cmd("SMEMBERS").arg(list_of(prefix));
        }
        let Some(members) = asked::<Vec<Vec<String>>>(
            &mut connection,
            &pipeline,
            "the clients of a web socket event could not be listed",
        )
        .await
        else {
            return found;
        };
        for (offset, members) in members.into_iter().enumerate() {
            let at = start * AT_ONCE + offset;
            listed.extend(members.into_iter().map(|member| (at, member)));
        }
    }
    // What each of them registered. A member without its key is gone : it leaves its set.
    let mut gone: Vec<(usize, String)> = Vec::new();
    for part in listed.chunks(AT_ONCE) {
        let keys: Vec<String> = part.iter().map(|(at, member)| format!("{}:{member}", prefixes[*at])).collect();
        let mut pipeline = redis::pipe();
        pipeline.cmd("MGET").arg(&keys);
        let Some((values,)) = asked::<(Vec<Option<String>>,)>(
            &mut connection,
            &pipeline,
            "the registrations of the clients of a web socket event could not be read",
        )
        .await
        else {
            break;
        };
        for (((at, member), key), value) in part.iter().zip(keys).zip(values) {
            match value {
                Some(value) => found[*at].push((key, value)),
                None => gone.push((*at, member.clone())),
            }
        }
    }
    for part in gone.chunks(AT_ONCE) {
        let mut pipeline = redis::pipe();
        for (at, member) in part {
            pipeline.cmd("SREM").arg(list_of(&prefixes[*at])).arg(member).ignore();
        }
        let _ = asked::<()>(&mut connection, &pipeline, "clients which are gone could not be taken out of their lists")
            .await;
    }
    found
}

/// The keys of the tabs of the admin panel of an account which are connected, on any server : the channels they
/// are told on (`getListOfKeys` of `…:ws-browser-client-sync:*`).
pub async fn tabs_of(app: &App, user_id: &str) -> Vec<String> {
    let prefix = tabs_prefix(user_id);
    let found = clients(app, std::slice::from_ref(&prefix)).await;
    found.into_iter().flatten().map(|(key, _)| key).collect()
}

/// The name of the person a tab is of, in what is kept of the tab.
pub(crate) const PERSON_OF_TAB: &str = "person";

/// The keys of the tabs one person has open on an account : for what only that person is told. The root user may have
/// a tab of any account open.
pub async fn tabs_of_person(app: &App, user_id: &str, person: &str) -> Vec<String> {
    let prefix = tabs_prefix(user_id);
    let found = clients(app, std::slice::from_ref(&prefix)).await;
    found.into_iter().flatten().filter(|(_, value)| is_of_person(value, person)).map(|(key, _)| key).collect()
}

/// Whether what is kept of a tab names a person.
fn is_of_person(value: &str, person: &str) -> bool {
    !person.is_empty()
        && serde_json::from_str::<serde_json::Value>(value).is_ok_and(|kept| kept[PERSON_OF_TAB] == person)
}

/// The local clients of an account which are connected, on any server : the key of each (its channel) and what is
/// kept under it (what it said of itself, [`super::local_client::Presence`]).
pub async fn local_clients_of(app: &App, user_id: &str) -> Vec<(String, String)> {
    let prefix = local_clients_prefix(user_id);
    clients(app, std::slice::from_ref(&prefix)).await.into_iter().flatten().collect()
}

/// The channels of the local clients of an account, but the one of the client `skip` (the one which made the change
/// they are told).
pub async fn local_client_channels(app: &App, user_id: &str, skip: Option<&str>) -> Vec<String> {
    local_clients_of(app, user_id)
        .await
        .into_iter()
        .map(|(key, _)| key)
        .filter(|key| skip.is_none_or(|skip| skip.is_empty() || key.rsplit(':').next() != Some(skip)))
        .collect()
}

/// Publishes messages on channels, in their order (`RedisUtils.publish` for each) : `(channel, message)`.
pub(crate) async fn publish(app: &App, messages: &[(String, String)]) {
    if messages.is_empty() {
        return;
    }
    let Some(mut connection) = app.events.connection().await else { return };
    for part in messages.chunks(AT_ONCE) {
        let mut pipeline = redis::pipe();
        for (channel, message) in part {
            pipeline.cmd("PUBLISH").arg(channel).arg(message).ignore();
        }
        let _ = asked::<()>(&mut connection, &pipeline, "messages for clients of web socket events were not published")
            .await;
    }
}

/// The shapes of the conditions Redis holds whose keys begin with `prefix` (all of them with `""`), with the seconds
/// each has left : `(key, shape, seconds)` (`syncWSClientKeysFromRedisToInternalCache`). A shape whose key expired
/// leaves the set.
pub(crate) async fn shapes(app: &App, prefix: &str) -> Vec<(String, String, i64)> {
    let Some(mut connection) = app.events.connection().await else { return Vec::new() };
    let mut pipeline = redis::pipe();
    pipeline.cmd("SMEMBERS").arg(SHAPES);
    let Some((keys,)) = asked::<(Vec<String>,)>(
        &mut connection,
        &pipeline,
        "the shapes of the conditions of web socket events could not be listed",
    )
    .await
    else {
        return Vec::new();
    };
    let keys: Vec<String> = keys.into_iter().filter(|key| key.starts_with(prefix)).collect();
    let mut found = Vec::with_capacity(keys.len());
    let mut gone: Vec<&String> = Vec::new();
    for part in keys.chunks(AT_ONCE / 2) {
        let mut pipeline = redis::pipe();
        for key in part {
            pipeline.cmd("GET").arg(key);
            pipeline.cmd("TTL").arg(key);
        }
        let Some(answers) = asked::<Vec<redis::Value>>(
            &mut connection,
            &pipeline,
            "the shapes of the conditions of web socket events could not be read",
        )
        .await
        else {
            break;
        };
        for (key, answer) in part.iter().zip(answers.chunks(2)) {
            let shape =
                answer.first().and_then(|value| redis::from_redis_value_ref::<Option<String>>(value).ok()).flatten();
            let seconds = answer.get(1).and_then(|value| redis::from_redis_value_ref::<i64>(value).ok()).unwrap_or(0);
            match shape {
                Some(shape) => found.push((key.clone(), shape, seconds)),
                None => gone.push(key),
            }
        }
    }
    for part in gone.chunks(AT_ONCE) {
        let mut pipeline = redis::pipe();
        pipeline.cmd("SREM").arg(SHAPES).arg(part).ignore();
        let _ =
            asked::<()>(&mut connection, &pipeline, "shapes which are gone could not be taken out of their list").await;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clients_of_a_condition_are_listed_next_to_their_keys() {
        let prefix = "AM:important:ws:cli:u:custom-api:getOrders:1:2";
        assert_eq!(list_of(prefix), "AM:important:ws:idx:u:custom-api:getOrders:1:2");
        let entry = Entry::listed_under(prefix, "g:e", "{}".to_owned());
        assert_eq!(entry.key, "AM:important:ws:cli:u:custom-api:getOrders:1:2:g:e");
        assert_eq!(entry.listed, Some(("AM:important:ws:idx:u:custom-api:getOrders:1:2".to_owned(), "g:e".to_owned())));
        assert_eq!(entry.shape, None);
        // A longer hash is another set : `…:1:2` never finds the clients of `…:1:23`.
        assert_ne!(list_of("AM:important:ws:cli:u:custom-api:getOrders:1:23"), list_of(prefix));
        // What is no key of a client is listed under its own name.
        assert_eq!(list_of("other"), "AM:important:ws:idxother");
    }

    #[test]
    fn the_tabs_of_an_account_have_a_list_of_their_own() {
        assert_eq!(
            tabs_prefix("608ea15e890e0c4d20101a4d"),
            "AM:important:ws:cli:608ea15e890e0c4d20101a4d:ws-browser-client-sync"
        );
        assert_eq!(list_of(&tabs_prefix("u")), "AM:important:ws:idx:u:ws-browser-client-sync");
        let tab = Entry::listed_under(&tabs_prefix("u"), "guid", "{}".to_owned());
        assert_eq!(tab.key, "AM:important:ws:cli:u:ws-browser-client-sync:guid");
    }

    #[test]
    fn the_local_clients_of_an_account_have_a_list_of_their_own() {
        assert_eq!(
            local_clients_prefix("608ea15e890e0c4d20101a4d"),
            "AM:important:ws:cli:608ea15e890e0c4d20101a4d:ws-local-client-sync"
        );
        assert_eq!(list_of(&local_clients_prefix("u")), "AM:important:ws:idx:u:ws-local-client-sync");
        let local = Entry::listed_under(&local_clients_prefix("u"), "guid", "{}".to_owned());
        assert_eq!(local.key, "AM:important:ws:cli:u:ws-local-client-sync:guid");
        assert_ne!(list_of(&local_clients_prefix("u")), list_of(&tabs_prefix("u")));
        // A tab is of the person it names, of nobody when it names none.
        assert!(is_of_person(r#"{"condition":{},"person":"p1"}"#, "p1"));
        assert!(!is_of_person(r#"{"condition":{},"person":"root"}"#, "p1"));
        assert!(
            !is_of_person(r#"{"condition":{}}"#, "p1")
                && !is_of_person(r#"{"condition":{}}"#, "")
                && !is_of_person("x", "p1")
        );
    }
}
