//! What is served which is no API (`initIndexHtmlRoute` and `registerFastifyStatic` of the Node.js backend) : the
//! page of the process at `/` and `/index.html`, made from the template of the installation
//! (`src/public/index.hbs`), and the files of its public folder (`src/public` : the styles of that page) as
//! `@fastify/static` 10 with `@fastify/send` 4 serves them : a weak `ETag` of the size and the
//! time of the file, `Last-Modified`, `Cache-Control: public, max-age=0`, one range of bytes, the conditions of a
//! request (`If-None-Match`, `If-Modified-Since`, `If-Match`, `If-Unmodified-Since`, `If-Range`), `HEAD`.
//!
//! What goes wrong is answered as the error handler of the Node.js backend answers what `@fastify/send` throws : a
//! 500 with the error. A file which is not there is no answer : the request goes on as for any URL nothing serves.

use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use bson::{Bson, Document, doc};
use bytes::Bytes;
use http::header::{CONTENT_LENGTH, CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue};
use http::{Method, Response, StatusCode};
use http_body::Frame;
use http_body_util::StreamBody;
use tokio::io::{AsyncReadExt as _, AsyncSeekExt as _};

/// Whether `decodeURI` takes a path : every escape is one, and they are UTF-8 (`am_edge::sites::http_files`).
pub use am_edge::sites::http_files::is_decodable;
use am_edge::sites::http_files::{
    decode_uri, has_dot_dot, is_utf8_mime_type, mime_type, normalize, not_modified, parse_bytes_range,
    precondition_failed, range_is_fresh, starts_with_dot_dot,
};

use crate::AppState;
use crate::body::Body;

/// The folder of the public files, in the folder of the installation (`FastifyUtils.PUBLIC_FOLDER`).
const PUBLIC_FOLDER: &str = "src/public";

/// How much of a file is read at a time while it is sent.
const PIECE: usize = 64 * 1024;

/// The answer to a `GET` or a `HEAD` of `path` (as the request wrote it, with its query) when it is the page of the
/// process or a file of the public folder; `None` when nothing is there.
pub async fn serve(
    state: &AppState,
    method: &Method,
    path_and_query: &str,
    headers: &HeaderMap,
) -> Option<Response<Body>> {
    if !matches!(*method, Method::GET | Method::HEAD) {
        return None;
    }
    let path = path_and_query.split(['?', '#']).next().unwrap_or_default();
    let routed = match path.strip_suffix('/') {
        Some(stripped) if !stripped.is_empty() => stripped,
        _ => path,
    };
    if routed == "/" || routed == "/index.html" {
        return Some(process_page(state).await);
    }
    let root = public_folder(&state.core.settings.app_root);
    send_file(&root, method, path, headers).await
}

/// The public folder of the installation, as a path from the root.
fn public_folder(app_root: &Path) -> PathBuf {
    let root = std::path::absolute(app_root).unwrap_or_else(|_| app_root.to_path_buf());
    root.join(PUBLIC_FOLDER)
}

