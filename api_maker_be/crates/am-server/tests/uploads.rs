//! Large bodies and large files, through a whole server, to the code of a custom API wherever it runs : in a sandbox of
//! its account (a container, which sees the folder of the uploads of its account at `/opt/am/work/uploads`) and on the
//! machine of the server (`runOnNativeProcess`).
//!
//! - A file of a form arrives whole, byte for byte, however long it is, as far as `uploadLimit` lets the form be (a
//!   form is not held to `bodyLimit` : its files are written to the folder of the uploads as they arrive). The code
//!   reads it at its `path`, at its `destination` with its `filename`, and in a sandbox as `uploads/<filename>` in the
//!   folder it works in : each is the file of the form where the code runs. Its name keeps the letters the browser sent.
//! - A body as long as `bodyLimit` reaches the code whole ; one byte more is refused before it is read.
//! - A form longer than `uploadLimit` is refused before it is read, and a form whose request is answered before any
//!   code ran (no such API, a caller who may not call it, an API which takes no files) leaves no file behind.
//!
//! The test needs what a server needs (`tests/common`) and Node.js on this machine : it does nothing without them. The
//! first call in a sandbox builds the image of its sandboxes.

#![allow(clippy::expect_used, reason = "a test says what it expects")]
#![allow(clippy::print_stderr, reason = "says why the test did nothing, and what a call answered while it waited")]

use std::time::{Duration, Instant};

use bytes::Bytes;
use http::Method;
use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt as _, Full, StreamBody};
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use serde_json::{Value, json};
use sha2::Digest as _;

mod common;

use common::{Installation, short};

/// The images of the sandboxes of this test are its own (see `separate_sandboxes.rs`).
const IMAGES: (&str, &str) = ("am__sandbox__imageName__sandboxNode", "am/sandbox-uploads-test-node");

/// How long the first call of a runtime may wait for the image of its sandboxes.
const FIRST_CALL: Duration = Duration::from_secs(1500);

const MIB: usize = 1 << 20;
/// The longest body the server of the test keeps in memory (`bodyLimit`) : less than the files it takes in a form.
const BODY_LIMIT: usize = 24 * MIB;
/// The longest form the server of the test takes (`uploadLimit`).
const UPLOAD_LIMIT: usize = 120 * MIB;

/// The settings of a custom API open to everybody on `/<name>`, with more settings (lines of TypeScript).
fn info(name: &str, more: &str) -> String {
    format!(
        "import * as T from 'types';\nlet customApi: T.ICustomApiSettingsTypes = <any>{{\n    name: '{name}',\n    path: '/{name}',\n    requestMethod: T.ERequestMethod.POST,\n    enableCaching: false,\n    apiAccessType: T.EAPIAccessType.IS_PUBLIC,\n    customApiTimeoutInSeconds: 120,\n    {more}\n}};\nmodule.exports = customApi;\n"
    )
}

/// Code of JavaScript which reads every file of the form where the code finds it, and says what it read : its bytes
/// by their hash, and the places it read them at. The text of the body, by its length and its hash.
const JAVASCRIPT: &str = r"async function main(g) {
    const fs = require('fs');
    const path = require('path');
    const crypto = require('crypto');
    const sha = (bytes) => crypto.createHash('sha256').update(bytes).digest('hex');
    const body = g.req.body || {};
    const files = [];
    for (const field of ['files', 'files1']) {
        for (const file of body[field] || []) {
            const byPath = fs.readFileSync(file.path);
            const byDestination = fs.readFileSync(path.join(file.destination, file.filename));
            let byName = null;
            try { byName = sha(fs.readFileSync(path.join(process.cwd(), 'uploads', file.filename))); } catch (e) { byName = null; }
            files.push({
                field: file.fieldname, originalname: file.originalname, mimetype: file.mimetype, size: file.size,
                path: file.path, destination: file.destination, filename: file.filename,
                bytes: byPath.length, sha: sha(byPath), shaOfDestination: sha(byDestination), shaByName: byName,
            });
        }
    }
    const text = typeof body.text === 'string' ? { length: body.text.length, sha: sha(body.text) } : null;
    return { files, text, note: body.note === undefined ? null : body.note };
}
module.exports = main;
";

/// Bytes which are no text, and differ from one place to the next : what a file of the test is made of.
fn bytes_of(length: usize, seed: u64) -> Vec<u8> {
    let mut state = seed | 1;
    let mut bytes = Vec::with_capacity(length + 8);
    while bytes.len() < length {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        bytes.extend_from_slice(&state.to_le_bytes());
    }
    bytes.truncate(length);
    bytes
}

fn sha(bytes: &[u8]) -> String {
    hex::encode(sha2::Sha256::digest(bytes))
}

