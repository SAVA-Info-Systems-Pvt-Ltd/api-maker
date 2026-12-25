//! The languages of the native code, through a whole server : what the Sandbox Settings ask and save, and what the
//! server does with it. The account lists the languages and the releases of a publisher, saves the versions it wants
//! with its admin user (what can not be installed is refused in words), the server installs them from the publisher
//! into its folder of native languages, the native code of the account runs on the server's own program until the
//! account chooses its version, then on that version, and a version nobody wants any more leaves the server. The
//! languages go to the branch of the account with its admin user, and come back with a pull : the server installs
//! the versions of the branch as soon as the pull is over.
//!
//! The publisher is one of each test, which serves what nodejs.org serves : its index, its checksums, and builds whose
//! `node` says its version and starts the Node.js of this machine. The tests need what a server needs
//! (`tests/common`), Node.js and git on this machine : they do nothing without them.

#![allow(clippy::expect_used, reason = "a test says what it expects")]
#![allow(clippy::print_stderr, reason = "says why the test did nothing, and what a call answered while it waited")]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use http::Method;
use http_body_util::{BodyExt as _, Full};
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use serde_json::{Value, json};
use sha2::Digest as _;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

mod common;

use common::{Installation, TOKEN, for_the_way, git, seeded_repository, serve_git, short};

/// The images of the sandboxes of this test are its own (see `separate_sandboxes.rs`).
const IMAGES: (&str, &str) = ("am__sandbox__imageName__sandboxNode", "am/sandbox-native-languages-test-node");
/// The version the publisher of the test publishes.
const VERSION: &str = "99.8.0";

/// The program of a name on the PATH of this process, as the system names it.
fn program_of_this_machine(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|folder| folder.join(name))
        .find(|file| file.is_file())
        .and_then(|file| std::fs::canonicalize(file).ok())
}

/// The key of the build of a version for this machine in the index of nodejs.org, and the name of its archive.
fn build_of_this_machine(version: &str) -> (String, String) {
    let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
    if cfg!(target_os = "macos") {
        (format!("osx-{arch}-tar"), format!("node-v{version}-darwin-{arch}.tar.gz"))
    } else {
        (format!("linux-{arch}"), format!("node-v{version}-linux-{arch}.tar.gz"))
    }
}

/// The archive of a build : `bin/node` says the version of the build, and runs the Node.js of this machine with a
/// variable which tells the build apart.
fn archive(node: &Path, version: &str) -> Vec<u8> {
    let script = format!(
        "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo v{version}; exit 0; fi\nAM_TEST_BUILD={version} exec '{}' \"$@\"\n",
        node.display()
    );
    let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
    let mut header = tar::Header::new_gnu();
    header.set_mode(0o755);
    header.set_size(u64::try_from(script.len()).expect("small"));
    header.set_entry_type(tar::EntryType::Regular);
    builder.append_data(&mut header, format!("node-v{version}/bin/node"), script.as_bytes()).expect("a file");
    builder.into_inner().expect("written").finish().expect("compressed")
}

