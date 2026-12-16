//! The pages of the servers of an installation : the log of the process of a server (its end, the whole file, emptied)
//! (`InstancesMUtils.getAllNativeProcessLogs`, `downloadNativeProcessLogs`, `clearServerLogs`). The work is done by the
//! server the request names ([`crate::server_ops`]).

use std::sync::Arc;

use bson::{Bson, Document, doc};

use crate::app::App;
use crate::error::Thrown;
use crate::request::ApiRequest;
use crate::server_ops::{CHUNK_BYTES, on_every_server, on_server, operation};

/// A page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Name {
    /// `POST /api/sites/instances/:apiPath/get-all-native-process-logs` : the end of the log of a server.
    Logs,
    /// `GET /api/sites/instances/:apiPath/download-native-process-logs?serverId=` : the whole log of a server.
    DownloadLogs,
    /// `POST /api/sites/instances/:apiPath/clear-server-logs` : the log of a server emptied, of every server
    /// when none is named.
    ClearLogs,
}

impl Name {
    /// The download answers what it throws as errors (`getErrorResponse`); the others leave it to the error handler.
    #[must_use]
    pub fn catches(self) -> bool {
        matches!(self, Self::DownloadLogs)
    }
}

fn body_of(request: &ApiRequest) -> Document {
    request.body.as_document().cloned().unwrap_or_default()
}

fn text_of(document: &Document, name: &str) -> String {
    document
        .get(name)
        .filter(|value| am_value::js::value::is_truthy(value))
        .map(am_value::js::value::to_text)
        .unwrap_or_default()
}

fn refused(code: i32, message: impl Into<String>) -> Thrown {
    Thrown::Errors(vec![doc! { "code": code, "message": message.into() }])
}

/// Answers a page.
///
/// # Errors
///
/// What the page refuses, a server which does not answer, and an answer of a server which says what went wrong.
pub async fn handle(app: &Arc<App>, request: &ApiRequest, name: Name) -> Result<Bson, Thrown> {
    let body = body_of(request);
    match name {
        Name::Logs => {
            let mut asked = doc! { "operationType": operation::SHARE_LOGS };
            if let Some(lines) = body.get("maxLines").filter(|lines| am_value::js::value::is_truthy(lines)) {
                asked.insert("nativeProcessLogsMaxLines", lines.clone());
            }
            let server = text_of(&body, "serverId");
            let answers = if server.is_empty() {
                on_every_server(app, &asked).await
            } else {
                vec![on_server(app, &server, asked).await?]
            };
            Ok(Bson::Array(answers.into_iter().map(Bson::Document).collect()))
        }
        Name::ClearLogs => {
            let asked = doc! { "operationType": operation::CLEAR_LOGS };
            let server = text_of(&body, "serverId");
            let answers = if server.is_empty() {
                on_every_server(app, &asked).await
            } else {
                vec![on_server(app, &server, asked).await?]
            };
            Ok(Bson::Array(answers.into_iter().map(Bson::Document).collect()))
        }
        // Answered as a file : see [`download`].
        Name::DownloadLogs => Err(refused(400, "The log is downloaded with GET.")),
    }
}

/// `downloadNativeProcessLogs` : the whole log of a server as a file. The log of this server is sent as it is; the log
/// of another one comes piece by piece over Redis into a file of the folder of the uploads, sent and then removed.
///
/// # Errors
///
/// No server named, no live server of that name, no log file there, and what reading and writing fail with.
pub async fn download(app: &Arc<App>, request: &ApiRequest) -> Result<crate::files::Sending, Thrown> {
    let server = request.query.as_document().map(|query| text_of(query, "serverId")).unwrap_or_default();
    if server.is_empty() {
        return Err(refused(
            400,
            "Please provide 'serverId' of the server whose native process logs are to be downloaded.",
        ));
    }
    let stat = on_server(app, &server, doc! { "operationType": operation::STAT_LOGS }).await?;
    if !stat.get_bool("nativeProcessLogsExists").unwrap_or(false) {
        return Err(refused(404, format!("No native process log file was found on server '{server}'.")));
    }
    let now =
        am_value::js::date::iso_string(crate::instance::now_millis()).unwrap_or_default().replace([':', '.'], "-");
    let name = format!(
        "native-process-logs-{}-{now}.log",
        server.replace(|letter: char| !(letter.is_ascii_alphanumeric() || "._-".contains(letter)), "_")
    );
    if server == app.server.id {
        let path = app.settings.am.log_file_path.clone();
        let file = tokio::fs::File::open(&path)
            .await
            .map_err(|error| Thrown::exception(format!("The log file '{path}' could not be read : {error}.")))?;
        return crate::files::Sending::of_file(&name, file, None);
    }
    // Piece by piece : the size noted now is what is sent, the file grows meanwhile.
    let total = u64::try_from(stat.get_i64("nativeProcessLogsTotalBytes").unwrap_or(0)).unwrap_or(0);
    let uploads = crate::files::folder_of(&app.settings.app_root);
    tokio::fs::create_dir_all(&uploads).await.map_err(|error| Thrown::exception(error.to_string()))?;
    let root = tokio::fs::canonicalize(&uploads).await.map_err(|error| Thrown::exception(error.to_string()))?;
    let path = root.join(format!("native-logs-{}.log", uuid::Uuid::new_v4()));
    let written = copy_pieces(app, &server, total, &path).await;
    if let Err(thrown) = written {
        let _ = tokio::fs::remove_file(&path).await;
        return Err(thrown);
    }
    let file = tokio::fs::File::open(&path).await.map_err(|error| Thrown::exception(error.to_string()))?;
    crate::files::Sending::of_file(&name, file, Some((root, path)))
}

