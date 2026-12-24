//! The changes of the folders of the local clients, taken together and applied one batch after the other.
//!
//! What the local clients of an account send waits here until nothing new came for a moment ([`QUIET`]) ; then all of it
//! is applied as one batch ([`crate::git::batch`]). The batches of an account come one after the other, each account has
//! its own. The changes of a local client count in the order it sent them : its next message is read once its change
//! waits here ([`super::server::received`]).

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use bson::{Bson, Document};
use parking_lot::Mutex;
use tokio::sync::watch;

use am_value::js::value::to_text;

use super::server::Client;
use crate::app::App;
use crate::git::batch::{self, Change, Left};

/// How long nothing new has to come before the changes which wait are applied : a checkout, a "replace in all files", a
/// folder which was renamed are one batch.
const QUIET: Duration = Duration::from_millis(200);

/// How long the first change of a batch waits for others at the most.
const AT_THE_MOST: Duration = Duration::from_secs(2);

/// How many changes of an account wait at the most : a local client which sends more waits, and what it sends next stays
/// in its socket.
const MOST_WAITING: usize = 2000;

/// How many bytes the changes of an account which wait have at the most ([`MOST_WAITING`]).
const MOST_BYTES: usize = 64 * 1024 * 1024;

/// How long what needs the changes which wait to be applied (the files of the account, its test cases) waits for them.
const SETTLED_WITHIN: Duration = Duration::from_secs(30);

/// What a local client is told of its changes when the work on them ended by itself.
const FAILED: &str = "The server failed while it saved this. It is sent again with the next full sync.";

/// The account of the changes, of which application of this process.
type Key = (usize, String);

/// A change which waits, and the local client which sent it.
struct Waiting {
    client: Arc<Client>,
    change: Change,
}

/// The changes of an account.
struct Account {
    waiting: Vec<Waiting>,
    size: usize,
    /// When the first and the last one which wait came.
    first: Instant,
    last: Instant,
    /// Whether a batch is being applied.
    at_work: bool,
    /// Told whenever something of the above became another one.
    changed: watch::Sender<u64>,
}

impl Account {
    fn new() -> Self {
        let now = Instant::now();
        let changed = watch::Sender::new(0);
        Self { waiting: Vec::new(), size: 0, first: now, last: now, at_work: false, changed }
    }

    fn tell(&self) {
        self.changed.send_modify(|count| *count = count.wrapping_add(1));
    }

    fn has_room(&self) -> bool {
        self.waiting.len() <= MOST_WAITING && self.size <= MOST_BYTES
    }
}

/// The accounts whose changes wait, or are being applied.
static ACCOUNTS: LazyLock<Mutex<HashMap<Key, Account>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// The id of an account, as a text.
fn id_of(user: &Document) -> String {
    user.get("_id").map(|id| to_text(&crate::git::write::lean(id.clone()))).unwrap_or_default()
}

fn key_of(app: &Arc<App>, account: &str) -> Key {
    (Arc::as_ptr(app).addr(), account.to_owned())
}

/// About how many bytes a change has : its files.
fn size_of(asked: &Document) -> usize {
    let files = asked.get_document("folderChangedOnLocalSystem").into_iter().flatten();
    files
        .map(|(path, file)| {
            let content = match file {
                Bson::Document(file) => file.get_str("content").map_or(0, str::len),
                Bson::String(text) => text.len(),
                _ => 0,
            };
            path.len() + content
        })
        .sum()
}

/// A change of a local client waits for its batch. Comes back once it waits, or, when too many of them do
/// ([`MOST_WAITING`]), once there is room again.
pub(super) async fn take(app: &Arc<App>, client: &Arc<Client>, user: Arc<Document>, asked: Document, deletes: bool) {
    let key = key_of(app, &id_of(&user));
    let size = size_of(&asked);
    let waiting = Waiting { client: Arc::clone(client), change: Change { who: client.guid(), user, asked, deletes } };
    {
        let mut accounts = ACCOUNTS.lock();
        let is_new = !accounts.contains_key(&key);
        let account = accounts.entry(key.clone()).or_insert_with(Account::new);
        account.last = Instant::now();
        if account.waiting.is_empty() {
            account.first = account.last;
        }
        account.size += size;
        account.waiting.push(waiting);
        account.tell();
        if is_new {
            tokio::spawn(work(Arc::clone(app), key.clone()));
        }
    }
    wait_until(&key, Account::has_room).await;
}

/// Waits until the account is as `is` says, or has no changes any more.
async fn wait_until(key: &Key, is: impl Fn(&Account) -> bool) {
    loop {
        let mut changed = {
            let accounts = ACCOUNTS.lock();
            let Some(account) = accounts.get(key) else { return };
            if is(account) {
                return;
            }
            account.changed.subscribe()
        };
        // An account whose changes are all applied goes, and who waits for it is told by that.
        if changed.changed().await.is_err() {
            return;
        }
    }
}

