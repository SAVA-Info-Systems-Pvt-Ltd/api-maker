//! The files which are sent to the APIs of one account are no business of another one, whose code runs on the same server :
//! each sandbox sees the folder of the uploads of its own account, and what its code names there (a file it answers with,
//! a file of a call of another server) is looked for in that folder and nowhere else.
//!
//! Ann gets a file by a form. Bob's code tries every way to it which there is, with the name of the file and the id of
//! Ann's account in its hands. Then Ann's own code works with it as any code does with a file.
//!
//! The test needs what a server needs (`tests/common`) : it does nothing without it. The first call of a runtime in a
//! sandbox builds the image of its sandboxes.

#![allow(clippy::expect_used, reason = "a test says what it expects")]
#![allow(clippy::print_stderr, reason = "says what a call answered while it waited")]

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use http::Method;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

mod common;

use common::{Installation, Panel, for_the_way, short};

/// The images of the sandboxes of this test are its own (see `separate_sandboxes.rs`).
const IMAGES: (&str, &str) = ("am__sandbox__imageName__sandboxNode", "am/sandbox-uploads-test-node");

/// How long the first call may wait for the image of its sandboxes.
const FIRST_CALL: Duration = Duration::from_secs(1500);

const SECRET: &str = "the letter to Ann, which nobody else may read";

/// The settings of a custom API open to everybody on `/<name>`, with more settings (lines of TypeScript).
fn info(name: &str, more: &str) -> String {
    format!(
        "import * as T from 'types';\nlet customApi: T.ICustomApiSettingsTypes = <any>{{\n    name: '{name}',\n    path: '/{name}',\n    requestMethod: T.ERequestMethod.POST,\n    enableCaching: false,\n    apiAccessType: T.EAPIAccessType.IS_PUBLIC,\n    customApiTimeoutInSeconds: 60,\n    {more}\n}};\nmodule.exports = customApi;\n"
    )
}

/// What Ann's code does with the files of a form : it keeps them, and says where they are.
const TAKES: &str = r"async function main(g) {
    const fs = require('fs');
    const files = (g.req.body && g.req.body.files) || [];
    return files.map((file) => ({ path: file.path, destination: file.destination, filename: file.filename,
        text: fs.readFileSync(file.path, 'utf8'), byName: fs.readFileSync(file.destination + '/' + file.filename, 'utf8') }));
}
module.exports = main;
";

/// Code which reads whatever it is asked for, however it is named, and says what it got.
const LOOKS: &str = r"async function main(g) {
    const fs = require('fs');
    const said = {};
    const tries = (what, work) => { try { said[what] = work(); } catch (e) { said[what] = 'refused: ' + (e.code || e.message); } };
    for (const place of g.req.body.lists || []) tries(place, () => fs.readdirSync(place));
    for (const place of g.req.body.reads || []) tries(place, () => fs.readFileSync(place, 'utf8'));
    for (const [name, to] of Object.entries(g.req.body.links || {})) {
        tries(name, () => { try { fs.unlinkSync(name); } catch (e) { } fs.symlinkSync(to, name); return 'linked'; });
    }
    for (const [name, text] of Object.entries(g.req.body.writes || {})) tries(name, () => { fs.writeFileSync(name, text); return 'written'; });
    return said;
}
module.exports = main;
";

/// Code which answers with what its caller asks for, as an answer of files.
const ANSWERS: &str = r"async function main(g) { return g.req.body; }
module.exports = main;
";

/// Code which sends a file to another server.
const SENDS: &str = r"async function main(g) {
    try { return await g.sys.system.callExternalApi(g.req.body); } catch (e) { return { refused: e && (e.message || JSON.stringify(e)) }; }
}
module.exports = main;
";

