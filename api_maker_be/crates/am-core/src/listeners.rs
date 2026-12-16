//! Telling the local client and the pages of the admin panel what a save changed
//! (`LocalClientWebSocketUtils.dataModifiedPostHook`).
//!
//! After a save of a model the git integration knows, the Node.js backend writes the files the item is kept as in
//! the repository into a folder in memory, and hands that folder to whoever listens for the account : its local
//! clients (each on the channel `AM:important:ws:cli:<user>:ws-local-client-sync:<client>`, which write the files to
//! the disks of the developers) and every tab of the admin panel (on the key of each of their sockets). A file is
//! sent as its text in base64, keyed by its path from the root of the folder.

use bson::{Bson, Document, doc};

use crate::app::App;

/// The folder the repository is written into (`GitUtils.repo`).
pub const REPO: &str = "/repo";
/// The folder of the items in the repository (`GitUtils.src`).
pub const SRC: &str = "src";

/// The files of a folder in memory as the Node.js backend sends them (`serializeFolderWithBinary`) : by their
/// paths, in the order a walk of the folder finds them (the entries of each folder sorted by their names).
#[must_use]
pub fn serialized(files: &[(String, Vec<u8>)]) -> Document {
    let mut sorted: Vec<&(String, Vec<u8>)> = files.iter().collect();
    sorted.sort_by(|a, b| a.0.split('/').cmp(b.0.split('/')));
    let mut out = Document::new();
    for (path, content) in sorted {
        out.insert(path.clone(), doc! { "encoding": "base64", "content": am_value::base64::encode(content) });
    }
    out
}

/// Tells the local clients and the tabs of the admin panel of an account that an item was saved by API Maker itself
/// (the security report it keeps), with the files it is kept as. `method` is the method of the save (`POST`, `PUT`).
/// Only these files are sent : they are not the folders of items whole.
pub async fn data_modified(app: &App, user_id: &str, model: &str, method: &str, files: &[(String, Vec<u8>)]) {
    let data = serialized(files);
    let local_client = doc! {
        "type": "LC_DATA_REQ_RES",
        "response": {
            "eventType": "LC_DATA_MODIFIED_IN_DATABASE",
            "eventData": { "modelName": model, "method": method, "data": data.clone(), "origin": { "kind": "server" } },
        },
    };
    crate::git::files::publish_to_local_clients(app, user_id, &local_client, None).await;

    let keys = crate::ws::registry::tabs_of(app, user_id).await;
    if keys.is_empty() {
        return;
    }
    let browser = am_value::json::document_to_string(&doc! {
        "type": "BROWSER_DATA_REQ_RES",
        "response": { "eventType": "BROWSER_DATA_MODIFIED_IN_DATABASE", "eventData": { "folderChanged": Bson::Document(data) } },
    });
    let Some(mut connection) = app.events.connection().await else { return };
    for key in keys {
        let _: redis::RedisResult<i64> =
            redis::cmd("PUBLISH").arg(&key).arg(&browser).query_async(&mut connection).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_come_in_the_order_of_a_walk() {
        let files = vec![
            ("/repo/src/b/x.md".to_owned(), b"x".to_vec()),
            ("/repo/src/a.txt".to_owned(), b"t".to_vec()),
            ("/repo/src/a/z".to_owned(), b"z".to_vec()),
            ("/repo/src/R.md".to_owned(), b"r".to_vec()),
        ];
        let made = serialized(&files);
        assert_eq!(
            made.keys().map(String::as_str).collect::<Vec<_>>(),
            ["/repo/src/R.md", "/repo/src/a/z", "/repo/src/a.txt", "/repo/src/b/x.md"]
        );
        assert_eq!(
            made.get_document("/repo/src/a.txt").ok().and_then(|file| file.get_str("content").ok()),
            Some("dA==")
        );
    }
}