/// What nodejs.org serves of these versions for this machine : its index, the checksums and the archive of each.
fn published(node: &Path, versions: &[&str]) -> HashMap<String, Vec<u8>> {
    let mut answers = HashMap::new();
    let mut index = Vec::new();
    for version in versions {
        let (key, file) = build_of_this_machine(version);
        let built = archive(node, version);
        index.push(format!(r#"{{"version":"v{version}","date":"2026-10-27","files":["{key}"],"lts":"Testing"}}"#));
        let sums = format!("{}  {file}\n", hex::encode(sha2::Sha256::digest(&built)));
        answers.insert(format!("/node/v{version}/SHASUMS256.txt"), sums.into_bytes());
        answers.insert(format!("/node/v{version}/{file}"), built);
    }
    answers.insert("/node/index.json".to_owned(), format!("[{}]", index.join(",")).into_bytes());
    answers
}

/// The folder a build of a version is installed in.
fn home_of(folder: &Path, version: &str) -> PathBuf {
    let os = if cfg!(target_os = "macos") { "darwin" } else { "linux" };
    let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
    folder.join("node").join(format!("{version}-{os}-{arch}"))
}

/// A publisher of this test on a port of this machine : what it answers at each path.
async fn publisher(answers: HashMap<String, Vec<u8>>) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let base = format!("http://{}", listener.local_addr().expect("an address"));
    let answers = Arc::new(answers);
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let answers = Arc::clone(&answers);
            tokio::spawn(async move {
                let mut request = Vec::new();
                let mut buffer = [0_u8; 4096];
                while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                    let Ok(read) = stream.read(&mut buffer).await else { return };
                    if read == 0 {
                        return;
                    }
                    request.extend_from_slice(&buffer[..read]);
                }
                let text = String::from_utf8_lossy(&request).into_owned();
                let mut words = text.split_whitespace();
                let (method, path) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
                let (status, body) = answers.get(path).map_or((404, b"not found".to_vec()), |body| (200, body.clone()));
                let head =
                    format!("HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(head.as_bytes()).await;
                if method != "HEAD" {
                    let _ = stream.write_all(&body).await;
                }
                let _ = stream.shutdown().await;
            });
        }
    });
    base
}

/// The settings of a custom API open to everybody on `/<name>` which runs on the native process.
fn info(name: &str) -> String {
    format!(
        "import * as T from 'types';\nlet customApi: T.ICustomApiSettingsTypes = <any>{{\n    name: '{name}',\n    path: '/{name}',\n    requestMethod: T.ERequestMethod.POST,\n    enableCaching: false,\n    apiAccessType: T.EAPIAccessType.IS_PUBLIC,\n    runOnNativeProcess: true,\n}};\nmodule.exports = customApi;\n"
    )
}

/// Code which says what runs it.
const CODE: &str = "async function main(g) {\n    return { build: process.env.AM_TEST_BUILD || null, first: process.env.PATH.split(require('path').delimiter)[0] };\n}\nmodule.exports = main;\n";

