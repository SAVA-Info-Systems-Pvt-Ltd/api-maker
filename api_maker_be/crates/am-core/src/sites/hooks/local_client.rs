//! After a save or a removal of an item the git integration keeps : the local client of the account and the tabs
//! of its admin panel are told (`LocalClientWebSocketUtils.dataModifiedPostHook`), with the files the item is
//! kept as in the repository, or, when the item went away or was renamed, with everything of the account.
//!
//! Nothing is told for what a pull of git or the local client itself saved, and nothing is read or written when
//! nobody listens.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use super::common;
use crate::app::{App, collection};
use crate::error::Thrown;
use crate::response::Envelope;
use crate::sites::generic::{Call, Hooked, Operation, Origin};
use crate::sites::id_of;
use crate::sites::models::Model;

/// Whether someone listens for what an account saves : one of its local clients or a tab of its admin panel.
pub(crate) async fn someone_listens(app: &App, user_id: &str) -> bool {
    !crate::ws::registry::local_clients_of(app, user_id).await.is_empty()
        || !crate::ws::registry::tabs_of(app, user_id).await.is_empty()
}

/// The step after a save or a removal (`dataModifiedPostHook`). It never changes the answer.
pub(crate) async fn data_modified(app: &Arc<App>, call: &Call, answer: &Envelope) -> Hooked {
    if matches!(call.origin, Origin::GitPull | Origin::LocalClient) {
        return Ok(None);
    }
    if !matches!(
        call.operation,
        Operation::Create | Operation::Change | Operation::Replace | Operation::Remove | Operation::RemoveMany
    ) {
        return Ok(None);
    }
    let data = answer.get("data").and_then(Bson::as_document);
    let id = call
        .body_document()
        .and_then(|body| body.get("_id"))
        .filter(|id| is_truthy(id))
        .cloned()
        .or_else(|| data.and_then(|data| data.get("_id")).filter(|id| is_truthy(id)).cloned())
        .or_else(|| call.id.clone().map(Bson::String));
    // `getUserFromData` throws for an item which is not there : the answer of the Node.js backend is that error.
    let Some(user) =
        common::account(app, call.model, call.body_document(), Some(answer), id.clone()).await?.found().cloned()
    else {
        return Ok(None);
    };
    let Some(admin) = admin_of(app, &user).await? else { return Ok(None) };
    let Some(user_id) = id_of(user.get("_id")).map(|id| id.to_hex()) else { return Ok(None) };
    let everything = match call.operation {
        Operation::Remove | Operation::RemoveMany => true,
        Operation::Change | Operation::Replace => {
            let changed = |key: &str| {
                let old = call.old.as_ref().and_then(|old| old.get(key)).filter(|value| is_truthy(value)).map(to_text);
                let new =
                    call.body_document().and_then(|body| body.get(key)).filter(|value| is_truthy(value)).map(to_text);
                matches!((old, new), (Some(old), Some(new)) if old != new)
            };
            // A hook is a folder of its own in the repository, named by the hook : one renamed or taken away moves
            // folders (of other hooks of its name too).
            let hooks_moved = crate::git::hooks::is_model(call.model)
                && match (call.old.as_ref(), call.body_document()) {
                    (Some(old), Some(body)) => crate::git::hooks::renames_or_removes(old, body),
                    _ => false,
                };
            changed("name") || changed("path") || hooks_moved
        }
        _ => false,
    };
    // The item is written as files : one which is not there any more fails, as it fails in the Node.js backend
    // (`{ _id: dataObj._id }`), whoever listens.
    if !everything && call.model != Model::Users {
        let item = match &id {
            Some(id) => crate::sites::generic::find_by_id_in_database(app, call.model, id).await?,
            None => None,
        };
        if item.is_none() {
            return Err(common::read_of_nothing("null", "_id"));
        }
    }
    // The account of the project this server runs : its items are files of its folder, written back at once.
    let project =
        app.supabase.get().filter(|context| context.account().is_some_and(|account| account.to_hex() == user_id));
    if let Some(context) = project {
        let (app, files, user, admin, id) =
            (Arc::clone(app), Arc::clone(&context.files), Arc::clone(&user), Arc::clone(&admin), id.clone());
        let model = call.model;
        tokio::spawn(async move {
            crate::project_files::written_back(&app, &files, model, &user, &admin, id.as_ref(), everything).await;
        });
    }
    if !someone_listens(app, &user_id).await {
        return Ok(None);
    }
    let app = Arc::clone(app);
    let model = call.model;
    let method = call.operation.hook_name();
    let skip_client = call.headers.get(crate::consts::header::WS_CLIENT_ID).map(to_text);
    // Who saved it, as the local clients print it : a person of the panel, or API Maker itself.
    let origin = match call.origin {
        Origin::Internal => crate::git::files::origin("server"),
        _ => crate::git::files::origin_of_person(call.person.as_ref()),
    };
    // The files are made and sent behind the answer, as the Node.js backend sends them without waiting.
    tokio::spawn(async move {
        if everything {
            crate::git::files::send_everything_to_listeners(&app, &user, &admin, origin).await;
        } else if let Some(id) = id {
            crate::git::files::send_item_to_listeners(
                &app,
                model,
                method,
                &user,
                &admin,
                &id,
                skip_client.as_deref(),
                origin,
            )
            .await;
        }
    });
    Ok(None)
}

/// The administrator of an account (`getAdminUserOfUser`) : itself for an administrator, its administrator for a
/// developer, nobody for the root user.
pub(crate) async fn admin_of(app: &App, user: &Arc<Document>) -> Result<Option<Arc<Document>>, Thrown> {
    match user.get_str("userType").unwrap_or_default() {
        "ADMIN" => Ok(Some(Arc::clone(user))),
        "DEVELOPER" => {
            let Some(admin) = id_of(user.get("user")) else {
                return Err(admin_missing(user));
            };
            match app.find_one(collection::USERS, doc! { "_id": admin }).await? {
                Some(admin) => Ok(Some(admin)),
                None => Err(admin_missing(user)),
            }
        }
        "ROOT" => Ok(None),
        _ => Err(admin_missing(user)),
    }
}

fn admin_missing(user: &Document) -> Thrown {
    let name = user.get("name").map_or_else(|| "undefined".to_owned(), to_text);
    let id = user.get("_id").map_or_else(|| "undefined".to_owned(), to_text);
    Thrown::Errors(vec![
        doc! { "message": format!("Admin user not found for user having name '{name}' and id '{id}'.") },
    ])
}
