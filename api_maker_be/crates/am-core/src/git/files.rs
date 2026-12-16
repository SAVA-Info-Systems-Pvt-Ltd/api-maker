//! What the local clients and the tabs of the admin panel of an account are sent when its items change
//! (`LocalClientWebSocketUtils.dataModifiedPostHook`, `sendLatestDatabaseDataToLocalClient`).
//!
//! An account has as many local clients as developers sync it with its sync token, each on a channel of its own
//! ([`crate::ws::registry::local_clients_of`]) : what changes is published to each of them. Every message says who
//! made the change (`origin`, [`origin`]), which a local client prints. The files of the items a message carries are
//! their folders whole (`exact`) : a file one of those folders has no more is one the local client takes away.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use bson::{Bson, Document, doc};
use parking_lot::Mutex;

use am_value::js::value::{is_truthy, to_text};

use super::kinds::{REPO, SyncType};
use super::memfs::MemFs;
use super::write::{Writer, json_copy, lean_document};
use crate::app::App;
use crate::sites::models::Model;

/// The version of the two way merge of the local client this server takes part in (`MERGE_VERSION`).
pub const MERGE_VERSION: i32 = 1;

/// How long a burst of changes waits before the local client gets everything once (`debounce`).
const QUIET: Duration = Duration::from_millis(500);

/// The sends of everything waiting for quiet, by account : each new change starts the wait again, and the last one
/// says who made it.
///
/// The Node.js backend keeps one timer for every account together, so a change of one account cancels the send
/// to another one which changed within the half second; here each account waits for itself.
static WAITING: LazyLock<Mutex<HashMap<String, (u64, Document)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// Who made a change (`origin` of the messages) : `panel` (a person of the admin panel), `local-client` (another
/// local client of the account, [`crate::ws::local_client::origin_of`]), `git-pull`, `git-revert`, or `server`
/// (what API Maker writes itself : the security report, the declarations of the tables).
#[must_use]
pub fn origin(kind: &str) -> Document {
    doc! { "kind": kind }
}

/// A change of a person of the admin panel : the name of the person, else its email, when the token says them.
#[must_use]
pub fn origin_of_person(person: Option<&Document>) -> Document {
    let mut said = origin("panel");
    let named = person.and_then(|person| {
        ["name", "email"].iter().find_map(|key| person.get_str(key).ok().map(str::trim).filter(|text| !text.is_empty()))
    });
    if let Some(name) = named {
        said.insert("name", name.chars().take(80).collect::<String>());
    }
    said
}

/// The message which carries every file of an account (`getAllDataMessage`), the time of the server taken as it
/// leaves. A send which follows a change says who made it ; the answer to a local client which asked says nothing.
#[must_use]
pub fn all_data_message(data: Document, origin: Option<Document>) -> Document {
    let mut sync_meta = doc! { "serverTime": chrono::Utc::now().timestamp_millis(), "mergeVersion": MERGE_VERSION };
    if let Some(origin) = origin {
        sync_meta.insert("origin", origin);
    }
    doc! {
        "type": "LC_DATA_REQ_RES",
        "response": { "eventType": "LC_SEND_ALL_DATA", "eventData": data, "syncMeta": sync_meta },
    }
}

/// Sends the local clients of an account everything of the account, half a second after the last change
/// (`sendLatestDatabaseDataToLocalClient`) : `origin` made it. An account without a repository gets nothing.
pub async fn send_everything_to_listeners(
    app: &Arc<App>,
    user: &Arc<Document>,
    admin: &Arc<Document>,
    origin: Document,
) {
    let _ = admin;
    let Some(user_id) = user.get("_id").map(|id| to_text(&super::write::lean(id.clone()))) else { return };
    let turn = {
        let mut waiting = WAITING.lock();
        let turn = waiting.get(&user_id).map_or(1, |(turn, _)| turn + 1);
        waiting.insert(user_id.clone(), (turn, origin));
        turn
    };
    tokio::time::sleep(QUIET).await;
    let origin = {
        let mut waiting = WAITING.lock();
        if waiting.get(&user_id).map(|(waits, _)| *waits) != Some(turn) {
            return;
        }
        waiting.remove(&user_id).map(|(_, origin)| origin).unwrap_or_default()
    };
    send_everything_now(app, user, origin).await;
}