/// A call of a custom API by nobody.
async fn call(port: u16, api_path: &str, name: &str) -> (u16, Value) {
    let client: Client<HttpConnector, Full<Bytes>> = Client::builder(TokioExecutor::new()).build_http();
    let request = http::Request::builder()
        .method(Method::POST)
        .uri(format!("http://127.0.0.1:{port}/api/custom-api/{api_path}/{name}"))
        .header("content-type", "application/json")
        .body(Full::new(Bytes::from_static(b"{}")))
        .expect("a request");
    let response = client.request(request).await.expect("the server answers");
    let status = response.status().as_u16();
    let bytes = response.into_body().collect().await.expect("a body").to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

/// The users a new installation is made with : the test signs in as its admin.
const DEFAULT_USERS: &str = include_str!("../../am-core/assets/standalone/default-users.json");

/// The token of the admin a new installation is made with, signed in with its password (the token of the process
/// stands for the captcha).
async fn admin_token(installation: &Installation) -> String {
    let users: Value = serde_json::from_str(DEFAULT_USERS).expect("the default users");
    let admin = users
        .as_array()
        .and_then(|users| users.iter().find(|user| user["userType"] == json!("ADMIN")))
        .cloned()
        .expect("an admin");
    let body = json!({ "email": admin["email"], "password": for_the_way(admin["password"].as_str().expect("a password")), "captcha": TOKEN });
    let (status, answer) = installation.panel.ask_as(None, Method::POST, "/api/sites/users/login", Some(&body)).await;
    assert_eq!(status, 200, "{}", short(&answer));
    answer["data"]["accessToken"].as_str().map(str::to_owned).unwrap_or_else(|| panic!("a token : {}", short(&answer)))
}

/// What a page of the Sandbox Settings answers the admin.
async fn page(installation: &Installation, token: &str, path: &str) -> Value {
    let (status, mut answer) = installation.panel.ask_as(Some(token), Method::GET, path, None).await;
    assert!(status == 200 && answer["success"] == json!(true), "{path} : {status} {}", short(&answer));
    answer["data"].take()
}

/// What this server says of the languages on it, once `until` holds.
async fn board_when(installation: &mut Installation, token: &str, until: impl Fn(&Value) -> bool) -> Value {
    board_within(installation, token, Duration::from_secs(120), until).await
}

/// [`board_when`], within `patience`.
async fn board_within(
    installation: &mut Installation,
    token: &str,
    patience: Duration,
    until: impl Fn(&Value) -> bool,
) -> Value {
    let started = Instant::now();
    loop {
        let overview = page(installation, token, "/api/sites/sandbox/native-languages").await;
        let server = overview["server"].as_str().unwrap_or_default().to_owned();
        let board = overview["servers"][&server].clone();
        if until(&board) {
            return overview;
        }
        assert!(started.elapsed() < patience, "the server did not get there : {}", short(&board));
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

/// Whether a server has the build of a version of Node.js.
fn has(board: &Value, version: &str) -> bool {
    board["installed"]
        .as_array()
        .is_some_and(|builds| builds.iter().any(|build| build["id"] == "node" && build["version"] == version))
}

fn has_build(board: &Value) -> bool {
    has(board, VERSION)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_account_installs_its_version_of_a_language_and_its_native_code_runs_on_it() {
    let Some(node) = program_of_this_machine("node") else {
        eprintln!("Node.js is not on this machine : skipped");
        return;
    };
    let base = publisher(published(&node, &[VERSION])).await;
    let languages = tempfile::tempdir().expect("a folder");
    let folder = languages.path().join("__native_languages_installed");
    let folder_text = folder.display().to_string();
    let more =
        [IMAGES, ("AM_NATIVE_LANGUAGES_SOURCES", base.as_str()), ("AM_NATIVE_LANGUAGES_FOLDER", folder_text.as_str())];
    let Some(mut installation) = Installation::start("native_languages", &more).await else { return };
    let admin = installation.first_admin().await;
    let (user, api_path) =
        (admin["_id"].as_str().expect("an id").to_owned(), admin["apiPath"].as_str().expect("a path").to_owned());
    let port = installation.port;
    let token = admin_token(&installation).await;

    // The languages, what the account chose (nothing yet), and the server with its folder.
    let overview = page(&installation, &token, "/api/sites/sandbox/native-languages").await;
    let ids: Vec<&str> = overview["languages"]
        .as_array()
        .expect("the languages")
        .iter()
        .filter_map(|language| language["id"].as_str())
        .collect();
    assert_eq!(ids, ["node", "bun", "deno"]);
    assert_eq!(overview["chosen"], json!({}));
    assert_eq!(overview["folder"], json!(folder_text));
    // The releases of the publisher, for the platform of the server : read again from it, since the releases are kept
    // on the Redis the tests share and the other test of this file may have kept the ones of its own publisher there.
    let releases =
        page(&installation, &token, "/api/sites/sandbox/native-languages/releases?language=node&refresh=true").await;
    assert_eq!(releases["releases"][0]["version"], json!(VERSION), "{}", short(&releases));
    assert_eq!(releases["releases"][0]["tags"], json!(["LTS"]));

    // What can not be installed is refused before anything is saved.
    let refused = |sent: Value| {
        let (installation, user) = (&installation, user.clone());
        async move {
            installation
                .panel
                .ask(
                    Method::PUT,
                    &format!("/api/sites/users/{user}"),
                    Some(&json!({ "settings.nativeLanguages": sent })),
                )
                .await
        }
    };
    let (status, said) = refused(json!({ "node": { "versions": ["18.20.0"] } })).await;
    assert_eq!(status, 400, "{}", short(&said));
    assert!(said.to_string().contains("Node.js 18.20.0 is too old"), "{}", short(&said));
    let (status, said) = refused(json!({ "node": { "versions": [VERSION], "use": "22.1.0" } })).await;
    assert_eq!(status, 400, "{}", short(&said));
    assert!(said.to_string().contains("install Node.js 22.1.0 first"), "{}", short(&said));

    // The account installs its version : the server installs it from the publisher, into its folder.
    installation
        .panel
        .data(
            Method::PUT,
            &format!("/api/sites/users/{user}"),
            Some(&json!({ "settings.nativeLanguages": { "node": { "versions": [VERSION], "use": "" } } })),
        )
        .await;
    let overview = board_when(&mut installation, &token, has_build).await;
    assert_eq!(overview["chosen"], json!({ "node": { "versions": [VERSION], "use": "" } }));
    let home = home_of(&folder, VERSION);
    assert!(home.join("bin/node").is_file() && home.join(".am-language.json").is_file(), "{}", home.display());

    // Its native code runs on the server's own Node.js until the account chooses its version.
    let body = json!({ "user": user, "apiDocs": "", "functionBasicInfo": info("which_node"), "functionCode": CODE, "codeLanguage": "typescript" });
    installation.panel.data(Method::POST, "/api/sites/functions", Some(&body)).await;
    let (status, own) = call(port, &api_path, "which_node").await;
    assert_eq!(status, 200, "{}", short(&own));
    assert_eq!(own["data"]["build"], Value::Null, "{}", short(&own));
    installation
        .panel
        .data(
            Method::PUT,
            &format!("/api/sites/users/{user}"),
            Some(&json!({ "settings.nativeLanguages": { "node": { "versions": [VERSION], "use": VERSION } } })),
        )
        .await;
    let (status, chosen) = call(port, &api_path, "which_node").await;
    assert_eq!(status, 200, "{}", short(&chosen));
    assert_eq!(chosen["data"]["build"], json!(VERSION), "{}", short(&chosen));
    assert_eq!(
        std::fs::canonicalize(chosen["data"]["first"].as_str().unwrap_or_default()).ok(),
        std::fs::canonicalize(home.join("bin")).ok(),
        "the folder of the build first on the PATH of its runner : {}",
        short(&chosen)
    );

    // Nobody wants it any more : its runner ends, and it leaves the server.
    installation
        .panel
        .data(Method::PUT, &format!("/api/sites/users/{user}"), Some(&json!({ "settings.nativeLanguages": {} })))
        .await;
    board_when(&mut installation, &token, |board| !has_build(board)).await;
    assert!(!home.exists(), "{}", home.display());
    let (status, back) = call(port, &api_path, "which_node").await;
    assert_eq!((status, &back["data"]["build"]), (200, &Value::Null), "{}", short(&back));
    installation.end().await;
}

/// The versions of [`the_languages_of_an_account_go_to_its_branch_and_come_back_with_a_pull`] : the releases read from
/// a publisher are kept on the Redis the tests share, and the other test publishes [`VERSION`].
const BRANCH_FIRST: &str = "99.12.0";
const BRANCH_NEXT: &str = "99.13.0";

/// The languages the YAML of an admin user holds, as JSON.
fn languages_in(yaml: &str) -> Option<Value> {
    let user = am_value::json::to_string(&am_value::yaml_parse::parse_or_empty(yaml));
    let user: Value = serde_json::from_str(&user).ok()?;
    let languages = user["settings"]["nativeLanguages"].clone();
    (!languages.is_null()).then_some(languages)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_languages_of_an_account_go_to_its_branch_and_come_back_with_a_pull() {
    let Some(node) = program_of_this_machine("node") else {
        eprintln!("Node.js is not on this machine : skipped");
        return;
    };
    let base = publisher(published(&node, &[BRANCH_FIRST, BRANCH_NEXT])).await;
    let languages = tempfile::tempdir().expect("a folder");
    let folder = languages.path().join("__native_languages_installed");
    let folder_text = folder.display().to_string();
    let more =
        [IMAGES, ("AM_NATIVE_LANGUAGES_SOURCES", base.as_str()), ("AM_NATIVE_LANGUAGES_FOLDER", folder_text.as_str())];
    let Some(mut installation) = Installation::start("native_languages_git", &more).await else { return };
    let served = seeded_repository(installation.folder.path());
    let bare = served.join("account.git");
    let git_port = serve_git(served).await;
    let admin = installation.first_admin().await;
    let (user, api_path) =
        (admin["_id"].as_str().expect("an id").to_owned(), admin["apiPath"].as_str().expect("a path").to_owned());
    let port = installation.port;
    let token = admin_token(&installation).await;
    let url = format!("http://tester:secret@127.0.0.1:{git_port}/account.git");
    let person = format!("/api/sites/users/{user}");
    let git_of_account = json!({ "gitUrlWithCredentials": for_the_way(&url), "gitBranch": "main" });
    installation.panel.data(Method::PUT, &person, Some(&git_of_account)).await;

    // The account installs a version, and its native code runs on it.
    let first = json!({ "node": { "versions": [BRANCH_FIRST], "use": BRANCH_FIRST } });
    installation.panel.data(Method::PUT, &person, Some(&json!({ "settings.nativeLanguages": first }))).await;
    board_when(&mut installation, &token, |board| has(board, BRANCH_FIRST)).await;
    let body = json!({ "user": user, "apiDocs": "", "functionBasicInfo": info("which_node"), "functionCode": CODE, "codeLanguage": "typescript" });
    installation.panel.data(Method::POST, "/api/sites/functions", Some(&body)).await;
    let (status, ran) = call(port, &api_path, "which_node").await;
    assert_eq!((status, &ran["data"]["build"]), (200, &json!(BRANCH_FIRST)), "{}", short(&ran));

    // A commit writes them with the admin user.
    let commit = json!({ "commitMessage": "the languages", "commitItems": [] });
    let (status, pushed) = installation.panel.git(&api_path, "commit-changes-to-branch", &commit).await;
    assert!(status == 200 && pushed["data"]["ok"] == json!(true), "{}", short(&pushed));
    let committed = git(&bare, &["show", "main:src/admin_user/data.yaml"]);
    assert_eq!(languages_in(&committed), Some(first), "{committed}");

    // Somebody else chooses another version in the branch, and runs the code of the account on it.
    let root = installation.folder.path().to_path_buf();
    git(&root, &["clone", bare.to_str().expect("a path"), "work"]);
    let file = root.join("work/src/admin_user/data.yaml");
    let text = std::fs::read_to_string(&file).expect("the file of the admin user");
    assert!(text.contains(BRANCH_FIRST), "{text}");
    std::fs::write(&file, text.replace(BRANCH_FIRST, BRANCH_NEXT)).expect("written");
    let work = root.join("work");
    git(&work, &["-c", "user.name=Other", "-c", "user.email=other@example.com", "commit", "-am", "Node.js 99.13"]);
    git(&work, &["push", "origin", "main"]);

    // The pull saves them, and the server installs the version of the branch as soon as the pull is over (not at its
    // look of every minute) ; the version the branch does not have leaves it.
    let (status, pulled) = installation.panel.git(&api_path, "sync-branch", &json!({ "syncMode": "SYNC_ALL" })).await;
    assert!(status == 200 && pulled["data"] == json!(true), "the pull : {status} {}", short(&pulled));
    let overview =
        board_within(&mut installation, &token, Duration::from_secs(20), |board| has(board, BRANCH_NEXT)).await;
    assert_eq!(overview["chosen"], json!({ "node": { "versions": [BRANCH_NEXT], "use": BRANCH_NEXT } }));
    board_when(&mut installation, &token, |board| !has(board, BRANCH_FIRST)).await;
    assert!(!home_of(&folder, BRANCH_FIRST).exists());

    // The native code of the account runs on the version of the branch.
    let (status, ran) = call(port, &api_path, "which_node").await;
    assert_eq!((status, &ran["data"]["build"]), (200, &json!(BRANCH_NEXT)), "{}", short(&ran));
    assert_eq!(
        std::fs::canonicalize(ran["data"]["first"].as_str().unwrap_or_default()).ok(),
        std::fs::canonicalize(home_of(&folder, BRANCH_NEXT).join("bin")).ok(),
        "{}",
        short(&ran)
    );
    installation.end().await;
}