/// The boundary of the forms of the test : no file of the test holds it.
const BOUNDARY: &str = "am-uploads-test-0c1f6e2a9b";

/// A form of several parts : its fields, then its files (a field, a name, the bytes).
fn form_of(fields: &[(&str, &str)], files: &[(&str, &str, &[u8])]) -> Vec<u8> {
    let mut form = Vec::new();
    for (name, value) in fields {
        form.extend(
            format!("--{BOUNDARY}\r\ncontent-disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").bytes(),
        );
    }
    for (field, name, content) in files {
        form.extend(
            format!(
                "--{BOUNDARY}\r\ncontent-disposition: form-data; name=\"{field}\"; filename=\"{name}\"\r\ncontent-type: application/octet-stream\r\n\r\n"
            )
            .bytes(),
        );
        form.extend_from_slice(content);
        form.extend(b"\r\n");
    }
    form.extend(format!("--{BOUNDARY}--\r\n").bytes());
    form
}

/// How a body goes : as one piece which says its length, or in pieces which do not (`transfer-encoding: chunked`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sent {
    Whole,
    InPieces,
}

/// The status and the answer of a request for the custom API `name` of the account `api_path`.
async fn call(port: u16, api_path: &str, name: &str, kind: &str, body: Vec<u8>, sent: Sent) -> (u16, Value) {
    let client: Client<HttpConnector, BoxBody<Bytes, std::convert::Infallible>> =
        Client::builder(TokioExecutor::new()).build_http();
    let body = match sent {
        Sent::Whole => Full::new(Bytes::from(body)).boxed(),
        Sent::InPieces => {
            let pieces: Vec<Result<http_body::Frame<Bytes>, std::convert::Infallible>> = body
                .chunks(256 * 1024)
                .map(|piece| Ok(http_body::Frame::data(Bytes::copy_from_slice(piece))))
                .collect();
            StreamBody::new(futures_util::stream::iter(pieces)).boxed()
        }
    };
    let request = http::Request::builder()
        .method(Method::POST)
        .uri(format!("http://127.0.0.1:{port}/api/custom-api/{api_path}/{name}"))
        .header("content-type", kind)
        .body(body)
        .expect("a request");
    let response = client.request(request).await.expect("the server answers");
    let status = response.status().as_u16();
    let bytes = response.into_body().collect().await.expect("a body").to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or_else(|_| json!(String::from_utf8_lossy(&bytes))))
}

/// The status and the answer of a request which says it sends a body of `length` bytes, and sends none of it : a body
/// longer than a limit is refused before a byte of it is read. (One which sent all of it might find its connection
/// closed while it still sends : the server throws away no more than a part of what is too long, then answers.)
async fn said_too_long(port: u16, api_path: &str, name: &str, kind: &str, length: usize) -> (u16, Value) {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    let mut stream =
        tokio::net::TcpStream::connect(("127.0.0.1", port)).await.expect("the server takes the connection");
    let head = format!(
        "POST /api/custom-api/{api_path}/{name} HTTP/1.1\r\nhost: test\r\ncontent-type: {kind}\r\ncontent-length: {length}\r\n\r\n"
    );
    stream.write_all(head.as_bytes()).await.expect("the head is sent");
    let mut answer = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(30), stream.read_to_end(&mut answer)).await;
    let answer = String::from_utf8_lossy(&answer).into_owned();
    let (head, body) = answer.split_once("\r\n\r\n").unwrap_or((answer.as_str(), ""));
    assert!(head.contains("\r\nconnection: close"), "the connection ends with the answer : {head}");
    let status = head.split(' ').nth(1).and_then(|status| status.parse().ok()).unwrap_or(0);
    (status, serde_json::from_str(body).unwrap_or_else(|_| json!(body)))
}

/// The answer of a custom API once it answers : the first call of a runtime waits for the image of its sandboxes.
async fn first_answer(port: u16, api_path: &str, name: &str) -> Value {
    let started = Instant::now();
    loop {
        let (status, said) = call(port, api_path, name, "application/json", b"{}".to_vec(), Sent::Whole).await;
        if status == 200 {
            return said;
        }
        assert!(started.elapsed() < FIRST_CALL, "{name} did not answer in time : {status} {}", short(&said));
        eprintln!("{name} : {status} {}", short(&said));
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}

/// The files of the folder of the uploads, the ones in the folders of the accounts too.
fn files_in(folder: &std::path::Path) -> Vec<String> {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.path().is_dir() {
            names.extend(files_in(&entry.path()).into_iter().map(|inside| format!("{name}/{inside}")));
        } else {
            names.push(name);
        }
    }
    names.sort();
    names
}