/// The page of the process : the template of the installation with what this process is. A server whose folder has
/// no template (installed from a release) uses the one built into the program.
async fn process_page(state: &AppState) -> Response<Body> {
    let template = public_folder(&state.core.settings.app_root).join("index.hbs");
    let template = match tokio::fs::read_to_string(&template).await {
        Ok(template) => template,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => am_core::standalone::PROCESS_PAGE.to_owned(),
        Err(error) => {
            let message = format!("{error}");
            return failure(doc! { "stack": format!("Error: {message}"), "message": message });
        }
    };
    let data = am_core::nodes::this_process_page(&state.core).await;
    let data: serde_json::Value =
        serde_json::from_str(&am_value::json::to_string(&Bson::Document(data))).unwrap_or(serde_json::Value::Null);
    let handlebars = handlebars::Handlebars::new();
    match handlebars.render_template(&template, &serde_json::json!({ "data": data })) {
        Ok(page) => {
            let mut response = Response::new(Body::full(page));
            response.headers_mut().insert(CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
            // A status page : always asked again, never kept.
            response.headers_mut().insert(http::header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            response
        }
        Err(error) => {
            let message = error.to_string();
            failure(doc! { "stack": format!("Error: {message}"), "message": message })
        }
    }
}

/// What the error handler of the Node.js backend answers for an error thrown while a file is sent.
fn failure(error: Document) -> Response<Body> {
    crate::api::response_of(am_core::response::uncaught(error))
}

/// An error of `http-errors` (`createError(status)`) : its name, its message, and the headers it carries.
fn http_error(name: &str, message: &str, headers: Option<Document>) -> Response<Body> {
    let mut error = doc! { "stack": format!("{name}: {message}"), "message": message, "name": name };
    if let Some(headers) = headers {
        error.insert("headers", headers);
    }
    failure(error)
}

/// `pumpSendToReply` of `@fastify/static` : the file of a path of a request (`/css/styles.css`), from the root.
async fn send_file(root: &Path, method: &Method, raw_path: &str, headers: &HeaderMap) -> Option<Response<Body>> {
    // The path as `decodeURI` leaves it : the escapes of `/`, `?`, `#`… stay what they are.
    let pathname = decode_uri(raw_path)?;
    let pathname = if pathname.is_empty() { "/".to_owned() } else { pathname };
    // `..` which is not at the start is refused before anything is looked at (`forbiddenPathError`).
    if has_dot_dot(&pathname) && !starts_with_dot_dot(&pathname) {
        return Some(failure(
            doc! { "stack": "Error: Forbidden", "message": "Forbidden", "status": 403, "statusCode": 403 },
        ));
    }
    if pathname.contains('\0') {
        return Some(http_error("BadRequestError", "Bad Request", None));
    }
    let relative = normalize(&format!("./{pathname}"));
    if has_dot_dot(&relative) {
        return Some(http_error("ForbiddenError", "Forbidden", None));
    }
    // From here on the path is one of the file system : the folder of the public files, and below it the names the
    // path of the request holds. It is not a text any more, which is cut and put together again.
    let Some(path) = below(root, &relative) else { return Some(http_error("ForbiddenError", "Forbidden", None)) };
    if pathname.ends_with('/') {
        return send_index(root, &path, method, headers).await;
    }
    match tokio::fs::metadata(&path).await {
        Ok(found) if found.is_dir() => {
            // A folder with an index is served as the folder with a slash at the end.
            match tokio::fs::metadata(path.join("index.html")).await {
                Ok(index_found) if !index_found.is_dir() => send_index(root, &path, method, headers).await,
                _ => None,
            }
        }
        Ok(found) => send_inside(root, &path, &found, method, headers).await,
        Err(error) => stat_failure(&error, &path),
    }
}

/// The file below `root` a path of a request names, once the path is what `path.normalize` makes of it : the names
/// it holds, each below the one before. `None` for a path with anything else in it (`..`, a root, a drive) : the
/// checks before this one refuse those by their text, this one by what the file system would make of them.
fn below(root: &Path, relative: &str) -> Option<PathBuf> {
    let mut path = root.to_path_buf();
    for part in Path::new(relative).components() {
        match part {
            Component::Normal(name) => path.push(name),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(path)
}

/// `sendIndex` : the `index.html` of a folder.
async fn send_index(root: &Path, folder: &Path, method: &Method, headers: &HeaderMap) -> Option<Response<Body>> {
    let index = folder.join("index.html");
    match tokio::fs::metadata(&index).await {
        Ok(found) if found.is_dir() => None,
        Ok(found) => send_inside(root, &index, &found, method, headers).await,
        Err(error) => stat_failure(&error, &index),
    }
}

/// Sends a file which is there, when it is where its path says : below the folder of the public files, once every
/// link on the way to it is followed. The path of a request is checked as a text and can not leave the folder; a
/// link inside the folder can (to `/etc`, to the settings of the installation), and whoever asked for it was sent
/// the file it leads to. The file is read where the links lead, so what is checked is what is sent.
async fn send_inside(
    root: &Path,
    path: &Path,
    found: &std::fs::Metadata,
    method: &Method,
    headers: &HeaderMap,
) -> Option<Response<Body>> {
    let real_root = match tokio::fs::canonicalize(root).await {
        Ok(real_root) => real_root,
        Err(error) => return stat_failure(&error, root),
    };
    let real = match tokio::fs::canonicalize(path).await {
        Ok(real) => real,
        Err(error) => return stat_failure(&error, path),
    };
    if !real.starts_with(&real_root) {
        tracing::warn!(path = %path.display(), leads_to = %real.display(), "a link of the public folder leads out of it : not served");
        return Some(http_error("ForbiddenError", "Forbidden", None));
    }
    Some(send_found(&real, found, method, headers).await)
}

/// What a file which can not be looked at answers : nothing when it is not there, else the error.
fn stat_failure(error: &std::io::Error, path: &Path) -> Option<Response<Body>> {
    use std::io::ErrorKind;
    if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory | ErrorKind::InvalidFilename) {
        return None;
    }
    let code = match error.kind() {
        ErrorKind::PermissionDenied => "EACCES",
        _ => "EIO",
    };
    // The path becomes a text where it is written into the answer, and nowhere before.
    let path = path.display().to_string();
    let message = format!("{code}: {error}, stat '{path}'");
    Some(failure(doc! {
        "stack": format!("Error: {message}"),
        "message": message,
        "code": code,
        "syscall": "stat",
        "path": path,
        "status": 500,
        "statusCode": 500,
        "expose": false,
    }))
}

/// `sendFileDirectly` : a file which is there, whole or a range of it, or that it did not change.
async fn send_found(path: &Path, found: &std::fs::Metadata, method: &Method, request: &HeaderMap) -> Response<Body> {
    let size = found.len();
    // The time of the file in milliseconds, rounded as Node.js rounds it (`dateFromMs`).
    let modified_ms = found
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| u64::try_from((since.as_nanos() + 500_000) / 1_000_000).unwrap_or(u64::MAX));
    let last_modified = httpdate::fmt_http_date(UNIX_EPOCH + std::time::Duration::from_millis(modified_ms));
    let etag = format!("W/\"{size:x}-{modified_ms:x}\"");
    let mut kind = mime_type(&path.to_string_lossy()).to_owned();
    if is_utf8_mime_type(&kind) {
        kind.push_str("; charset=utf-8");
    }
    let mut headers: Vec<(HeaderName, String)> = vec![
        (http::header::ACCEPT_RANGES, "bytes".to_owned()),
        (http::header::CACHE_CONTROL, "public, max-age=0".to_owned()),
        (http::header::LAST_MODIFIED, last_modified.clone()),
        (http::header::ETAG, etag.clone()),
        (CONTENT_TYPE, kind),
    ];
    let header = |name: &str| request.get(name).map(|value| String::from_utf8_lossy(value.as_bytes()).into_owned());
    let conditional = ["if-match", "if-unmodified-since", "if-none-match", "if-modified-since"]
        .iter()
        .any(|name| header(name).is_some_and(|value| !value.is_empty()));
    if conditional {
        if precondition_failed(request, &etag, &last_modified) {
            return http_error("PreconditionFailedError", "Precondition Failed", None);
        }
        if not_modified(request, &etag, &last_modified) {
            headers.retain(|(name, _)| *name != CONTENT_TYPE);
            return finished(StatusCode::NOT_MODIFIED, headers, Body::Empty);
        }
    }
    let mut status = StatusCode::OK;
    let mut offset = 0;
    let mut length = size;
    if let Some(range) = header("range").filter(|range| range.trim_start_matches(' ').starts_with("bytes="))
        && range_is_fresh(request, &etag, &last_modified)
    {
        let ranges = parse_bytes_range(size, &range);
        match ranges.as_slice() {
            [] => {
                let content_range = format!("bytes */{size}");
                return http_error(
                    "RangeNotSatisfiableError",
                    "Range Not Satisfiable",
                    Some(doc! { "Content-Range": content_range }),
                );
            }
            [(start, end)] => {
                status = StatusCode::PARTIAL_CONTENT;
                headers.push((http::header::CONTENT_RANGE, format!("bytes {start}-{end}/{size}")));
                offset = *start;
                length = end - start + 1;
            }
            // Several ranges are answered with the whole file.
            _ => {}
        }
    }
    headers.push((CONTENT_LENGTH, length.to_string()));
    let body = if *method == Method::HEAD || length == 0 {
        Body::Empty
    } else {
        file_body(path.to_path_buf(), offset, length)
    };
    finished(status, headers, body)
}

/// The answer with its headers.
fn finished(status: StatusCode, headers: Vec<(HeaderName, String)>, body: Body) -> Response<Body> {
    let mut response = Response::new(body);
    *response.status_mut() = status;
    for (name, value) in headers {
        if let Ok(value) = HeaderValue::from_str(&value) {
            response.headers_mut().insert(name, value);
        }
    }
    response
}

/// The bytes of a file from `offset`, `length` of them, read while they are sent.
fn file_body(path: PathBuf, offset: u64, length: u64) -> Body {
    let pieces = futures_util::stream::unfold(Some((path, None::<tokio::fs::File>, length)), move |state| async move {
        let (path, file, left) = state?;
        if left == 0 {
            return None;
        }
        let mut file = match file {
            Some(file) => file,
            None => {
                let opened = tokio::fs::File::open(&path).await;
                let mut file = match opened {
                    Ok(file) => file,
                    Err(error) => return Some((Err(crate::body::BoxError::from(error)), None)),
                };
                if let Err(error) = file.seek(std::io::SeekFrom::Start(offset)).await {
                    return Some((Err(crate::body::BoxError::from(error)), None));
                }
                file
            }
        };
        let wanted = usize::try_from(left).unwrap_or(PIECE).min(PIECE);
        let mut buffer = vec![0; wanted];
        match file.read(&mut buffer).await {
            // The file became shorter while it was sent : what is left is not there.
            Ok(0) => Some((Err(crate::body::BoxError::from("the file ended before it was sent")), None)),
            Ok(read) => {
                buffer.truncate(read);
                let left = left - read as u64;
                Some((Ok(Frame::data(Bytes::from(buffer))), Some((path, Some(file), left))))
            }
            Err(error) => Some((Err(crate::body::BoxError::from(error)), None)),
        }
    });
    Body::stream(StreamBody::new(pieces))
}
