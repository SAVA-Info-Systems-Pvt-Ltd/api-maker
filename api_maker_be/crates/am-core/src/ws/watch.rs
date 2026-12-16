//! What a process which went without a word left in Redis.
//!
//! A process which stops takes the registrations of its clients out of Redis first ([`super::server::close_all`]).
//! One which is killed, or whose machine goes, takes nothing out : the keys of its clients stay until they expire,
//! three hours at the most. Meanwhile every API which is called finds them, publishes for clients nobody holds any
//! more, and counts them among the clients it told.
//!
//! So every process which takes clients says so, and looks at the others :
//!
//! - It has a **tag**, five bytes made by chance when it starts ([`super::server::Clients::tag`]), and the id of
//!   every client it lets in carries it. The id of a client is in the key of each of its registrations, so the keys
//!   of a process are told from all the others by the keys themselves : nothing more is kept for it.
//! - Every [`LOOK`] it writes a key which says that it is alive, for [`ALIVE_SECONDS`], and keeps its tag in the
//!   set of the processes which take clients ([`PROCESSES`]). A server does from its start, clients or not.
//! - A tag in that set whose key is gone is the one of a process which went without a word : the first process
//!   which sees it takes its registrations out of Redis ([`sweep`]), their keys and their places in the sets, and
//!   the tag out of the set. What a killed process left is gone within a minute, not after three hours.
//!
//! A process which was taken for gone and is not (it did not reach Redis for longer than its key lives) finds its
//! tag missing at its next look, and writes all its registrations again. So does a process which made registrations
//! Redis did not take, at its first look which reaches Redis : the process which starts in the place of one which
//! held a million clients finds Redis answering nobody for seconds, while it takes back the channels the other one
//! listened on, and its clients come back meanwhile.
//!
//! The local clients of an account and the tabs of its panel have keys of their clients, listed in the sets of the
//! account : they go the same way. The other local clients of an account whose local client went, and its tabs, are
//! told who is connected now ([`super::local_client::presence_changed`]).

use std::sync::Arc;
use std::time::Duration;

use redis::aio::ConnectionManager;

use super::keys::CLIENTS;
use super::registry;
use crate::app::App;

/// The set of the tags of the processes which take clients.
pub const PROCESSES: &str = "AM:important:ws:srv";
/// How often a process says that it is alive, and looks at the others.
pub const LOOK: Duration = Duration::from_secs(10);
/// How long the word that a process is alive lasts : four looks, so that a process which is slow for a moment is
/// not taken for gone.
pub const ALIVE_SECONDS: u64 = 45;
/// How long a process which takes out what another left has for a part of it, before another process may take
/// the work over.
const SWEEP_SECONDS: u64 = 60;
/// How many keys Redis looks at in one step of a search, and the most commands sent to it in one go.
const AT_ONCE: usize = 500;
/// How long a question to Redis may take before it counts as not answered.
const PATIENCE: Duration = Duration::from_secs(10);
/// How long a process which was taken for gone waits for who takes its registrations out to be done, before it
/// writes them again.
const SWEPT_PATIENCE: Duration = Duration::from_secs(90);
/// What the key of a tab of the admin panel has before its client (`keyPartBrowserClientSync`).
const BROWSER_TABS: &str = "ws-browser-client-sync";

/// The key which says that the process of a tag is alive.
#[must_use]
pub fn alive_key(tag: &str) -> String {
    format!("{PROCESSES}:{tag}")
}

/// The key held by who takes out what the process of a tag left.
fn sweep_key(tag: &str) -> String {
    format!("AM:important:ws:swp:{tag}")
}

/// A tag as it is written : ten hexadecimal digits.
#[must_use]
pub fn written(tag: [u8; 5]) -> String {
    hex::encode(tag)
}

/// Whether `id` is the id of a client of the process of `tag` : twenty four hexadecimal digits, the tag behind
/// the first eight.
fn is_client_of(id: &str, tag: &str) -> bool {
    is_id(id) && id.get(8..18) == Some(tag)
}