/// `sendLatestDatabaseDataToLocalClientInternal`
async fn send_everything_now(app: &Arc<App>, user: &Document, origin: Document) {
    if !user.get("gitUrlWithCredentials").is_some_and(is_truthy) {
        return;
    }
    let Some(user_id) = user.get("_id").map(|id| to_text(&super::write::lean(id.clone()))) else { return };
    // Every file of the account is read for the local clients which are there, not for nobody.
    let channels = crate::ws::registry::local_client_channels(app, &user_id, None).await;
    if channels.is_empty() {
        return;
    }
    let user = Arc::new(user.clone());
    let admin = match crate::sites::hooks::local_client::admin_of(app, &user).await {
        Ok(Some(admin)) => admin,
        Ok(None) => return,
        Err(error) => {
            tracing::warn!("the files of an account were not sent : {}", crate::system::indexes::said(&error));
            return;
        }
    };
    match super::local_client_data(app, &user, &admin).await {
        Ok(data) => publish_all(app, &channels, &all_data_message(data, Some(origin))).await,
        Err(error) => {
            tracing::warn!("the files of an account were not sent : {}", crate::system::indexes::said(&error));
        }
    }
}

/// Publishes a message for the local clients of an account, but the one of the client `skip` (who made the change).
pub async fn publish_to_local_clients(app: &App, user_id: &str, message: &Document, skip: Option<&str>) {
    let channels = crate::ws::registry::local_client_channels(app, user_id, skip).await;
    publish_all(app, &channels, message).await;
}

/// Publishes a message on channels of the events : its text is written once.
async fn publish_all(app: &App, channels: &[String], message: &Document) {
    if channels.is_empty() {
        return;
    }
    let Some(mut connection) = app.events.connection().await else { return };
    let text = am_value::json::document_to_string(message);
    for channel in channels {
        let _: redis::RedisResult<i64> =
            redis::cmd("PUBLISH").arg(channel).arg(&text).query_async(&mut connection).await;
    }
}

/// Publishes a message on a channel of the events.
async fn publish(app: &App, channel: &str, message: &Document) {
    publish_all(app, std::slice::from_ref(&channel.to_owned()), message).await;
}

/// The message of the files of saved items for the local clients (`LC_DATA_MODIFIED_IN_DATABASE`) : the folders of
/// the items whole (`exact`), and who saved them.
#[must_use]
pub fn data_modified_message(model_name: &str, method: &str, data: Document, origin: Document) -> Document {
    doc! {
        "type": "LC_DATA_REQ_RES",
        "response": {
            "eventType": "LC_DATA_MODIFIED_IN_DATABASE",
            "eventData": { "modelName": model_name, "method": method, "data": data, "origin": origin, "exact": true },
        },
    }
}

/// The files of a tree as the Node.js backend sends them (`serializeFolderWithBinary(fs, '/')`).
#[must_use]
pub fn serialized(fs: &MemFs) -> Document {
    let mut out = Document::new();
    for (path, content) in fs.walked() {
        out.insert(path.clone(), doc! { "encoding": "base64", "content": am_value::base64::encode(content) });
    }
    out
}

/// Sends the local clients and the tabs of the panel of an account the files of one item which was saved
/// (`dataModifiedPostHook`) : the item written alone into an empty tree, with what goes with it (the declarations
/// of the tables for a table, `tsconfig.json` for a utility class). Groups, API users, instances and log profiles
/// are written whole. The tab which saved it (`x-am-ws-client-id`) is not told. `origin` saved it.
#[expect(clippy::too_many_arguments, reason = "the item, who it is of, who saved it, and the tab not to tell")]
pub async fn send_item_to_listeners(
    app: &Arc<App>,
    model: Model,
    method: &str,
    user: &Arc<Document>,
    admin: &Arc<Document>,
    id: &Bson,
    skip_client: Option<&str>,
    origin: Document,
) {
    let user_id = user.get("_id").map(|id| to_text(&super::write::lean(id.clone()))).unwrap_or_default();
    let Some(data) = files_of_item(app, model, user, admin, id).await else { return };
    let message = data_modified_message(model.spec().collection, method, data.clone(), origin.clone());
    publish_to_local_clients(app, &user_id, &message, None).await;
    notify_browsers(app, &user_id, data, skip_client, Some(origin)).await;
}

/// The files of one item as the repository keeps them (with what goes with it, as [`send_item_to_listeners`] sends
/// them). `None` when it can not be written, which is logged.
pub async fn files_of_item(
    app: &Arc<App>,
    model: Model,
    user: &Arc<Document>,
    admin: &Arc<Document>,
    id: &Bson,
) -> Option<Document> {
    let mut writer = Writer {
        app,
        fs: MemFs::new(),
        status: HashMap::new(),
        user: lean_document(Document::clone(user)),
        admin: lean_document(Document::clone(admin)),
        old_admin_user: None,
    };
    writer.fs.mkdir_all(REPO);
    writer.old_admin_user = Some(Bson::Document(json_copy(&writer.admin)));
    let by_id = || doc! { "_id": super::write::lean(id.clone()) };
    let written = match model {
        Model::Users => writer.write_kind(SyncType::AdminUser, None).await,
        Model::Schemas => match writer.write_kind(SyncType::Schemas, Some(by_id())).await {
            Ok(()) => writer.write_db_interfaces().await,
            Err(error) => Err(error),
        },
        Model::UtilityClasses => match writer.write_kind(SyncType::UtilityClasses, Some(by_id())).await {
            Ok(()) => writer.write_ts_config().await,
            Err(error) => Err(error),
        },
        Model::Groups | Model::ApiUsers | Model::Instances | Model::LogProfiles => match super::kind_of(model) {
            Some(kind) => writer.write_kind(kind, None).await,
            None => Ok(()),
        },
        other => match super::kind_of(other) {
            Some(kind) => writer.write_kind(kind, Some(by_id())).await,
            None => Ok(()),
        },
    };
    if let Err(error) = written {
        tracing::warn!("the files of a saved item were not sent : {}", crate::system::indexes::said(&error));
        return None;
    }
    Some(serialized(&writer.fs))
}