/// Another server, on a port of its own : it keeps what it is sent.
async fn other_server() -> (u16, Arc<parking_lot::Mutex<Vec<u8>>>) {
    let listener = tokio::net::TcpListener::bind("0.0.0.0:0").await.expect("a port");
    let port = listener.local_addr().expect("an address").port();
    let came = Arc::new(parking_lot::Mutex::new(Vec::new()));
    let kept = Arc::clone(&came);
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let kept = Arc::clone(&kept);
            tokio::spawn(async move {
                let mut chunk = [0_u8; 4096];
                while let Ok(Ok(read)) = tokio::time::timeout(Duration::from_millis(300), stream.read(&mut chunk)).await
                {
                    if read == 0 {
                        break;
                    }
                    kept.lock().extend_from_slice(&chunk[..read]);
                }
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok").await;
            });
        }
    });
    (port, came)
}

/// A new administrator, made as the panel makes one.
async fn admin(panel: &Panel, name: &str) -> String {
    let body = json!({
        "name": name, "email": format!("{name}@example.com"), "apiPath": name, "userType": "ADMIN", "active": true,
        "password": for_the_way("Password_123456"),
    });
    let made = panel.data(Method::POST, "/api/sites/users", Some(&body)).await;
    made["_id"].as_str().map(str::to_owned).unwrap_or_else(|| panic!("an id : {}", short(&made)))
}

async fn api(panel: &Panel, user: &str, name: &str, code: &str, more: &str) {
    let api = json!({ "user": user, "apiDocs": "", "functionBasicInfo": info(name, more), "functionCode": code, "codeLanguage": "typescript" });
    panel.data(Method::POST, "/api/sites/functions", Some(&api)).await;
}

/// The answer of a custom API as its bytes : an answer of files is no JSON.
async fn raw(port: u16, account: &str, name: &str, body: &Value) -> (u16, Vec<u8>) {
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.expect("the server");
    let body = body.to_string();
    let head = format!(
        "POST /api/custom-api/{account}/{name} HTTP/1.1\r\nhost: test\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(head.as_bytes()).await.expect("sent");
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).await.expect("an answer");
    let status = String::from_utf8_lossy(&answer).split(' ').nth(1).and_then(|status| status.parse().ok()).unwrap_or(0);
    (status, answer)
}

/// Whether some bytes hold a text, as it is or in a zip file (whose files are read then).
fn holds(bytes: &[u8], text: &str) -> bool {
    let within = |bytes: &[u8]| bytes.windows(text.len()).any(|part| part == text.as_bytes());
    if within(bytes) {
        return true;
    }
    let Some(at) = bytes.windows(4).position(|part| part == b"PK\x03\x04") else { return false };
    let folder = tempfile::tempdir().expect("a folder");
    std::fs::write(folder.path().join("a.zip"), &bytes[at..]).expect("a file");
    let listed = std::process::Command::new("unzip").arg("-p").arg(folder.path().join("a.zip")).output();
    within(&listed.expect("unzip").stdout)
}