fn is_id(id: &str) -> bool {
    id.len() == 24 && id.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// What the key of a registration is listed as, when it is one of a client of the process of `tag` : the set of
/// its condition and its name there. A registration for an event ends with its client and its own id, the one of
/// a tab of the admin panel or of a local client with its client.
fn listed_of(key: &str, tag: &str) -> Option<(String, String)> {
    key.strip_prefix(CLIENTS)?.strip_prefix(':')?;
    let mut ends = key.rsplitn(3, ':');
    let (last, before) = (ends.next()?, ends.next()?);
    let member = if is_client_of(before, tag) && is_id(last) {
        before.len() + 1 + last.len()
    } else if (before == BROWSER_TABS || before == registry::LOCAL_CLIENTS) && is_client_of(last, tag) {
        last.len()
    } else {
        return None;
    };
    let prefix = key.len().checked_sub(member + 1)?;
    Some((registry::list_of(key.get(..prefix)?), key.get(prefix + 1..)?.to_owned()))
}

/// Sends the commands of a pipeline together, and gives what Redis answered. `None` when Redis did not answer.
async fn asked<T: redis::FromRedisValue>(connection: &mut ConnectionManager, pipeline: &redis::Pipeline) -> Option<T> {
    match tokio::time::timeout(PATIENCE, pipeline.query_async::<T>(connection)).await {
        Ok(Ok(answer)) => Some(answer),
        Ok(Err(error)) => {
            tracing::warn!(%error, "the processes which hold clients of web socket events could not be looked at");
            None
        }
        Err(_) => None,
    }
}

/// Says that this process is alive and looks at the others, now and every [`LOOK`], for as long as the process
/// runs. A server starts it when it starts ([`super::start`]), before it has any client : the one which comes back
/// after it was killed takes out what it left itself, whether or not its clients come back. Any other process
/// starts it with its first client.
pub(crate) fn start(app: &Arc<App>) {
    if app.ws_clients.watched() {
        return;
    }
    let state = Arc::downgrade(app);
    // Work of the process : were it gone after a panic, the others would take this process for gone.
    crate::background::forever("the look at the processes which hold clients of web socket events", move || {
        let state = state.clone();
        async move {
            // The first look finds the tag new : nothing of this process was taken out.
            let mut known = false;
            loop {
                let Some(app) = state.upgrade() else { return };
                // A process which stops says nothing more : what it did not take out itself is taken out by the
                // others once its word ran out.
                if app.ws_clients.is_stopping() {
                    return;
                }
                known = look(&app, known).await;
                drop(app);
                tokio::time::sleep(LOOK).await;
            }
        }
    });
}

/// One look : this process says that it is alive, and what the processes which went without a word left is taken
/// out. `known` says that the others knew this process already : were its tag missing then, somebody took it for
/// gone, and its registrations are written again ; so they are when Redis did not take some of them. Gives whether
/// the others know it now.
pub(crate) async fn look(app: &Arc<App>, known: bool) -> bool {
    let Some(mut connection) = app.events.connection().await else { return known };
    let own = written(app.ws_clients.tag());
    let mut pipeline = redis::pipe();
    pipeline.cmd("SET").arg(alive_key(&own)).arg(&app.settings.identity.unique_process_id).arg("EX").arg(ALIVE_SECONDS);
    pipeline.ignore().cmd("SADD").arg(PROCESSES).arg(&own).cmd("SMEMBERS").arg(PROCESSES);
    let Some((added, tags)) = asked::<(i64, Vec<String>)>(&mut connection, &pipeline).await else { return known };
    let unkept = app.ws_clients.take_unkept();
    if known && added > 0 {
        written_again(app, &mut connection, &own).await;
    } else if unkept {
        // Behind the look, which goes on saying that this process is alive however long that takes.
        tracing::info!("registrations Redis did not take are written again");
        let app = Arc::clone(app);
        tokio::spawn(async move { super::server::keep_all(&app).await });
    }
    let others: Vec<&String> = tags.iter().filter(|tag| **tag != own).collect();
    if others.is_empty() {
        return true;
    }
    let mut pipeline = redis::pipe();
    for tag in &others {
        pipeline.cmd("EXISTS").arg(alive_key(tag));
    }
    let Some(alive) = asked::<Vec<bool>>(&mut connection, &pipeline).await else { return true };
    for (tag, _) in others.into_iter().zip(alive).filter(|(_, alive)| !alive) {
        let mut accounts = Vec::new();
        if let Some(removed) = sweep_with(&mut connection, tag, &own, &mut accounts).await {
            tracing::warn!(
                process = %tag, registrations = removed,
                "a process which held clients of web socket events went without a word : what it left in Redis is taken out"
            );
        }
        // The accounts whose local clients went with it : their other local clients and their tabs are told.
        accounts.sort_unstable();
        accounts.dedup();
        for account in &accounts {
            super::local_client::presence_changed(app, account);
        }
    }
    true
}

/// This process was taken for gone, and is not : once who took its registrations out is done, they are written
/// again, so that its clients are found by the APIs which are called.
async fn written_again(app: &Arc<App>, connection: &mut ConnectionManager, own: &str) {
    tracing::warn!(
        "this process was taken for gone by another one (it did not reach Redis for {ALIVE_SECONDS} seconds) : the \
         registrations of its clients of web socket events are written again"
    );
    let started = tokio::time::Instant::now();
    while started.elapsed() < SWEPT_PATIENCE {
        let mut pipeline = redis::pipe();
        pipeline.cmd("EXISTS").arg(sweep_key(own));
        if !asked::<(bool,)>(connection, &pipeline).await.is_some_and(|(sweeping,)| sweeping) {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    super::server::keep_all(app).await;
}

/// Takes out of Redis what the process of `tag` left : the keys of the registrations of its clients, and their
/// places in the sets. One process does it at a time, and stops when the process of the tag says that it is alive
/// after all. Gives how many registrations were taken out ; `None` when another process does it, or Redis did not
/// answer.
#[cfg(test)]
pub(crate) async fn sweep(connection: &mut ConnectionManager, tag: &str, own: &str) -> Option<usize> {
    sweep_with(connection, tag, own, &mut Vec::new()).await
}

/// [`sweep`], which adds to `accounts` the accounts whose local clients it took out.
async fn sweep_with(
    connection: &mut ConnectionManager,
    tag: &str,
    own: &str,
    accounts: &mut Vec<String>,
) -> Option<usize> {
    // What is no tag names no process : it is taken out of the set, and no key is looked for with it.
    if tag.len() != 10 || !tag.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        let mut pipeline = redis::pipe();
        pipeline.cmd("SREM").arg(PROCESSES).arg(tag).ignore();
        asked::<()>(connection, &pipeline).await;
        return None;
    }
    let mut pipeline = redis::pipe();
    pipeline.cmd("SET").arg(sweep_key(tag)).arg(own).arg("NX").arg("EX").arg(SWEEP_SECONDS);
    let (taken,) = asked::<(Option<String>,)>(connection, &pipeline).await?;
    taken?;
    let mut removed = 0;
    let mut gone = true;
    // The keys of its clients : every one of them has the tag in it, where the id of a client has it.
    let pattern = format!("{CLIENTS}:*????????{tag}??????*");
    let mut cursor = 0_u64;
    loop {
        let mut pipeline = redis::pipe();
        pipeline.cmd("EXISTS").arg(alive_key(tag));
        pipeline.cmd("EXPIRE").arg(sweep_key(tag)).arg(SWEEP_SECONDS).ignore();
        pipeline.cmd("SCAN").arg(cursor).arg("MATCH").arg(&pattern).arg("COUNT").arg(AT_ONCE);
        let Some((alive, (next, keys))) = asked::<(bool, (u64, Vec<String>))>(connection, &pipeline).await else {
            gone = false;
            break;
        };
        // It is alive after all : it writes again what was taken out, and keeps the rest.
        if alive {
            gone = false;
            break;
        }
        let mut pipeline = redis::pipe();
        let mut found = 0;
        for key in &keys {
            let Some((list, member)) = listed_of(key, tag) else { continue };
            pipeline.cmd("DEL").arg(key).ignore();
            pipeline.cmd("SREM").arg(list).arg(member).ignore();
            found += 1;
            if let Some(account) = super::local_client::account_of_key(key) {
                accounts.push(account.to_owned());
            }
        }
        if found > 0 {
            if asked::<()>(connection, &pipeline).await.is_none() {
                gone = false;
                break;
            }
            removed += found;
        }
        cursor = next;
        if cursor == 0 {
            break;
        }
    }
    let mut pipeline = redis::pipe();
    if gone {
        pipeline.cmd("SREM").arg(PROCESSES).arg(tag).ignore();
    }
    pipeline.cmd("DEL").arg(sweep_key(tag)).ignore();
    asked::<()>(connection, &pipeline).await;
    Some(removed)
}

/// This process stops, and took the registrations of its clients out of Redis itself : it is no process which
/// holds clients any more, and nobody has to look for what it left.
pub(crate) async fn left(app: &App) {
    let Some(mut connection) = app.events.connection().await else { return };
    let own = written(app.ws_clients.tag());
    let mut pipeline = redis::pipe();
    pipeline.cmd("SREM").arg(PROCESSES).arg(&own).ignore().cmd("DEL").arg(alive_key(&own)).ignore();
    asked::<()>(&mut connection, &pipeline).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_of_a_process_are_told_by_the_ids_of_its_clients() {
        let tag = "a1b2c3d4e5";
        let client = "66f0a1b2a1b2c3d4e5000007";
        let registration = "66f0a1b3ffffffffff00002a";
        assert!(is_client_of(client, tag));
        // The id of a client of another process, an id which is too short, what is no id.
        assert!(!is_client_of("66f0a1b2a1b2c3d4e6000007", tag));
        assert!(!is_client_of("66f0a1b2a1b2c3d4e500000", tag));
        assert!(!is_client_of("66f0a1b2a1b2c3d4e500000g", tag));
        assert!(!is_client_of("", tag));

        // A registration for an event : it is listed by its client and its own id, in the set of its condition.
        let prefix = "AM:important:ws:cli:608ea15e890e0c4d20101a4d:custom-ws-event:orders:1f:2e";
        assert_eq!(
            listed_of(&format!("{prefix}:{client}:{registration}"), tag),
            Some((
                "AM:important:ws:idx:608ea15e890e0c4d20101a4d:custom-ws-event:orders:1f:2e".to_owned(),
                format!("{client}:{registration}")
            ))
        );
        // A tab of the admin panel : by its client, in the set of its account.
        let tabs = "AM:important:ws:cli:608ea15e890e0c4d20101a4d:ws-browser-client-sync";
        assert_eq!(
            listed_of(&format!("{tabs}:{client}"), tag),
            Some(("AM:important:ws:idx:608ea15e890e0c4d20101a4d:ws-browser-client-sync".to_owned(), client.to_owned()))
        );
        // The same keys are none of another process : not even of the one the id of the registration would name,
        // were it the id of a client.
        assert_eq!(listed_of(&format!("{prefix}:{client}:{registration}"), "0000000000"), None);
        assert_eq!(listed_of(&format!("{prefix}:{client}:{registration}"), "ffffffffff"), None);
        assert_eq!(listed_of(&format!("{tabs}:{client}"), "0000000000"), None);
        // A local client : by its client, in the set of its account.
        let local = "AM:important:ws:cli:608ea15e890e0c4d20101a4d:ws-local-client-sync";
        assert_eq!(
            listed_of(&format!("{local}:{client}"), tag),
            Some(("AM:important:ws:idx:608ea15e890e0c4d20101a4d:ws-local-client-sync".to_owned(), client.to_owned()))
        );
        assert_eq!(listed_of(&format!("{local}:{client}"), "0000000000"), None);
        // What only looks like one : the tag elsewhere in the key, a key which is no key of a client, the key of the
        // local client of an account of before (it names no client).
        assert_eq!(listed_of(&format!("{prefix}:a1b2c3d4e5:{registration}"), tag), None);
        assert_eq!(listed_of(&format!("AM:important:ws:con:u:custom-ws-event:orders:{client}"), tag), None);
        assert_eq!(listed_of(&format!("AM:important:ws:idx:u:custom-ws-event:orders:{client}"), tag), None);
        assert_eq!(listed_of(local, tag), None);
        assert_eq!(listed_of(client, tag), None);
        assert_eq!(listed_of("", tag), None);
        // What is listed is found again by who registers and who forgets ([`registry::Entry`]).
        let entry = registry::Entry::listed_under(prefix, &format!("{client}:{registration}"), "{}".to_owned());
        assert_eq!(listed_of(&entry.key, tag), entry.listed);
    }

    #[test]
    fn a_process_is_named_by_ten_digits() {
        assert_eq!(written([0xa1, 0xb2, 0xc3, 0xd4, 0xe5]), "a1b2c3d4e5");
        assert_eq!(written([0, 0, 0, 0, 7]), "0000000007");
        assert_eq!(alive_key("a1b2c3d4e5"), "AM:important:ws:srv:a1b2c3d4e5");
        // A process is taken for gone after several looks without its word, not after one.
        assert!(ALIVE_SECONDS >= LOOK.as_secs() * 4);
        assert!(SWEEP_SECONDS > PATIENCE.as_secs());
    }
}
