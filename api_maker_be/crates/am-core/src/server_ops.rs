//! Work one server of an installation does for another, on its own machine (`ExecuteCodeForProcess` of api_maker_be) :
//! the log of its process (the tail, its size, a piece of it, emptying it), its sandboxes, its updates and its
//! databases of Docker.
//!
//! A request of the admin panel reaches one server; it names the server the work is for (`serverId`). That server
//! does it : this one when it is named, else the one named, asked on Redis ([`crate::servers::ask_server`]). The answer
//! is the request with what the work found (`nativeProcessLogsText`, …), as api_maker_be answers it.

use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bson::{Bson, Document};

use crate::app::App;
use crate::error::{Outcome, Thrown};

/// The operations, by the names the requests carry (`EProcessBasedCodeExecutionType`).
pub mod operation {
    /// The newest lines of the log.
    pub const SHARE_LOGS: &str = "SHARE_NATIVE_PROCESS_LOGS";
    /// The size of the log, and whether there is one.
    pub const STAT_LOGS: &str = "STAT_NATIVE_PROCESS_LOGS";
    /// A piece of the log, for a download.
    pub const READ_LOGS_CHUNK: &str = "READ_NATIVE_PROCESS_LOGS_CHUNK";
    /// The log emptied.
    pub const CLEAR_LOGS: &str = "CLEAR_NATIVE_PROCESS_LOGS";
}

/// The lines of the log sent when the request names no number : the file grows without end, the viewer shows its end.
pub const DEFAULT_MAX_LINES: u64 = 100_000;
/// The most bytes of the end of a log sent at once : the answer crosses Redis as one message.
const MAX_TAIL_BYTES: u64 = 8 * 1024 * 1024;
/// What is read at once while the end of a log is looked for.
const TAIL_READ: u64 = 1024 * 1024;
/// The most bytes of a piece of a log, for a download.
pub const CHUNK_BYTES: u64 = 4 * 1024 * 1024;
/// How long another server may take with a piece of work.
const PATIENCE: Duration = Duration::from_secs(60);

/// The end of a file : its last `max_lines` lines and no more than `max_bytes`, read backwards from its end without
/// reading the rest. A line cut by the limit of bytes is left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tail {
    /// The lines, as text (bytes which are no UTF-8 replaced).
    pub text: String,
    /// The size of the whole file.
    pub total_bytes: u64,
    /// The size of what is in `text`.
    pub returned_bytes: u64,
    /// The number of lines asked for.
    pub max_lines: u64,
    /// Whether the start of the file was left out.
    pub truncated: bool,
}