fn count_in(folder: &Path) -> usize {
    std::fs::read_dir(folder).map_or(0, Iterator::count)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_files_of_an_account_are_read_by_its_own_code_and_by_no_other() {
    let Some(mut installation) = Installation::start("uploads_are_apart", &[IMAGES]).await else { return };
    installation.first_admin().await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    let (panel, port) = (&installation.panel, installation.port);
    let (ann, bob) = (admin(panel, "ann").await, admin(panel, "bob").await);
    api(panel, &ann, "takes", TAKES, "").await;
    api(panel, &ann, "takes_native", TAKES, "runOnNativeProcess: true,").await;
    for user in [&ann, &bob] {
        api(panel, user, "looks", LOOKS, "").await;
        api(panel, user, "answers", ANSWERS, "").await;
        api(panel, user, "sends", SENDS, "").await;
    }
    let ask = |account: &'static str, name: &'static str, body: Value| async move {
        let path = format!("/api/custom-api/{account}/{name}");
        let (status, answer) = panel.ask_with(Method::POST, &path, &[], Some(&body)).await;
        (status, answer)
    };
    let started = Instant::now();
    for account in ["ann", "bob"] {
        loop {
            let (status, said) = ask(account, "looks", json!({ "lists": ["uploads"] })).await;
            if status == 200 {
                assert_eq!(said["data"], json!({ "uploads": [] }), "{account} : {}", short(&said));
                break;
            }
            assert!(started.elapsed() < FIRST_CALL, "no sandbox in time : {status} {}", short(&said));
            eprintln!("{account} : {status} {}", short(&said));
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    }

    // A form brings Ann a file, for her code in a sandbox.
    let (status, taken) = panel.upload_as(None, "/api/custom-api/ann/takes", "letter.txt", SECRET).await;
    assert_eq!(status, 200, "{}", short(&taken));
    let file = &taken["data"][0];
    let name = file["filename"].as_str().expect("a name").to_owned();
    assert_eq!((&file["text"], &file["byName"]), (&json!(SECRET), &json!(SECRET)), "{}", short(&taken));
    assert_eq!(file["path"], json!(format!("/opt/am/work/uploads/{name}")));
    // And one for her code on the machine of the server, which finds it where such code looks for it.
    let (status, native) = panel.upload_as(None, "/api/custom-api/ann/takes_native", "note.txt", SECRET).await;
    assert_eq!(status, 200, "{}", short(&native));
    let native_name = native["data"][0]["filename"].as_str().expect("a name").to_owned();
    assert_eq!(native["data"][0]["byName"], json!(SECRET), "{}", short(&native));

    let uploads = installation.folder.path().join("app").join("uploads");
    let (own, of_bob) = (uploads.join(&ann), uploads.join(&bob));
    assert_eq!(std::fs::read_to_string(own.join(&name)).expect("the file"), SECRET);
    assert_eq!(std::fs::read_to_string(uploads.join(&native_name)).expect("the file"), SECRET);

    // What Bob's code sees : nothing, wherever it looks and however it names the file.
    let folders = ["uploads", "/opt/am/work/uploads", "/usr/src/app/uploads"];
    let names = [
        name.clone(),
        native_name.clone(),
        format!("{ann}/{name}"),
        format!("../{ann}/{name}"),
        format!("../{native_name}"),
    ];
    let mut reads: Vec<String> =
        folders.iter().flat_map(|folder| names.iter().map(move |name| format!("{folder}/{name}"))).collect();
    reads.extend([own.join(&name).display().to_string(), uploads.join(&native_name).display().to_string()]);
    let (status, seen) = ask("bob", "looks", json!({ "lists": folders, "reads": reads })).await;
    assert_eq!(status, 200, "{}", short(&seen));
    assert!(!seen.to_string().contains(SECRET), "{seen}");
    for folder in folders {
        assert_eq!(seen["data"][folder], json!([]), "{folder} : {seen}");
    }
    for place in &reads {
        assert!(
            seen["data"][place].as_str().is_some_and(|said| said.starts_with("refused: ENOENT")),
            "{place} : {seen}"
        );
    }

    // What the server sends for Bob's code : his files, and neither what he names nor what a link of his leads to.
    let links = json!({ "links": {
        "uploads/over": format!("../{ann}/{name}"), "uploads/up": format!("../{native_name}"), "uploads/folder": format!("../{ann}"),
        "uploads/whole": own.join(&name).display().to_string(), "uploads/root": "/", "uploads/env": "/etc/passwd",
    }, "writes": { "uploads/mine.txt": "of Bob" } });
    let (status, linked) = ask("bob", "looks", links).await;
    assert_eq!(status, 200, "{}", short(&linked));
    assert_eq!(linked["data"]["uploads/mine.txt"], json!("written"), "{linked}");
    let mut places = names.to_vec();
    places.extend(["over", "up", "folder", "whole", "root", "env"].map(str::to_owned));
    places.extend([format!("folder/{name}"), "root/etc/passwd".to_owned(), own.join(&name).display().to_string()]);
    for place in &places {
        for body in [
            json!({ "__am__downloadFilePath": place }),
            json!({ "__am__downloadFileOrFolderPaths": [place, "mine.txt"], "__am__downloadFolderFileName": "a.zip" }),
        ] {
            let (status, answer) = raw(port, "bob", "answers", &body).await;
            assert!(!holds(&answer, SECRET) && !holds(&answer, "root:"), "{place} : {status} {body}");
        }
    }
    // What he may send goes out : his own file, which is removed then, and nothing else is.
    ask("bob", "looks", json!({ "writes": { "uploads/mine.txt": "of Bob" } })).await;
    let (status, answer) = raw(port, "bob", "answers", &json!({ "__am__downloadFilePath": "mine.txt" })).await;
    assert!(status == 200 && holds(&answer, "of Bob"), "{status}");
    let cleanup = json!({ "__am__downloadFileOrFolderPaths": ["mine.txt"], "__am__cleanupFileOrFolderPaths": [
        format!("../{ann}/{name}"), format!("folder/{name}"), "folder", "../", "", format!("../{native_name}"), "up",
    ] });
    let (status, _) = raw(port, "bob", "answers", &cleanup).await;
    assert_eq!(status, 200);
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(std::fs::read_to_string(own.join(&name)).expect("Ann's file is still there"), SECRET);
    assert_eq!(std::fs::read_to_string(uploads.join(&native_name)).expect("and the other one"), SECRET);

    // A call of another server sends no file of hers either, whoever makes the call : his code, the server for him.
    let (other, came) = other_server().await;
    for place in &places {
        for url in [format!("http://host.docker.internal:{other}/"), format!("http://127.0.0.1:{other}/")] {
            let call = json!({ "url": url, "method": "POST", "bodyType": "binary", "body": { "file": place }, "timeout": 5000 });
            ask("bob", "sends", call.clone()).await;
            panel.ask(Method::POST, "/api/system-api/bob/call-external-api", Some(&call)).await;
        }
    }
    assert!(!holds(&came.lock(), SECRET), "the other server was sent the file of Ann");
    // Nor is anything written where a link of his leads.
    for place in ["over", "folder/new.txt", "up", "root/tmp/am-uploads-are-apart.txt", &format!("../{ann}/{name}")] {
        let call = json!({ "url": format!("http://127.0.0.1:{other}/"), "download": place });
        panel.ask(Method::POST, "/api/system-api/bob/call-external-api", Some(&call)).await;
    }
    assert_eq!(std::fs::read_to_string(own.join(&name)).expect("Ann's file is as it was"), SECRET);
    assert_eq!(count_in(&own), 1, "nothing came into her folder");
    assert!(!Path::new("/tmp/am-uploads-are-apart.txt").exists());

    // Ann's code works with her file as with any : it reads it, sends it on, answers with it.
    let (_, seen) = ask("ann", "looks", json!({ "lists": folders, "reads": [format!("uploads/{name}")] })).await;
    assert_eq!(seen["data"][format!("uploads/{name}")], json!(SECRET), "{seen}");
    assert_eq!(seen["data"]["/usr/src/app/uploads"], json!([name]), "{seen}");
    came.lock().clear();
    let call = json!({ "url": format!("http://host.docker.internal:{other}/"), "method": "POST", "bodyType": "binary", "body": { "file": name } });
    let (_, sent) = ask("ann", "sends", call).await;
    assert!(holds(&came.lock(), SECRET), "her code sends her file : {}", short(&sent));
    came.lock().clear();
    let call = json!({ "url": format!("http://127.0.0.1:{other}/"), "method": "POST", "bodyType": "binary", "body": { "file": name } });
    let (status, sent) = panel.ask(Method::POST, "/api/system-api/ann/call-external-api", Some(&call)).await;
    assert!(holds(&came.lock(), SECRET), "the server sends it for her : {status} {}", short(&sent));
    let (status, answer) = raw(port, "ann", "answers", &json!({ "__am__downloadFilePath": name })).await;
    assert!(status == 200 && holds(&answer, SECRET), "{status}");
    let until = Instant::now() + Duration::from_secs(20);
    while own.join(&name).exists() {
        assert!(Instant::now() < until, "what went out is removed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(of_bob.is_dir());
    installation.end().await;
}