/// Whether a program answers `--version` on this machine.
fn on_this_machine(program: &str) -> bool {
    std::process::Command::new(program).arg("--version").output().is_ok_and(|output| output.status.success())
}

/// The refusal of a body longer than the limit (`FST_ERR_CTP_BODY_TOO_LARGE`, as the Node.js backend answers it).
fn is_too_large(status: u16, answer: &Value) -> bool {
    status == 500 && answer["errors"][0]["code"] == json!("FST_ERR_CTP_BODY_TOO_LARGE")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn large_files_and_bodies_reach_the_code_whole_in_a_sandbox_and_on_the_machine_of_the_server() {
    if !on_this_machine("node") {
        eprintln!("Node.js is not on this machine : skipped");
        return;
    }
    let (body_limit, upload_limit) = (BODY_LIMIT.to_string(), UPLOAD_LIMIT.to_string());
    let settings = [
        IMAGES,
        ("am__bodyLimit", body_limit.as_str()),
        ("am__uploadLimit", upload_limit.as_str()),
        ("am__uploadMaxFiles", "4"),
    ];
    let Some(mut installation) = Installation::start("uploads", &settings).await else { return };
    let admin = installation.first_admin().await;
    let (user, api_path) =
        (admin["_id"].as_str().expect("an id").to_owned(), admin["apiPath"].as_str().expect("a path").to_owned());
    let port = installation.port;
    let uploads = installation.folder.path().join("app").join("uploads");

    // The same code, in a sandbox and on the machine of the server.
    let apis = [("up_js_sandbox", "typescript", JAVASCRIPT, false), ("up_js_native", "typescript", JAVASCRIPT, true)];
    for (name, language, code, native) in apis {
        let more = if native { "runOnNativeProcess: true," } else { "" };
        let api = json!({ "user": user, "apiDocs": "", "functionBasicInfo": info(name, more), "functionCode": code, "codeLanguage": language });
        installation.panel.data(Method::POST, "/api/sites/functions", Some(&api)).await;
    }
    for (name, _, _, _) in apis {
        let first = first_answer(port, &api_path, name).await;
        assert_eq!(first["data"]["files"], json!([]), "{name} : {}", short(&first));
    }

    // A file far longer than a body may be, of bytes which are no text, and one with a name which is no ASCII.
    let large = bytes_of(64 * MIB + 13, 7);
    let small = "Grüße, 世界 ! \r\n--not the boundary\r\n".as_bytes().to_vec();
    let form = form_of(
        &[("note", "a field beside the files")],
        &[("files", "large.bin", &large), ("files1", "résumé 世界.txt", &small)],
    );
    assert!(form.len() > BODY_LIMIT && form.len() < UPLOAD_LIMIT);
    let kind = format!("multipart/form-data; boundary={BOUNDARY}");
    let host_uploads = std::fs::canonicalize(&uploads).unwrap_or_else(|_| uploads.clone());
    for (name, _, _, native) in apis {
        for sent in [Sent::Whole, Sent::InPieces] {
            let (status, answer) = call(port, &api_path, name, &kind, form.clone(), sent).await;
            assert_eq!(status, 200, "{name} {sent:?} : {}", short(&answer));
            let data = &answer["data"];
            assert_eq!(data["note"], json!("a field beside the files"), "{name} {sent:?}");
            let files = data["files"].as_array().cloned().unwrap_or_default();
            assert_eq!(files.len(), 2, "{name} {sent:?} : {}", short(data));
            for (file, (field, original, content)) in
                files.iter().zip([("files", "large.bin", &large), ("files1", "résumé 世界.txt", &small)])
            {
                let said = |key: &str| file[key].as_str().unwrap_or_default().to_owned();
                assert_eq!((said("field"), said("originalname")), (field.to_owned(), original.to_owned()), "{name}");
                assert_eq!(file["size"], json!(content.len()), "{name} {original}");
                assert_eq!(file["bytes"], json!(content.len()), "{name} {original} : every byte read");
                // Byte for byte, at its path and at its destination with its name.
                assert_eq!(said("sha"), sha(content), "{name} {sent:?} {original} : read at {}", said("path"));
                assert_eq!(said("shaOfDestination"), sha(content), "{name} {sent:?} {original}");
                let filename = said("filename");
                assert!(filename.len() == 32 && filename.bytes().all(|byte| byte.is_ascii_hexdigit()), "{filename}");
                if native {
                    // On the machine of the server : the file where the server wrote it.
                    let path = std::path::PathBuf::from(said("path"));
                    let real = std::fs::canonicalize(&path).expect("the file of the form");
                    assert_eq!(real, host_uploads.join(&filename), "{name} {original}");
                    assert_eq!(std::fs::canonicalize(said("destination")).ok(), Some(host_uploads.clone()), "{name}");
                } else {
                    // In a container : where the container sees the folder of the uploads of its account, and in the
                    // folder its code works in.
                    assert_eq!(said("path"), format!("/opt/am/work/uploads/{filename}"), "{name} {original}");
                    assert_eq!(said("destination"), "/opt/am/work/uploads", "{name} {original}");
                    assert_eq!(said("shaByName"), sha(content), "{name} {original} : as uploads/{filename}");
                }
                // The file is in the folder of the uploads of the server, whole : in the one of the account when a
                // sandbox reads it, and nowhere else.
                let wanted = if native { filename.clone() } else { format!("{user}/{filename}") };
                assert!(std::fs::read(uploads.join(&wanted)).expect("in the folder of the uploads") == *content);
                std::fs::remove_file(uploads.join(&wanted)).expect("the file of the form");
                assert!(!files_in(&uploads).iter().any(|left| left.contains(&filename)), "{name} {original}");
            }
        }
    }

    // A body as long as `bodyLimit` reaches the code whole, said or sent in pieces ; one byte more is refused before
    // the code runs.
    let wrapping = r#"{"text":""}"#.len();
    let text: String = bytes_of(BODY_LIMIT - wrapping, 11).iter().map(|byte| char::from(b'a' + byte % 26)).collect();
    let body = format!(r#"{{"text":"{text}"}}"#).into_bytes();
    assert_eq!(body.len(), BODY_LIMIT);
    for (name, _, _, _) in apis {
        for sent in [Sent::Whole, Sent::InPieces] {
            let (status, answer) = call(port, &api_path, name, "application/json", body.clone(), sent).await;
            assert_eq!(status, 200, "{name} {sent:?} : {}", short(&answer));
            assert_eq!(
                answer["data"]["text"],
                json!({ "length": text.len(), "sha": sha(text.as_bytes()) }),
                "{name} {sent:?}"
            );
        }
    }
    let (status, answer) = said_too_long(port, &api_path, "up_js_sandbox", "application/json", BODY_LIMIT + 1).await;
    assert!(is_too_large(status, &answer), "{status} {}", short(&answer));
    let mut longer = body.clone();
    longer.insert(9, b'a');
    let (status, answer) =
        call(port, &api_path, "up_js_sandbox", "application/json", longer.clone(), Sent::InPieces).await;
    assert!(is_too_large(status, &answer), "{status} {}", short(&answer));

    // A form longer than a form may be is refused, said or found while it arrives, and nothing of it is left.
    assert_eq!(files_in(&uploads), Vec::<String>::new());
    let (status, answer) = said_too_long(port, &api_path, "up_js_native", &kind, UPLOAD_LIMIT + 1).await;
    assert!(is_too_large(status, &answer), "{status} {}", short(&answer));
    assert_eq!(files_in(&uploads), Vec::<String>::new());
    let too_long = form_of(&[], &[("files", "too-long.bin", &bytes_of(UPLOAD_LIMIT, 5))]);
    let (status, answer) = call(port, &api_path, "up_js_native", &kind, too_long, Sent::InPieces).await;
    assert!(is_too_large(status, &answer), "{status} {}", short(&answer));
    assert_eq!(files_in(&uploads), Vec::<String>::new(), "a form refused while it arrives leaves no file");

    // A request answered before any code of its API ran leaves no file behind : no such API, a caller who may not
    // call it, an API which takes no files.
    let closed = info("up_closed", "fileUpload: { enable: false },");
    let api = json!({ "user": user, "apiDocs": "", "functionBasicInfo": closed, "functionCode": JAVASCRIPT, "codeLanguage": "typescript" });
    installation.panel.data(Method::POST, "/api/sites/functions", Some(&api)).await;
    let guarded = info("up_guarded", "").replace("IS_PUBLIC", "TOKEN_ACCESS");
    let api = json!({ "user": user, "apiDocs": "", "functionBasicInfo": guarded, "functionCode": JAVASCRIPT, "codeLanguage": "typescript" });
    installation.panel.data(Method::POST, "/api/sites/functions", Some(&api)).await;
    let form = form_of(&[], &[("files", "a.bin", &bytes_of(3 * MIB, 3))]);
    for (name, wanted) in [("no_such_api", 404), ("up_guarded", 401), ("up_closed", 400)] {
        let (status, answer) = call(port, &api_path, name, &kind, form.clone(), Sent::Whole).await;
        assert_eq!(status, wanted, "{name} : {}", short(&answer));
        assert_eq!(files_in(&uploads), Vec::<String>::new(), "{name} : {}", short(&answer));
    }

    installation.end().await;
}