/// [`Tail`] of a file, `None` when there is no such file (or it is no file).
///
/// # Errors
///
/// What reading the file fails with.
pub fn tail_of(path: &Path, max_lines: u64, max_bytes: u64) -> std::io::Result<Option<Tail>> {
    let max_lines = if max_lines == 0 { DEFAULT_MAX_LINES } else { max_lines };
    let meta = match std::fs::metadata(path) {
        Ok(meta) if meta.is_file() => meta,
        Ok(_) => return Ok(None),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let total = meta.len();
    let empty = Tail { text: String::new(), total_bytes: total, returned_bytes: 0, max_lines, truncated: false };
    if total == 0 {
        return Ok(Some(empty));
    }
    let budget = total.min(max_bytes);
    let mut file = std::fs::File::open(path)?;
    let mut pieces: Vec<Vec<u8>> = Vec::new();
    let mut position = total;
    let mut collected = 0_u64;
    let mut lines = 0_u64;
    let mut enough_lines = false;
    let mut out_of_bytes = false;
    while position > 0 && !enough_lines {
        let left = budget - collected;
        if left == 0 {
            out_of_bytes = true;
            break;
        }
        let size = TAIL_READ.min(position).min(left);
        position -= size;
        let mut block = vec![0_u8; usize::try_from(size).unwrap_or(usize::MAX)];
        file.seek(SeekFrom::Start(position))?;
        file.read_exact(&mut block)?;
        // The line break which opens the newest `max_lines` lines; the one which ends the file closes its last line.
        let mut start = 0;
        for at in (0..block.len()).rev() {
            if block[at] != b'\n' || position + at as u64 == total - 1 {
                continue;
            }
            lines += 1;
            if lines >= max_lines {
                start = at + 1;
                enough_lines = true;
                break;
            }
        }
        let piece = block.split_off(start);
        collected += piece.len() as u64;
        pieces.push(piece);
    }
    pieces.reverse();
    let mut bytes = pieces.concat();
    if out_of_bytes {
        // The limit cut wherever it ran out : the half line it left goes.
        bytes = match bytes.iter().position(|byte| *byte == b'\n') {
            Some(at) => bytes.split_off(at + 1),
            None => Vec::new(),
        };
    }
    let returned = bytes.len() as u64;
    Ok(Some(Tail {
        text: String::from_utf8_lossy(&bytes).into_owned(),
        total_bytes: total,
        returned_bytes: returned,
        max_lines,
        truncated: returned < total,
    }))
}

/// A piece of a file : `size` bytes (at most [`CHUNK_BYTES`]) from `offset`, and the size of the whole file.
///
/// # Errors
///
/// What reading the file fails with.
pub fn chunk_of(path: &Path, offset: u64, size: u64) -> std::io::Result<(Vec<u8>, u64)> {
    let total = match std::fs::metadata(path) {
        Ok(meta) if meta.is_file() => meta.len(),
        _ => return Ok((Vec::new(), 0)),
    };
    if offset >= total {
        return Ok((Vec::new(), total));
    }
    let size = if size == 0 { CHUNK_BYTES } else { size.min(CHUNK_BYTES) }.min(total - offset);
    let mut file = std::fs::File::open(path)?;
    file.seek(SeekFrom::Start(offset))?;
    let mut bytes = vec![0_u8; usize::try_from(size).unwrap_or(usize::MAX)];
    let read = file.read(&mut bytes)?;
    bytes.truncate(read);
    Ok((bytes, total))
}

/// The log file of this server's process (`logFilePath`), `None` when the settings name none.
fn log_file(app: &App) -> Option<PathBuf> {
    let path = app.settings.am.log_file_path.trim();
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// Does the work a request names on this server, and answers the request with what it found (`ExecuteCodeForProcess`).
/// Work which can not be done is said in `error`.
#[am_boxed::boxed]
pub async fn run_here(app: &Arc<App>, data: &Bson) -> Document {
    let mut answer = data.as_document().cloned().unwrap_or_default();
    let kind = answer.get_str("operationType").unwrap_or_default().to_owned();
    let number = |answer: &Document, name: &str| {
        answer.get(name).map(am_value::js::value::to_number).filter(|number| number.is_finite() && *number > 0.0)
    };
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a positive whole number of a request")]
    let whole = |number: f64| number.floor() as u64;
    let file = log_file(app);
    match kind.as_str() {
        operation::SHARE_LOGS => {
            let lines = number(&answer, "nativeProcessLogsMaxLines").map_or(DEFAULT_MAX_LINES, whole);
            let read = match file {
                Some(file) => tokio::task::spawn_blocking(move || tail_of(&file, lines, MAX_TAIL_BYTES))
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .flatten(),
                None => None,
            };
            let tail = read.unwrap_or(Tail {
                text: String::new(),
                total_bytes: 0,
                returned_bytes: 0,
                max_lines: lines,
                truncated: false,
            });
            answer.insert("nativeProcessLogsText", tail.text);
            answer.insert("nativeProcessLogsMaxLines", count(tail.max_lines));
            answer.insert("nativeProcessLogsTotalBytes", count(tail.total_bytes));
            answer.insert("nativeProcessLogsReturnedBytes", count(tail.returned_bytes));
            answer.insert("nativeProcessLogsTruncated", tail.truncated);
        }
        operation::STAT_LOGS => {
            let size = file
                .and_then(|file| std::fs::metadata(file).ok())
                .filter(std::fs::Metadata::is_file)
                .map(|meta| meta.len());
            answer.insert("nativeProcessLogsTotalBytes", count(size.unwrap_or(0)));
            answer.insert("nativeProcessLogsExists", size.is_some());
        }
        operation::READ_LOGS_CHUNK => {
            let offset = number(&answer, "nativeProcessLogsOffset").map_or(0, whole);
            let size = number(&answer, "nativeProcessLogsChunkSize").map_or(CHUNK_BYTES, whole);
            let read = match file {
                Some(file) => tokio::task::spawn_blocking(move || chunk_of(&file, offset, size))
                    .await
                    .ok()
                    .map(|read| read.map_err(|error| error.to_string())),
                None => Some(Err("The settings of the server name no log file (logFilePath).".to_owned())),
            };
            match read {
                Some(Ok((bytes, _))) => {
                    answer.insert("nativeProcessLogsChunkBase64", am_value::base64::encode(&bytes));
                }
                Some(Err(error)) => {
                    answer.insert("error", error);
                }
                None => {
                    answer.insert("error", "The log could not be read.");
                }
            }
        }
        operation::CLEAR_LOGS => {
            if let Some(file) = file
                && std::fs::metadata(&file).is_ok()
                && let Err(error) = tokio::fs::write(&file, b"").await
            {
                tracing::warn!(%error, file = %file.display(), "the log file could not be emptied");
            }
        }
        crate::sandbox_env::OPERATION => {
            // The sandboxes of an account on this server, for the page of the sandboxes of another.
            let account = answer.get("userId").map(am_value::js::value::to_text).unwrap_or_default();
            let found = crate::sandbox_env::sandboxes_here(app, &account).await;
            answer.insert("sandboxes", found.into_iter().map(Bson::Document).collect::<Vec<_>>());
        }
        crate::sites::users::sessions::TABS_OPERATION => {
            // The page Active Sessions : the tabs of the panel open on this server, by session.
            answer.insert("tabs", crate::sites::users::sessions::tabs_here(app));
        }
        crate::self_update::OPERATION => {
            // A new version of API Maker installed on this server : its answer replaces the request.
            return crate::self_update::run_here(app, &answer).await;
        }
        crate::configuration::OPERATION => {
            // Where the values of this server come from, and what a restart would change : the answer replaces the request.
            return crate::configuration::run_here(app, &answer).await;
        }
        installer if installer.starts_with(crate::db_installer::OPERATION_PREFIX) => {
            // The Database Installer : the databases of this server's engine of Docker. Its answer replaces the request.
            return crate::db_installer::local::run_here(app, installer, &answer).await;
        }
        other => {
            answer.insert("error", format!("'{other}' is no work a server does for another."));
        }
    }
    answer.insert("serverId", app.server.id.as_str());
    answer
}

/// A count as the panel reads it : a whole number.
fn count(number: u64) -> Bson {
    i64::try_from(number).map_or(Bson::Double(f64::MAX), Bson::Int64)
}

/// Does the work on the server named, this one or another, and gives its answer.
///
/// # Errors
///
/// A server which is not there, or did not answer in time.
pub async fn on_server(app: &Arc<App>, server: &str, data: Document) -> Outcome<Document> {
    if server == app.server.id {
        return Ok(run_here(app, &Bson::Document(data)).await);
    }
    let live = crate::servers::live_ids(app).await;
    if !live.iter().any(|id| id == server) {
        return Err(Thrown::not_found(format!(
            "No live server '{server}' was found. It might be offline, please refresh the server list and try again."
        )));
    }
    let json: serde_json::Value =
        serde_json::from_str(&am_value::json::document_to_string(&data)).unwrap_or(serde_json::Value::Null);
    let answered = crate::servers::ask_server(app, server, crate::servers::Question::Operation, json, PATIENCE).await;
    match answered.map(am_value::json5::from_json) {
        Some(Bson::Document(answer)) => Ok(answer),
        _ => Err(Thrown::exception(format!(
            "Server '{server}' did not answer. It might be offline, please refresh the server list and try again."
        ))),
    }
}

/// What one server answered to work asked of all of them at once ([`on_each_server`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Answered {
    /// The id of the server.
    pub server: String,
    /// Its answer : `None` when it did not answer in time.
    pub answer: Option<Document>,
}

/// Does the work on every server which is there at once, this one included (or on the one named, when it is there),
/// and gives each answer : `None` for a server which did not answer within `wait`. A server which is gone is said so,
/// never left out : "the server did not answer" must not look like "the server has nothing".
pub async fn on_each_server(app: &Arc<App>, data: &Document, server: Option<&str>, wait: Duration) -> Vec<Answered> {
    let live = crate::servers::live_ids(app).await;
    let servers: Vec<String> = match server.filter(|server| !server.is_empty()) {
        Some(named) => live.into_iter().filter(|id| id == named).collect(),
        None => live,
    };
    let asked = servers.into_iter().map(|server| async move {
        if server == app.server.id {
            let answer = run_here(app, &Bson::Document(data.clone())).await;
            return Answered { server, answer: Some(answer) };
        }
        let json: serde_json::Value =
            serde_json::from_str(&am_value::json::document_to_string(data)).unwrap_or(serde_json::Value::Null);
        let answered = crate::servers::ask_server(app, &server, crate::servers::Question::Operation, json, wait).await;
        let answer = match answered.map(am_value::json5::from_json) {
            Some(Bson::Document(answer)) => Some(answer),
            _ => None,
        };
        Answered { server, answer }
    });
    futures_util::future::join_all(asked).await
}

/// Does the work on every server which is there, this one included, and gives their answers.
pub async fn on_every_server(app: &Arc<App>, data: &Document) -> Vec<Document> {
    let mut answers = Vec::new();
    for server in crate::servers::live_ids(app).await {
        if let Ok(answer) = on_server(app, &server, data.clone()).await {
            answers.push(answer);
        }
    }
    if answers.is_empty() {
        answers.push(run_here(app, &Bson::Document(data.clone())).await);
    }
    answers
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;

    fn file_with(content: &[u8]) -> (tempfile::TempDir, PathBuf) {
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("api_maker_be.txt");
        std::fs::write(&path, content).expect("written");
        (folder, path)
    }

    #[test]
    fn the_tail_is_the_last_lines() {
        let (_folder, path) = file_with(b"one\ntwo\nthree\nfour\n");
        let tail = tail_of(&path, 2, MAX_TAIL_BYTES).expect("read").expect("a file");
        assert_eq!(tail.text, "three\nfour\n");
        assert_eq!((tail.total_bytes, tail.returned_bytes, tail.max_lines, tail.truncated), (19, 11, 2, true));
        let all = tail_of(&path, 10, MAX_TAIL_BYTES).expect("read").expect("a file");
        assert_eq!(all.text, "one\ntwo\nthree\nfour\n");
        assert!(!all.truncated);
        // Without a line break at the end, the last line still counts.
        let (_folder, path) = file_with(b"a\nb\nc");
        assert_eq!(tail_of(&path, 2, MAX_TAIL_BYTES).expect("read").expect("a file").text, "b\nc");
        // No number : the default.
        assert_eq!(tail_of(&path, 0, MAX_TAIL_BYTES).expect("read").expect("a file").max_lines, DEFAULT_MAX_LINES);
    }

    #[test]
    fn the_tail_never_passes_its_bytes_nor_starts_in_a_line() {
        let (_folder, path) = file_with(b"first line\nsecond line\nthird\n");
        let tail = tail_of(&path, 100, 15).expect("read").expect("a file");
        assert_eq!(tail.text, "third\n", "the cut half line goes");
        assert!(tail.truncated);
        // Blocks longer than one read of the end.
        let long: Vec<u8> = (0..300_000).flat_map(|line| format!("line {line}\n").into_bytes()).collect();
        let (_folder, path) = file_with(&long);
        let tail = tail_of(&path, 5, MAX_TAIL_BYTES).expect("read").expect("a file");
        assert_eq!(tail.text, "line 299995\nline 299996\nline 299997\nline 299998\nline 299999\n");
        let many = tail_of(&path, 200_000, MAX_TAIL_BYTES).expect("read").expect("a file");
        assert_eq!(many.text.lines().count(), 200_000);
        assert!(many.text.starts_with("line 100000\n"));
    }

    #[test]
    fn no_file_is_no_tail() {
        let folder = tempfile::tempdir().expect("a folder");
        assert_eq!(tail_of(&folder.path().join("missing.txt"), 10, MAX_TAIL_BYTES).expect("read"), None);
        assert_eq!(tail_of(folder.path(), 10, MAX_TAIL_BYTES).expect("read"), None, "a folder is no file");
        let (_folder, path) = file_with(b"");
        assert_eq!(tail_of(&path, 10, MAX_TAIL_BYTES).expect("read").map(|tail| tail.total_bytes), Some(0));
    }

    #[test]
    fn a_log_is_read_piece_by_piece() {
        let (_folder, path) = file_with(b"0123456789");
        assert_eq!(chunk_of(&path, 0, 4).expect("read"), (b"0123".to_vec(), 10));
        assert_eq!(chunk_of(&path, 8, 4).expect("read"), (b"89".to_vec(), 10));
        assert_eq!(chunk_of(&path, 10, 4).expect("read"), (Vec::new(), 10));
        assert_eq!(chunk_of(&path, 0, 0).expect("read").0.len(), 10, "no size : the most");
    }

    #[tokio::test]
    async fn this_server_does_the_work_it_is_asked_for() {
        let (_folder, log) = file_with(b"a\nb\nc\n");
        let (app, _root) = crate::testing::app_with(&[("am__logFilePath", log.to_str().expect("a path"))]).await;
        let shared = run_here(
            &app,
            &Bson::Document(doc! { "operationType": operation::SHARE_LOGS, "nativeProcessLogsMaxLines": 2 }),
        )
        .await;
        assert_eq!(shared.get_str("nativeProcessLogsText").ok(), Some("b\nc\n"));
        assert_eq!(shared.get_i64("nativeProcessLogsTotalBytes").ok(), Some(6));
        assert_eq!(shared.get_bool("nativeProcessLogsTruncated").ok(), Some(true));
        assert_eq!(shared.get_str("serverId").ok(), Some(app.server.id.as_str()));
        let stat = run_here(&app, &Bson::Document(doc! { "operationType": operation::STAT_LOGS })).await;
        assert_eq!(
            (stat.get_i64("nativeProcessLogsTotalBytes").ok(), stat.get_bool("nativeProcessLogsExists").ok()),
            (Some(6), Some(true))
        );
        let piece = run_here(&app, &Bson::Document(doc! { "operationType": operation::READ_LOGS_CHUNK, "nativeProcessLogsOffset": 2, "nativeProcessLogsChunkSize": 2 })).await;
        assert_eq!(piece.get_str("nativeProcessLogsChunkBase64").ok(), Some("Ygo="), "b and its line break");
        run_here(&app, &Bson::Document(doc! { "operationType": operation::CLEAR_LOGS })).await;
        assert_eq!(std::fs::read(&log).expect("read").len(), 0);
        let unknown = run_here(&app, &Bson::Document(doc! { "operationType": "FORMAT_DISK" })).await;
        assert!(unknown.get_str("error").is_ok_and(|error| error.contains("no work")));
        // This server answers what is asked of it by its own id, without Redis.
        let asked = on_server(&app, &app.server.id.clone(), doc! { "operationType": operation::STAT_LOGS })
            .await
            .expect("an answer");
        assert_eq!(asked.get_i64("nativeProcessLogsTotalBytes").ok(), Some(0));
    }
}
