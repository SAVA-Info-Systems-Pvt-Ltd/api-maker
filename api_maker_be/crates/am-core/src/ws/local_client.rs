//! What the local clients of an account ask on their sockets (`LC_DATA_REQ_RES`,
//! `LocalClientWebSocketUtils.handleReceivedEvent`), and who they are.
//!
//! A local client asks for every file of its account (the git integration writes them), sends the folders of the
//! items it changed or deleted on its disk (saved into the account), runs the test cases of its account
//! (`npm run test`) and cancels such a run.
//!
//! An account has as many local clients as developers sync it with its sync token. What one of them saves goes to
//! the others as the server writes it, with who it came from ([`crate::git::files::relay_to_local_clients`]). Each
//! says who it is when it registers (the name it was given, its machine, its user, its folder) : the tabs of the
//! admin panel of the account and its other local clients are told who is connected whenever one comes or goes
//! ([`presence_changed`]).

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use bson::{Bson, Document, doc};
use parking_lot::Mutex;

use am_value::js::value::to_text;

use super::keys::{self, CLIENTS};
use super::registry::{self, LOCAL_CLIENTS};
use super::server::Client;
use crate::app::App;

/// What a local client may say of itself when it registers (`localClient` of its event), and the longest text of
/// each : the name it was given, its machine, the user of its system, its folder, the system, `sync` or `test`
/// (`npm run test`), the version of its protocol.
const SAID: [(&str, usize); 7] =
    [("name", 64), ("host", 64), ("user", 64), ("folder", 128), ("platform", 16), ("mode", 8), ("version", 16)];

/// How long the tabs and the local clients of an account wait before they are told who is connected : the local
/// clients of a server which restarts all come back within the same moment, and are one message.
const PRESENCE_QUIET: Duration = Duration::from_millis(300);

/// The changes of who is connected waiting for quiet, by account : each new one starts the wait again.
static PRESENCE: LazyLock<Mutex<HashMap<String, u64>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// What a local client asked, and what it is answered. `Err` is a message which failed : the client is told
/// `Please provide JSON object.`, as the Node.js backend tells it of any error.
#[am_boxed::boxed]
pub(crate) async fn received(app: &Arc<App>, client: &Arc<Client>, received: &Document) -> Result<(), ()> {
    let asked = received.get_document("localClientWSReqRes").cloned().unwrap_or_default();
    match asked.get_str("eventType").unwrap_or_default() {
        "LC_SEND_ALL_DATA" => send_all_data(app, client).await?,
        "LC_FOLDER_CHANGED_ON_LOCAL_SYSTEM" => {
            let user = account_of(app, client).await?;
            let mut applied = crate::git::local::save_folders(app, &user, &asked).await;
            let saved = std::mem::take(&mut applied.saved);
            let origin = origin_of(client);
            tell(app, client, &user, applied).await;
            // The tabs of the panel of the account get the folders as they were sent.
            let folders = asked.get_document("folderChangedOnLocalSystem").cloned().unwrap_or_default();
            let user_id = user.get("_id").map(|id| to_text(&crate::git::write::lean(id.clone()))).unwrap_or_default();
            crate::git::files::notify_browsers(app, &user_id, folders, None, Some(origin.clone())).await;
            // The other local clients of the account get what was saved, as the server writes it.
            let (app, guid) = (Arc::clone(app), client.guid());
            tokio::spawn(async move {
                crate::git::files::relay_to_local_clients(&app, &user, &saved, origin, &guid).await;
            });
        }
        "LC_FOLDERS_DELETED_ON_LOCAL_SYSTEM" => {
            let user = account_of(app, client).await?;
            let applied = crate::git::local::delete_folders(app, &user, &asked).await;
            tell(app, client, &user, applied).await;
        }
        "LC_RUN_TEST_CASES" => run_test_cases(app, client, &asked).await,
        "LC_CANCEL_TEST_RUN" => {
            let user = client.user().and_then(|user| user.get("_id")).map(to_text).unwrap_or_default();
            crate::test_cases::cancel(app, asked.get_str("runId").unwrap_or_default(), &user).await;
        }
        _ => {}
    }
    Ok(())
}