/// Sends the other local clients of an account what one of them saved (`saved` : the items by their models and ids,
/// the websites without a model), as the server writes it : the files it sent are not passed on, the folders of
/// the items are written again from what was saved. The local client which sent them (`skip`) is not told.
pub async fn relay_to_local_clients(
    app: &Arc<App>,
    user: &Arc<Document>,
    saved: &[(Option<Model>, Bson)],
    origin: Document,
    skip: &str,
) {
    if saved.is_empty() {
        return;
    }
    let user_id = user.get("_id").map(|id| to_text(&super::write::lean(id.clone()))).unwrap_or_default();
    let channels = crate::ws::registry::local_client_channels(app, &user_id, Some(skip)).await;
    if channels.is_empty() {
        return;
    }
    let admin = match crate::sites::hooks::local_client::admin_of(app, user).await {
        Ok(Some(admin)) => admin,
        Ok(None) => Arc::clone(user),
        Err(error) => {
            tracing::warn!("the files of a saved item were not sent : {}", crate::system::indexes::said(&error));
            return;
        }
    };
    let mut data = Document::new();
    let mut model_name = None;
    for (model, id) in saved {
        let files = match model {
            Some(model) => {
                model_name.get_or_insert(model.spec().collection);
                files_of_item(app, *model, user, &admin, id).await
            }
            None => {
                model_name.get_or_insert(crate::ssr::store::FILES);
                let Bson::ObjectId(id) = id else { continue };
                match crate::ssr::git::website_files(app, user, *id).await {
                    Ok(files) => files,
                    Err(error) => {
                        tracing::warn!(
                            "the files of a website were not sent : {}",
                            crate::system::indexes::said(&error)
                        );
                        None
                    }
                }
            }
        };
        data.extend(files.unwrap_or_default());
    }
    if data.is_empty() {
        return;
    }
    let message = data_modified_message(model_name.unwrap_or_default(), "PUT", data, origin);
    publish_all(app, &channels, &message).await;
}

/// `publishToBrowserTabsOfUser` : an event for every tab of the panel of an account.
pub async fn publish_to_browser_tabs(app: &App, user_id: &str, event: &str, data: Bson) {
    let message = doc! { "type": "BROWSER_DATA_REQ_RES", "response": { "eventType": event, "eventData": data } };
    for key in crate::ws::registry::tabs_of(app, user_id).await {
        publish(app, &key, &message).await;
    }
}

/// An event for every tab one person has open on an account, on any server : what only that person is told. Its texts are
/// written once, the events in their order.
pub async fn publish_to_tabs_of_person(app: &App, user_id: &str, person: &str, event: &str, data: Vec<Bson>) {
    let tabs = crate::ws::registry::tabs_of_person(app, user_id, person).await;
    for data in data {
        let message = doc! { "type": "BROWSER_DATA_REQ_RES", "response": { "eventType": event, "eventData": data } };
        publish_all(app, &tabs, &message).await;
    }
}

/// `notifyBrowserOnDataChangeFromLocalClient` : every tab of the panel of an account (but the one which made the
/// change) gets the files of a folder, and who changed them.
pub async fn notify_browsers(
    app: &App,
    user_id: &str,
    folder: Document,
    skip_client: Option<&str>,
    origin: Option<Document>,
) {
    let keys = crate::ws::registry::tabs_of(app, user_id).await;
    let mut event_data = doc! { "folderChanged": Bson::Document(folder) };
    if let Some(origin) = origin {
        event_data.insert("origin", origin);
    }
    let message = doc! {
        "type": "BROWSER_DATA_REQ_RES",
        "response": { "eventType": "BROWSER_DATA_MODIFIED_IN_DATABASE", "eventData": event_data },
    };
    for key in keys {
        if skip_client.is_some_and(|skip| !skip.is_empty() && key.contains(skip)) {
            continue;
        }
        publish(app, &key, &message).await;
    }
}

/// The parts a set of keys of the enum names, every part when there is none.
#[must_use]
pub fn all_parts() -> BTreeSet<SyncType> {
    super::items_of(&[])
}