/// Waits until the changes which came of an account are applied : its files, and its test cases, are the ones its local
/// clients sent then. Not longer than [`SETTLED_WITHIN`].
pub(super) async fn settled(app: &Arc<App>, account: &str) {
    let key = key_of(app, account);
    let settled = wait_until(&key, |account| account.waiting.is_empty() && !account.at_work);
    let _ = tokio::time::timeout(SETTLED_WITHIN, settled).await;
}

/// What the work on an account does next.
enum Next {
    Batch(Vec<Waiting>),
    /// Wait until this moment, or until something changed when the receiver is given.
    Wait(Instant, Option<watch::Receiver<u64>>),
    Over,
}

fn next(key: &Key, left: &mut Left) -> Next {
    let mut accounts = ACCOUNTS.lock();
    let Some(account) = accounts.get_mut(key) else { return Next::Over };
    account.at_work = false;
    if account.waiting.is_empty() {
        account.tell();
        return match left.until() {
            Some(until) => Next::Wait(until, Some(account.changed.subscribe())),
            None => {
                accounts.remove(key);
                Next::Over
            }
        };
    }
    let ready = (account.last + QUIET).min(account.first + AT_THE_MOST);
    if Instant::now() < ready {
        return Next::Wait(ready, None);
    }
    account.at_work = true;
    account.size = 0;
    let batch = std::mem::take(&mut account.waiting);
    account.tell();
    Next::Batch(batch)
}

/// The batches of an account, one after the other, until nothing of it waits.
async fn work(app: Arc<App>, key: Key) {
    let mut left = Left::default();
    loop {
        match next(&key, &mut left) {
            Next::Over => return,
            Next::Wait(until, None) => tokio::time::sleep_until(until.into()).await,
            Next::Wait(until, Some(mut changed)) => {
                let _ = tokio::time::timeout_at(until.into(), changed.changed()).await;
            }
            Next::Batch(batch) => {
                let asked: Vec<(Arc<Client>, Option<Document>)> = batch
                    .iter()
                    .map(|waiting| (Arc::clone(&waiting.client), batch::failure(&waiting.change, FAILED)))
                    .collect();
                // On a task of its own : were it to end by a panic, the next batches go on.
                left = match tokio::spawn(apply(Arc::clone(&app), batch, std::mem::take(&mut left))).await {
                    Ok(left) => left,
                    Err(error) => {
                        tracing::error!("the changes of local clients were not saved : {error}");
                        for (client, answer) in asked {
                            if let Some(answer) = answer {
                                client.send_document(&answer);
                            }
                        }
                        Left::default()
                    }
                };
            }
        }
    }
}

/// A batch applied, and everybody told : each change is answered, the other local clients of the account and the tabs of
/// its panel get what was saved.
async fn apply(app: Arc<App>, batch: Vec<Waiting>, mut left: Left) -> Left {
    let mut clients = Vec::with_capacity(batch.len());
    let mut changes = Vec::with_capacity(batch.len());
    for Waiting { client, change } in batch {
        clients.push(client);
        changes.push(change);
    }
    let done = crate::boxed(batch::apply(&app, changes, &mut left)).await;
    for (client, answer) in clients.iter().zip(done.answers) {
        if let Some(answer) = answer {
            client.send_document(&answer);
        }
    }
    for of in done.clients {
        let Some(client) = clients.iter().find(|client| client.guid() == of.who) else { continue };
        let origin = super::local_client::origin_of(client);
        let user_id = id_of(&of.user);
        for message in &of.published {
            crate::git::files::publish_to_local_clients(&app, &user_id, message, None).await;
        }
        if of.everything {
            let (app, user, origin) = (Arc::clone(&app), Arc::clone(&of.user), origin.clone());
            tokio::spawn(async move {
                let admin = Arc::clone(&user);
                crate::git::files::send_everything_to_listeners(&app, &user, &admin, origin).await;
            });
        }
        // The tabs of the panel of the account get the folders as they were sent.
        for folders in of.sent {
            crate::git::files::notify_browsers(&app, &user_id, folders, None, Some(origin.clone())).await;
        }
        // The other local clients of the account get what was saved, as the server writes it.
        crate::git::files::relay_to_local_clients(&app, &of.user, &of.saved, origin, &of.who).await;
        crate::security::auto_scan::after_a_save(&app, &of.user);
    }
    left
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_as_big_as_its_files() {
        let asked = bson::doc! {
            "category": "groups",
            "folderChangedOnLocalSystem": { "/a": { "encoding": "base64", "content": "12345" }, "/bc": "123", "/d": 1 },
        };
        assert_eq!(size_of(&asked), 2 + 5 + 3 + 3 + 2);
        assert_eq!(size_of(&Document::new()), 0);
    }

    #[test]
    fn an_account_has_room_until_too_many_changes_wait() {
        let mut account = Account::new();
        assert!(account.has_room());
        account.size = MOST_BYTES + 1;
        assert!(!account.has_room());
    }
}