/// `LC_SEND_ALL_DATA` : every file of the account (`getAllDataForLocalClient`).
async fn send_all_data(app: &Arc<App>, client: &Arc<Client>) -> Result<(), ()> {
    let Some(user) = client.user().cloned() else { return Err(()) };
    let admin = match crate::sites::hooks::local_client::admin_of(app, &user).await {
        Ok(Some(admin)) => admin,
        Ok(None) => return Err(()),
        Err(error) => {
            tracing::info!("the files of an account were not sent : {}", crate::system::indexes::said(&error));
            return Err(());
        }
    };
    match crate::git::local_client_data(app, &user, &admin).await {
        Ok(data) => {
            client.send_document(&crate::git::files::all_data_message(data, None));
            Ok(())
        }
        Err(error) => {
            tracing::info!("the files of an account were not sent : {}", crate::system::indexes::said(&error));
            Err(())
        }
    }
}

/// The account of the local client, which has to have its administrator (`getAdminUserOfUser` throws first).
async fn account_of(app: &Arc<App>, client: &Arc<Client>) -> Result<Arc<Document>, ()> {
    let Some(user) = client.user().cloned() else { return Err(()) };
    match crate::sites::hooks::local_client::admin_of(app, &user).await {
        Ok(_) => Ok(user),
        Err(_) => Err(()),
    }
}

/// What became of a change of the local client : the message to it, the files made from what was saved for every
/// local client of the account, everything again when an item was renamed or could not be applied.
async fn tell(app: &Arc<App>, client: &Arc<Client>, user: &Arc<Document>, applied: crate::git::local::Applied) {
    if let Some(message) = &applied.message {
        client.send_document(message);
    }
    let user_id = user.get("_id").map(|id| to_text(&crate::git::write::lean(id.clone()))).unwrap_or_default();
    for message in &applied.published {
        crate::git::files::publish_to_local_clients(app, &user_id, message, None).await;
    }
    if applied.everything {
        let app = Arc::clone(app);
        let user = Arc::clone(user);
        let origin = origin_of(client);
        tokio::spawn(async move {
            let admin = Arc::clone(&user);
            crate::git::files::send_everything_to_listeners(&app, &user, &admin, origin).await;
        });
    }
}

/// `npm run test` : every step goes back on the socket (the browser tabs of the account are told them too), then
/// the result (`runTestCasesForLocalClient`). The run stops when the socket goes.
async fn run_test_cases(app: &Arc<App>, client: &Arc<Client>, asked: &Document) {
    let Some(user) = client.user().cloned() else { return };
    let mut given = asked.get_document("testRunOptions").cloned().unwrap_or_default();
    given.insert("source", "LOCAL_CLIENT");
    let mut options = crate::test_cases::Options::of(Some(&given));
    // The run is known by its id from the start : the socket which goes cancels it.
    let run_id = options.run_id.clone().unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    options.run_id = Some(run_id.clone());
    client.started_run(&run_id);
    let send = |event: &str, data: Bson, errors: Option<Vec<Bson>>| {
        let mut message = doc! { "type": "LC_DATA_REQ_RES" };
        if let Some(errors) = errors.filter(|errors| !errors.is_empty()) {
            message.insert("errors", errors);
        }
        message.insert("response", doc! { "eventType": event, "eventData": data });
        client.send_document(&message);
    };
    let watcher = |progress: Document| send("LC_TEST_RUN_PROGRESS", Bson::Document(progress), None);
    let ran = crate::test_cases::run_watched(app, &user, options, Some(&watcher)).await;
    client.ended_run(&run_id);
    match ran {
        Ok(result) => send("LC_TEST_RUN_FINISHED", Bson::Document(result), None),
        Err(thrown) => {
            let message = crate::system::indexes::said(&thrown);
            let given_id = given.get("runId").cloned().unwrap_or(Bson::Undefined);
            send(
                "LC_TEST_RUN_FINISHED",
                Bson::Document(doc! { "runId": given_id }),
                Some(vec![Bson::Document(doc! { "message": message })]),
            );
        }
    }
}

// ───────────────────────────────── who is connected ─────────────────────────────────

/// What is kept of a local client with its registration (`localClient`) : what it said of itself, each text without
/// its control characters and cut to its length, then what the server knows of it : its id, the address it came
/// from, whether it came inside the encrypted channel and proved its sync token without sending it, since when.
/// `localClient.js` of before says nothing of itself : it is its id, its address and its time.
pub(crate) fn presence_of(client: &Client, said: Option<&Bson>) -> Document {
    let said = said.and_then(Bson::as_document);
    let mut presence = doc! { "id": client.guid() };
    for (name, most) in SAID {
        let text = said.and_then(|said| said.get_str(name).ok()).map(|text| cleaned(text, most));
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            presence.insert(name, text);
        }
    }
    presence.insert("address", client.address().unwrap_or_default());
    presence.insert("encrypted", client.encrypted());
    presence.insert("since", crate::instance::now_millis());
    presence
}