/// The log of another server written into a file, a piece at a time.
async fn copy_pieces(app: &Arc<App>, server: &str, total: u64, path: &std::path::Path) -> Result<(), Thrown> {
    use tokio::io::AsyncWriteExt as _;
    let mut file = tokio::fs::File::create(path).await.map_err(|error| Thrown::exception(error.to_string()))?;
    let mut offset = 0_u64;
    while offset < total {
        let size = CHUNK_BYTES.min(total - offset);
        let asked = doc! {
            "operationType": operation::READ_LOGS_CHUNK,
            "nativeProcessLogsOffset": i64::try_from(offset).unwrap_or(i64::MAX),
            "nativeProcessLogsChunkSize": i64::try_from(size).unwrap_or(i64::MAX),
        };
        let piece = on_server(app, server, asked).await?;
        if let Some(error) = piece.get("error") {
            return Err(Thrown::exception(am_value::js::value::to_text(error)));
        }
        let bytes =
            am_value::base64::decode_like_node(piece.get_str("nativeProcessLogsChunkBase64").unwrap_or_default());
        // The file shrank meanwhile (emptied, rotated) : what came is the log.
        if bytes.is_empty() {
            break;
        }
        offset += bytes.len() as u64;
        file.write_all(&bytes).await.map_err(|error| Thrown::exception(error.to_string()))?;
    }
    file.flush().await.map_err(|error| Thrown::exception(error.to_string()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(body: Document) -> ApiRequest {
        ApiRequest { body: Bson::Document(body), ..ApiRequest::default() }
    }

    #[tokio::test]
    async fn the_log_of_this_server_is_read_and_emptied() {
        let folder = tempfile::tempdir().expect("a folder");
        let log = folder.path().join("api_maker_be.txt");
        std::fs::write(&log, "one\ntwo\nthree\n").expect("written");
        let (app, _root) = crate::testing::app_with(&[("am__logFilePath", log.to_str().expect("a path"))]).await;
        let server = app.server.id.clone();
        let read = handle(&app, &request(doc! { "serverId": &server, "maxLines": 2 }), Name::Logs)
            .await
            .expect("the end of the log");
        let first = read
            .as_array()
            .and_then(|answers| answers.first())
            .and_then(Bson::as_document)
            .cloned()
            .expect("an answer");
        assert_eq!(first.get_str("nativeProcessLogsText").ok(), Some("two\nthree\n"));
        assert_eq!(first.get_bool("nativeProcessLogsTruncated").ok(), Some(true));
        // The whole file, as a file.
        let query = ApiRequest { query: Bson::Document(doc! { "serverId": &server }), ..ApiRequest::default() };
        let sending = download(&app, &query).await.expect("the file");
        let headers = sending.headers();
        assert!(String::from_utf8_lossy(&headers[0].1).starts_with("native-process-logs-"), "{headers:?}");
        handle(&app, &request(doc! { "serverId": &server }), Name::ClearLogs).await.expect("emptied");
        assert_eq!(std::fs::read_to_string(&log).expect("read"), "");
        // A server which is not there.
        assert!(handle(&app, &request(doc! { "serverId": "nowhere:1" }), Name::Logs).await.is_err());
        let missing = download(&app, &ApiRequest { query: Bson::Document(doc! {}), ..ApiRequest::default() })
            .await
            .expect_err("refused");
        assert!(
            crate::sites::instances::errors_of(missing)
                .iter()
                .any(|error| error.get_str("message").is_ok_and(|message| message.contains("'serverId'")))
        );
    }
}