/// A text a client said of itself : no control characters, `most` characters at the most, no blanks around.
fn cleaned(text: &str, most: usize) -> String {
    let kept: String = text.chars().filter(|character| !character.is_control()).take(most).collect();
    kept.trim().to_owned()
}

/// Who made a change the other local clients are told of : this local client, as it said who it is (its address is
/// for the admin panel only).
pub(crate) fn origin_of(client: &Client) -> Document {
    let mut origin = crate::git::files::origin("local-client");
    origin.insert("id", client.guid());
    if let Some(presence) = client.presence() {
        for key in ["name", "host", "user", "folder"] {
            if let Some(value) = presence.get(key) {
                origin.insert(key, value.clone());
            }
        }
    }
    origin
}

/// The local clients of an account which are connected, on any server, the first which came first : what each said
/// of itself ([`presence_of`]).
pub(crate) async fn connected(app: &App, user_id: &str) -> Vec<Document> {
    listed(registry::local_clients_of(app, user_id).await)
}

/// The local clients of the registrations Redis keeps (`(key, what is kept under it)`), the first which came first.
fn listed(found: Vec<(String, String)>) -> Vec<Document> {
    let mut clients: Vec<Document> = found
        .into_iter()
        .map(|(key, value)| {
            let kept = match am_value::json::parse(&value) {
                Ok(Bson::Document(kept)) => kept.get_document("localClient").ok().cloned(),
                _ => None,
            };
            kept.unwrap_or_else(|| doc! { "id": key.rsplit(':').next().unwrap_or_default() })
        })
        .collect();
    let since = |client: &Document| match client.get("since") {
        Some(Bson::Int64(since)) => *since,
        Some(Bson::Int32(since)) => i64::from(*since),
        Some(Bson::Double(since)) => {
            #[expect(clippy::cast_possible_truncation, reason = "a time in milliseconds")]
            let since = *since as i64;
            since
        }
        _ => i64::MAX,
    };
    clients.sort_by(|a, b| {
        since(a).cmp(&since(b)).then_with(|| {
            to_text(&a.get("id").cloned().unwrap_or(Bson::Null))
                .cmp(&to_text(&b.get("id").cloned().unwrap_or(Bson::Null)))
        })
    });
    clients
}

/// What the local clients of an account are told of who syncs it (`LC_LOCAL_CLIENTS`) : the addresses are for the
/// admin panel only.
fn for_local_clients(clients: &[Document]) -> Document {
    let shown: Vec<Bson> = clients
        .iter()
        .map(|client| {
            let mut client = client.clone();
            client.remove("address");
            Bson::Document(client)
        })
        .collect();
    doc! { "type": "LC_DATA_REQ_RES", "response": { "eventType": "LC_LOCAL_CLIENTS", "eventData": { "clients": shown } } }
}

/// What the tabs of the admin panel of an account are told of who syncs it (`BROWSER_LOCAL_CLIENTS`).
fn for_tabs(clients: &[Document]) -> Document {
    let clients: Vec<Bson> = clients.iter().cloned().map(Bson::Document).collect();
    doc! {
        "type": "BROWSER_DATA_REQ_RES",
        "response": { "eventType": "BROWSER_LOCAL_CLIENTS", "eventData": { "clients": clients } },
    }
}

/// Who syncs an account changed (a local client came, or went) : its local clients and the tabs of its admin panel
/// are told, a moment after the last change.
pub(crate) fn presence_changed(app: &Arc<App>, user_id: &str) {
    if user_id.is_empty() {
        return;
    }
    let turn = {
        let mut waiting = PRESENCE.lock();
        let turn = waiting.get(user_id).map_or(1, |turn| turn + 1);
        waiting.insert(user_id.to_owned(), turn);
        turn
    };
    let (app, user_id) = (Arc::clone(app), user_id.to_owned());
    tokio::spawn(async move {
        tokio::time::sleep(PRESENCE_QUIET).await;
        {
            let mut waiting = PRESENCE.lock();
            if waiting.get(&user_id) != Some(&turn) {
                return;
            }
            waiting.remove(&user_id);
        }
        tell_presence(&app, &user_id).await;
    });
}

/// Tells the local clients of an account and the tabs of its admin panel who syncs the account now.
pub(crate) async fn tell_presence(app: &App, user_id: &str) {
    let found = registry::local_clients_of(app, user_id).await;
    let channels: Vec<String> = found.iter().map(|(key, _)| key.clone()).collect();
    let clients = listed(found);
    let tabs = registry::tabs_of(app, user_id).await;
    let mut messages: Vec<(String, String)> = Vec::with_capacity(channels.len() + tabs.len());
    if !channels.is_empty() {
        let text = keys::js_json(&Bson::Document(for_local_clients(&clients)));
        messages.extend(channels.into_iter().map(|channel| (channel, text.clone())));
    }
    if !tabs.is_empty() {
        let text = keys::js_json(&Bson::Document(for_tabs(&clients)));
        messages.extend(tabs.into_iter().map(|tab| (tab, text.clone())));
    }
    registry::publish(app, &messages).await;
}

/// A tab of the admin panel which registered is told at once who syncs its account.
pub(crate) async fn show_to_tab(app: &App, client: &Client, user_id: &str) {
    let clients = connected(app, user_id).await;
    client.send_document(&for_tabs(&clients));
}

/// The account of the key of a local client (`AM:important:ws:cli:<account>:ws-local-client-sync:<client>`).
pub(crate) fn account_of_key(key: &str) -> Option<&str> {
    let rest = key.strip_prefix(CLIENTS)?.strip_prefix(':')?;
    let (account, rest) = rest.split_once(':')?;
    let (part, client) = rest.split_once(':')?;
    (part == LOCAL_CLIENTS && !account.is_empty() && !client.is_empty() && !client.contains(':')).then_some(account)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_of_a_local_client_names_its_account() {
        let key = format!("{}:66f0a1b2a1b2c3d4e5000007", registry::local_clients_prefix("608ea15e890e0c4d20101a4d"));
        assert_eq!(account_of_key(&key), Some("608ea15e890e0c4d20101a4d"));
        // The keys of the tabs, of events, of the local client of before (no client), and what is no key.
        for other in [
            "AM:important:ws:cli:608ea15e890e0c4d20101a4d:ws-browser-client-sync:66f0a1b2a1b2c3d4e5000007",
            "AM:important:ws:cli:608ea15e890e0c4d20101a4d:custom-ws-event:orders:1:2:g:e",
            "AM:important:ws:cli:608ea15e890e0c4d20101a4d:ws-local-client-sync",
            "AM:important:ws:idx:608ea15e890e0c4d20101a4d:ws-local-client-sync",
            "",
        ] {
            assert_eq!(account_of_key(other), None, "{other}");
        }
    }

    #[test]
    fn what_a_local_client_says_of_itself_is_cut_and_cleaned() {
        assert_eq!(cleaned("  mayur\u{0}\u{1b}[31m  ", 64), "mayur[31m");
        assert_eq!(cleaned(&"x".repeat(100), 64).len(), 64);
        assert_eq!(cleaned("\n\t", 8), "");
        assert_eq!(cleaned("Zoë", 2), "Zo");
    }

    #[test]
    fn the_local_clients_are_listed_the_first_which_came_first_and_their_addresses_go_to_the_panel_only() {
        let kept = |id: &str, since: i64, host: &str| {
            keys::js_json(&Bson::Document(doc! {
                "condition": {}, "wsClientId": id,
                "localClient": { "id": id, "host": host, "since": since, "address": "203.0.113.5", "encrypted": true },
            }))
        };
        let found = vec![
            ("AM:important:ws:cli:u:ws-local-client-sync:b".to_owned(), kept("b", 20, "second")),
            ("AM:important:ws:cli:u:ws-local-client-sync:a".to_owned(), kept("a", 10, "first")),
            // A local client of before : nothing said, its id from its key, listed last.
            ("AM:important:ws:cli:u:ws-local-client-sync:c".to_owned(), r#"{"condition":{}}"#.to_owned()),
        ];
        let clients = listed(found);
        let hosts: Vec<&str> = clients.iter().map(|client| client.get_str("host").unwrap_or("-")).collect();
        assert_eq!(hosts, ["first", "second", "-"]);
        assert_eq!(clients[2], doc! { "id": "c" });
        let local = for_local_clients(&clients);
        let shown = keys::js_json(&Bson::Document(local));
        assert!(shown.contains("LC_LOCAL_CLIENTS") && !shown.contains("203.0.113.5"), "{shown}");
        let tabs = keys::js_json(&Bson::Document(for_tabs(&clients)));
        assert!(tabs.contains("BROWSER_LOCAL_CLIENTS") && tabs.contains("203.0.113.5"), "{tabs}");
    }
}
