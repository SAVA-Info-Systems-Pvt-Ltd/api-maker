//! The languages of the native code, without the internet : a publisher of this process serves what the official ones
//! serve (their listings, their checksums, their archives), and builds whose program is a script which says its
//! version. What the official publishers serve today is checked by the gated test of `am-server`
//! (`AM_TEST_NATIVE_LANGUAGES_LIVE`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bson::{Bson, doc};
use sha2::Digest as _;

use super::catalog::Platform;
use super::sources::{self, Asset, Endpoints, Format, Release};
use super::store::{Progress, Store};
use super::*;

/// A folder of the test, removed when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("am-core-languages-{name}-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&folder).expect("a folder");
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// An answer of the publisher : its status, its headers and its body.
type Answer = (u16, Vec<(String, String)>, Vec<u8>);

/// A publisher on a port of this machine : what it answers at each path, and the paths it was asked for.
struct Publisher {
    base: String,
    asked: Arc<parking_lot::Mutex<Vec<String>>>,
    _task: crate::background::Kept,
}

async fn publisher(answers: HashMap<String, Answer>) -> Publisher {
    publisher_with(move |_| answers).await
}

/// A publisher whose answers name its own address.
async fn publisher_with(make: impl FnOnce(&str) -> HashMap<String, Answer>) -> Publisher {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let base = format!("http://{}", listener.local_addr().expect("an address"));
    let asked = Arc::new(parking_lot::Mutex::new(Vec::new()));
    let answers = Arc::new(make(&base));
    let seen = Arc::clone(&asked);
    let task = crate::background::Kept::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let (answers, seen) = (Arc::clone(&answers), Arc::clone(&seen));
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
                let text = String::from_utf8_lossy(&request);
                let mut words = text.split_whitespace();
                let (method, path) =
                    (words.next().unwrap_or_default().to_owned(), words.next().unwrap_or_default().to_owned());
                seen.lock().push(format!("{method} {path}"));
                let (status, headers, body) =
                    answers.get(&path).cloned().unwrap_or((404, Vec::new(), b"not found".to_vec()));
                let mut head =
                    format!("HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n", body.len());
                for (name, value) in headers {
                    head.push_str(&format!("{name}: {value}\r\n"));
                }
                head.push_str("\r\n");
                let _ = stream.write_all(head.as_bytes()).await;
                if method != "HEAD" {
                    let _ = stream.write_all(&body).await;
                }
                let _ = stream.shutdown().await;
            });
        }
    });
    Publisher { base, asked, _task: task }
}

fn ok(body: impl Into<Vec<u8>>) -> Answer {
    (200, Vec::new(), body.into())
}

fn sha256(bytes: &[u8]) -> String {
    hex::encode(sha2::Sha256::digest(bytes))
}

/// A tar archive compressed with gzip of files below a first folder : `(path, text, runs)`.
fn tar_gz(top: &str, files: &[(&str, &str, bool)]) -> Vec<u8> {
    let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
    for (path, text, runs) in files {
        let mut header = tar::Header::new_gnu();
        header.set_mode(if *runs { 0o755 } else { 0o644 });
        header.set_size(u64::try_from(text.len()).expect("small"));
        header.set_entry_type(tar::EntryType::Regular);
        let name = if top.is_empty() { (*path).to_owned() } else { format!("{top}/{path}") };
        builder.append_data(&mut header, name, text.as_bytes()).expect("a file");
    }
    builder.into_inner().expect("written").finish().expect("compressed")
}

/// The platform of this machine : the builds of the tests are made for it, their program is a script of sh.
fn here() -> Platform {
    Platform::this().expect("a platform of the languages")
}

/// A release of Node.js whose one archive is at `url`.
fn release_of(version: &str, url: &str, sha: Option<String>) -> Release {
    Release {
        id: "node".to_owned(),
        version: version.to_owned(),
        line: version::line("node", version),
        date: String::new(),
        tags: Vec::new(),
        assets: vec![Asset {
            name: "node.tar.gz".to_owned(),
            url: url.to_owned(),
            format: Format::TarGz,
            sha256: sha,
            size: None,
            strip: 1,
        }],
        baseline: None,
        from: "nodejs.org".to_owned(),
        note: String::new(),
        recommended: false,
        download_bytes: 0,
        disk_bytes: 0,
        estimated: false,
        checksum: String::new(),
    }
}

/// A program of Node.js which says a version, and the folder of its packages.
fn node_build(says: &str) -> Vec<u8> {
    tar_gz(
        "node-v",
        &[
            ("bin/node", &format!("#!/bin/sh\necho v{says}\n"), true),
            ("lib/node_modules/npm/package.json", "{}", false),
        ],
    )
}

fn no_report() -> store::Report {
    Arc::new(|_: Progress| {})
}

#[cfg(unix)]
#[tokio::test]
async fn a_release_is_downloaded_checked_unpacked_run_once_and_recorded() {
    let archive = node_build("99.1.0");
    let sum = sha256(&archive);
    // The publisher sends the archive somewhere else first, as GitHub does.
    let answers = HashMap::from([
        (
            "/dist/node.tar.gz".to_owned(),
            (302, vec![("location".to_owned(), "/files/node.tar.gz".to_owned())], Vec::new()),
        ),
        ("/files/node.tar.gz".to_owned(), ok(archive.clone())),
    ]);
    let publisher = publisher(answers).await;
    let folder = Folder::new("install");
    let store = Store::new(folder.0.join(FOLDER));
    let release = release_of("99.1.0", &format!("{}/dist/node.tar.gz", publisher.base), Some(sum));
    let reported: Arc<parking_lot::Mutex<Vec<Progress>>> = Arc::default();
    let seen = Arc::clone(&reported);
    let report: store::Report = Arc::new(move |progress: Progress| seen.lock().push(progress));

    let build = store.install(&release, here(), report).await.expect("installed");

    let home = store.folder_of("node", "99.1.0", here());
    assert_eq!(build.home, home);
    assert_eq!(home, folder.0.join(FOLDER).join("node").join(format!("99.1.0-{}", here())));
    assert!(home.join("bin/node").is_file() && home.join(store::RECORD).is_file());
    assert_eq!(build.said, "v99.1.0");
    assert!(build.checked && build.bytes > 0);
    assert_eq!(build.urls, [format!("{}/dist/node.tar.gz", publisher.base)]);
    // What it reported : the download, then the unpacking, then the check.
    let stages: Vec<String> = reported.lock().iter().map(|progress| progress.stage.clone()).collect();
    assert!(stages.first().is_some_and(|stage| stage == "download"), "{stages:?}");
    assert!(stages.contains(&"unpack".to_owned()) && stages.last().is_some_and(|stage| stage == "check"), "{stages:?}");
    // It is found again, listed, and nothing of the download is left.
    assert_eq!(store.get("node", "99.1.0", here()).map(|build| build.version), Some("99.1.0".to_owned()));
    assert_eq!(store.list(here()).len(), 1);
    assert!(!folder.0.join(FOLDER).join(".downloads").join(format!("node-99.1.0-{}", here())).exists());
    // Installed again : nothing is downloaded.
    let before = publisher.asked.lock().len();
    store.install(&release, here(), no_report()).await.expect("there already");
    assert_eq!(publisher.asked.lock().len(), before);
    // The runners are started with its folders first on their PATH.
    let toolchain = toolchain_of(&build, here());
    assert_eq!(toolchain.key, "node 99.1.0");
    assert_eq!(toolchain.label, "Node.js 99.1.0");
    assert_eq!(toolchain.paths, [home.join("bin")]);
    assert_eq!(toolchain.program("node"), Some(home.join("bin/node")));
    // Removed : its folder goes, and so does the folder of the language once it has no build left.
    assert!(store.remove("node", "99.1.0", here()).await.expect("removed"));
    assert!(!home.exists() && !folder.0.join(FOLDER).join("node").exists());
    assert!(store.get("node", "99.1.0", here()).is_none());
    assert!(!store.remove("node", "99.1.0", here()).await.expect("nothing to remove"));
}

#[cfg(unix)]
#[tokio::test]
async fn a_build_which_is_not_the_one_published_is_never_installed() {
    let archive = node_build("99.2.0");
    let answers = HashMap::from([
        ("/node.tar.gz".to_owned(), ok(archive.clone())),
        ("/liar.tar.gz".to_owned(), ok(node_build("98.0.0"))),
        ("/empty.tar.gz".to_owned(), ok(tar_gz("x", &[("README", "nothing", false)]))),
    ]);
    let publisher = publisher(answers).await;
    let folder = Folder::new("refused");
    let store = Store::new(folder.0.join(FOLDER));
    let address = |path: &str| format!("{}{path}", publisher.base);

    // Another checksum : refused, and the file which was downloaded is not kept.
    let wrong = release_of("99.2.0", &address("/node.tar.gz"), Some("0".repeat(64)));
    let said = store.install(&wrong, here(), no_report()).await.expect_err("refused");
    assert!(said.contains("is not the file its publisher published"), "{said}");
    assert!(store.get("node", "99.2.0", here()).is_none());
    // A program which says another version.
    let liar = release_of("99.3.0", &address("/liar.tar.gz"), None);
    let said = store.install(&liar, here(), no_report()).await.expect_err("refused");
    assert!(said.contains("it is not the version which was downloaded"), "{said}");
    // An archive without the program of the language.
    let empty = release_of("99.4.0", &address("/empty.tar.gz"), None);
    let said = store.install(&empty, here(), no_report()).await.expect_err("refused");
    assert!(said.contains("has no bin/node"), "{said}");
    // A file the publisher does not have.
    let missing = release_of("99.5.0", &address("/missing.tar.gz"), None);
    let said = store.install(&missing, here(), no_report()).await.expect_err("refused");
    assert!(said.contains("answered 404"), "{said}");
    // Nothing of them is a build, nothing half done is left.
    assert!(store.list(here()).is_empty());
    let left: Vec<String> = std::fs::read_dir(folder.0.join(FOLDER).join("node"))
        .map(|entries| entries.flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn what_an_admin_chose_is_read_and_what_a_save_sends_is_checked() {
    let user = doc! { "settings": { "nativeLanguages": {
        "node": { "versions": ["24.11.1", " 22.21.0 ", "../bad"], "use": "24.11.1" },
        "bun": { "versions": ["1.3.1"], "use": "" },
        "cobol": { "versions": ["1.0"] },
    } } };
    let chosen = chosen_of(&user);
    assert_eq!(chosen.len(), 2);
    assert_eq!(
        chosen["node"],
        Chosen { versions: vec!["24.11.1".to_owned(), "22.21.0".to_owned()], using: "24.11.1".to_owned() }
    );
    assert_eq!(chosen["bun"].using, "");
    assert!(chosen_of(&doc! {}).is_empty());

    let refused = |sent: Bson| refusal(&sent);
    assert_eq!(refused(Bson::Null), None);
    assert_eq!(
        refused(bson::bson!({ "node": { "versions": ["24.11.1"], "use": "24.11.1" }, "bun": { "versions": [] } })),
        None
    );
    let said = |sent: Bson| refusal(&sent).unwrap_or_default();
    assert!(said(bson::bson!("node")).contains("is an object"));
    assert!(said(bson::bson!({ "tinygo": { "versions": ["0.40.0"] } })).contains("'tinygo' is no language"));
    assert!(said(bson::bson!({ "node": { "versions": ["18.20.0"] } })).contains("Node.js 18.20.0 is too old"));
    assert!(said(bson::bson!({ "node": { "versions": ["25.0.0-rc.1"] } })).contains("is no released version"));
    assert!(said(bson::bson!({ "node": { "versions": ["24.1.0", "24.1.0"] } })).contains("listed twice"));
    assert!(
        said(bson::bson!({ "node": { "versions": ["24.1.0"], "use": "22.1.0" } }))
            .contains("install Node.js 22.1.0 first")
    );
    let many: Vec<Bson> = (0..=MOST_VERSIONS).map(|minor| Bson::String(format!("24.{minor}.0"))).collect();
    assert!(said(bson::bson!({ "node": { "versions": many } })).contains("At most"));
    // What a save sends : in the settings, or as a path.
    assert!(sent_in(&doc! { "settings.nativeLanguages": { "node": {} } }).is_some());
    assert!(sent_in(&doc! { "settings": { "nativeLanguages": { "node": {} } } }).is_some());
    assert!(sent_in(&doc! { "settings": { "sandbox": {} } }).is_none());
}

#[test]
fn the_builds_live_where_every_version_of_api_maker_finds_them() {
    let root = Path::new("/srv/api_maker");
    // A folder of one's own, or the package of a release unpacked : next to the program.
    assert_eq!(folder_beside(Path::new("/opt/am/api_maker_be"), root), Path::new("/opt/am").join(FOLDER));
    // The package of npm : its folder in node_modules goes with each update, the folder the server runs in stays.
    assert_eq!(
        folder_beside(Path::new("/home/me/app/node_modules/api-maker-linux-x64/api_maker_be"), root),
        root.join(FOLDER)
    );
}

// ───────────────────────────── the publishers ─────────────────────────────

/// Every publisher of the official sites, as this process serves them : `<base>/<publisher>/…`.
fn official(base: &str) -> Endpoints {
    Endpoints::below(base)
}

#[tokio::test]
async fn the_releases_of_node_are_read_from_its_index_and_its_checksums() {
    let index = r#"[
        {"version":"v26.1.0","date":"2026-10-20","files":["linux-x64","osx-arm64-tar","win-x64-zip"],"lts":false},
        {"version":"v24.11.1","date":"2026-10-14","files":["linux-x64","osx-arm64-tar"],"lts":"Krypton"},
        {"version":"v24.11.0","date":"2026-10-01","files":["linux-x64","osx-arm64-tar"],"lts":"Krypton"},
        {"version":"v25.0.0-rc.1","date":"2026-09-01","files":["linux-x64"],"lts":false},
        {"version":"v18.20.0","date":"2024-03-01","files":["linux-x64"],"lts":"Hydrogen"}
    ]"#;
    let sums = format!(
        "{}  node-v24.11.1-linux-x64.tar.gz\n{}  node-v24.11.1-darwin-arm64.tar.gz\n",
        "a".repeat(64),
        "b".repeat(64)
    );
    let publisher = publisher(HashMap::from([
        ("/node/index.json".to_owned(), ok(index)),
        ("/node/v24.11.1/SHASUMS256.txt".to_owned(), ok(sums)),
    ]))
    .await;
    let endpoints = official(&publisher.base);
    let linux = Platform::parse("linux-x64").expect("a platform");
    let list = sources::releases(&endpoints, "node", linux).await.expect("listed");
    let versions: Vec<&str> = list.iter().map(|release| release.version.as_str()).collect();
    // No pre-release, nothing older than the oldest version API Maker runs.
    assert_eq!(versions, ["26.1.0", "24.11.1", "24.11.0"]);
    let lts = &list[1];
    assert_eq!(lts.tags, ["LTS"]);
    assert!(lts.recommended, "the newest of the line of the sandboxes");
    assert_eq!(lts.assets[0].url, format!("{}/node/v24.11.1/node-v24.11.1-linux-x64.tar.gz", publisher.base));
    assert!(lts.estimated && lts.download_bytes > 0);
    // Its checksum is read at the install, from SHASUMS256.txt : the list says it will be checked.
    assert_eq!(lts.checksum, "SHA-256");
    let resolved = sources::resolve(&endpoints, lts.clone()).await.expect("resolved");
    assert_eq!(resolved.assets[0].sha256.as_deref(), Some("a".repeat(64).as_str()));
    // macOS has its own archive ; Windows a zip, for the versions which have one.
    let mac = Platform::parse("darwin-arm64").expect("a platform");
    let of_mac = sources::releases(&endpoints, "node", mac).await.expect("listed");
    assert!(of_mac[1].assets[0].name.ends_with("darwin-arm64.tar.gz"));
    let windows = Platform::parse("windows-x64").expect("a platform");
    let of_windows = sources::releases(&endpoints, "node", windows).await.expect("listed");
    assert_eq!(of_windows.len(), 1);
    assert_eq!(
        (of_windows[0].assets[0].format, of_windows[0].assets[0].name.as_str()),
        (Format::Zip, "node-v26.1.0-win-x64.zip")
    );
}

#[tokio::test]
async fn the_releases_on_github_are_read_with_their_checksums() {
    let hash = "e".repeat(64);
    let bun = format!(
        r#"[{{"tag_name":"bun-v1.3.1","draft":false,"prerelease":false,"published_at":"2026-10-10T00:00:00Z","assets":[
            {{"name":"bun-linux-x64.zip","size":31000000,"digest":"sha256:{hash}","browser_download_url":"https://github.com/oven-sh/bun/releases/download/bun-v1.3.1/bun-linux-x64.zip"}},
            {{"name":"bun-linux-x64-baseline.zip","size":31000000,"digest":"sha256:{hash}","browser_download_url":"https://github.com/b.zip"}}]}},
            {{"tag_name":"bun-v1.4.0-canary","draft":false,"prerelease":true,"assets":[]}}]"#
    );
    let deno = format!(
        r#"[{{"tag_name":"v2.9.9","draft":false,"prerelease":false,"published_at":"2026-12-07T00:00:00Z","assets":[
            {{"name":"deno-x86_64-unknown-linux-gnu.zip","size":46000000,"digest":"sha256:{hash}","browser_download_url":"https://github.com/denoland/deno/releases/download/v2.9.9/deno-x86_64-unknown-linux-gnu.zip"}},
            {{"name":"denort-x86_64-unknown-linux-gnu.zip","size":1,"digest":"sha256:{hash}","browser_download_url":"https://github.com/d.zip"}}]}},
            {{"tag_name":"v2.9.8","draft":false,"prerelease":false,"published_at":"2026-10-21T00:00:00Z","assets":[
            {{"name":"deno-x86_64-unknown-linux-gnu.zip","size":46000000,"browser_download_url":"https://github.com/without-a-checksum.zip"}}]}},
            {{"tag_name":"v2.6.0","draft":false,"prerelease":false,"published_at":"2025-12-10T00:00:00Z","assets":[
            {{"name":"deno-x86_64-unknown-linux-gnu.zip","size":46000000,"digest":"sha256:{hash}","browser_download_url":"https://github.com/older.zip"}}]}}]"#
    );
    let main = publisher(HashMap::from([
        ("/github/repos/oven-sh/bun/releases?per_page=30".to_owned(), ok(bun)),
        ("/github/repos/denoland/deno/releases?per_page=40".to_owned(), ok(deno)),
    ]))
    .await;
    let endpoints = official(&main.base);
    let linux = Platform::parse("linux-x64").expect("a platform");

    let bun = sources::releases(&endpoints, "bun", linux).await.expect("listed");
    assert_eq!(bun.len(), 1);
    assert_eq!(bun[0].version, "1.3.1");
    assert_eq!(bun[0].assets[0].sha256.as_deref(), Some(hash.as_str()));
    assert!(bun[0].baseline.is_some(), "the build for processors without AVX2");

    // Deno : the build of the program alone, with a checksum, and of a version code runs on.
    let deno = sources::releases(&endpoints, "deno", linux).await.expect("listed");
    assert_eq!(deno.iter().map(|release| release.version.as_str()).collect::<Vec<_>>(), ["2.9.9"]);
    assert_eq!((deno[0].assets[0].name.as_str(), deno[0].assets[0].strip), ("deno-x86_64-unknown-linux-gnu.zip", 0));
    assert!(deno[0].recommended && deno[0].is_checked());
}

/// The key of the build of Node.js of a platform in the index of nodejs.org, and the name of its file.
fn node_files(platform: Platform, version: &str) -> (String, String) {
    let arch = platform.arch_name();
    match platform.os {
        catalog::Os::Mac => (format!("osx-{arch}-tar"), format!("node-v{version}-darwin-{arch}.tar.gz")),
        catalog::Os::Windows => (format!("win-{arch}-zip"), format!("node-v{version}-win-{arch}.zip")),
        catalog::Os::Linux => (format!("linux-{arch}"), format!("node-v{version}-linux-{arch}.tar.gz")),
    }
}

#[cfg(unix)]
#[tokio::test]
async fn a_version_an_admin_runs_on_is_installed_when_the_server_lacks_it_and_waited_for() {
    let platform = here();
    let version = "99.6.0";
    let archive = node_build(version);
    let (key, file) = node_files(platform, version);
    let index = format!(r#"[{{"version":"v{version}","date":"2026-10-27","files":["{key}"],"lts":false}}]"#);
    let sums = format!("{}  {file}\n", sha256(&archive));
    let publisher = publisher(HashMap::from([
        ("/node/index.json".to_owned(), ok(index)),
        (format!("/node/v{version}/SHASUMS256.txt"), ok(sums)),
        (format!("/node/v{version}/{file}"), ok(archive)),
    ]))
    .await;
    let folder = Folder::new("ready");
    let languages = Arc::new(Languages::new(folder.0.join(FOLDER), official(&publisher.base)));
    let toolchain = languages.ready("node", version, Duration::from_secs(60)).await.expect("installed and ready");
    assert_eq!(toolchain.key, format!("node {version}"));
    let program = toolchain.program("node").expect("its program");
    let said = std::process::Command::new(&program).output().expect("it runs");
    assert_eq!(String::from_utf8_lossy(&said.stdout).trim(), format!("v{version}"));
    // A version nobody publishes : what failed is said, and said again without another try for a while.
    let said = languages.ready("node", "99.7.0", Duration::from_secs(60)).await.expect_err("not published");
    assert!(
        said.contains("Node.js 99.7.0 could not be installed on this server") && said.contains("is not published"),
        "{said}"
    );
    let asked = publisher.asked.lock().len();
    let again = languages.ready("node", "99.7.0", Duration::from_secs(60)).await.expect_err("still not");
    assert!(again.contains("could not be installed"), "{again}");
    assert_eq!(publisher.asked.lock().len(), asked, "no other try for a while");
    // Once its failure is forgotten, it is tried again.
    languages.forget_failure("node", "99.7.0");
    let _ = languages.ready("node", "99.7.0", Duration::from_secs(60)).await;
    assert!(publisher.asked.lock().len() > asked);
}

// ───────────────────────────── every server of an installation ─────────────────────────────

/// The versions the publisher of [`what_an_admin_wants_reaches_every_server_and_leaves_with_it`] publishes : no other
/// test publishes them, since the releases read from a publisher are kept on the Redis the tests share.
const NODE_FIRST: &str = "99.10.0";
const NODE_NEXT: &str = "99.11.0";

/// A publisher of Node.js [`NODE_FIRST`] and [`NODE_NEXT`] (nodejs.org) for this machine, whose programs say their
/// versions.
async fn publisher_of_node() -> Publisher {
    let platform = here();
    publisher_with(|_| {
        let mut answers = HashMap::new();
        let mut index = Vec::new();
        for version in [NODE_FIRST, NODE_NEXT] {
            let (key, file) = node_files(platform, version);
            let archive = node_build(version);
            index.push(format!(r#"{{"version":"v{version}","date":"2026-10-27","files":["{key}"],"lts":false}}"#));
            answers.insert(format!("/node/v{version}/SHASUMS256.txt"), ok(format!("{}  {file}\n", sha256(&archive))));
            answers.insert(format!("/node/v{version}/{file}"), ok(archive));
        }
        answers.insert("/node/index.json".to_owned(), ok(format!("[{}]", index.join(","))));
        answers
    })
    .await
}

/// Saves the languages an admin chose, as the Sandbox Settings save them : on the server `app`.
async fn choose(app: &Arc<App>, admin: &str, languages: bson::Document) {
    let mut call = crate::sites::generic::Call::new(Model::Users, crate::sites::generic::Operation::Change);
    call.id = Some(admin.to_owned());
    call.body = Bson::Document(doc! { "settings.nativeLanguages": languages });
    let answer = crate::sites::generic::run(app, &mut call).await;
    assert!(answer.get("success").is_some_and(am_value::js::value::is_truthy), "the save : {answer}");
}

/// The builds of a server, `(language, version)` : in its folder, and on the board it writes on the Redis of the
/// installation, which the Sandbox Settings of every server read.
async fn builds_of(server: &App) -> (Vec<(String, String)>, Vec<(String, String)>) {
    let pairs = |builds: Vec<Installed>| {
        let mut pairs: Vec<(String, String)> = builds.into_iter().map(|build| (build.id, build.version)).collect();
        pairs.sort();
        pairs
    };
    let on_disk = pairs(server.native_languages.store().list(here()));
    let board = crate::kv::get(server, &format!("{BOARD_PREFIX}{}", server.server.id))
        .await
        .and_then(|text| serde_json::from_str::<Board>(&text).ok());
    (on_disk, pairs(board.map(|board| board.installed).unwrap_or_default()))
}

/// Waits until every server has the builds `wanted`, and says so.
async fn every_server_has(servers: &[&Arc<App>], wanted: &[(&str, &str)]) {
    let wanted: Vec<(String, String)> =
        wanted.iter().map(|(id, version)| ((*id).to_owned(), (*version).to_owned())).collect();
    let started = std::time::Instant::now();
    loop {
        let mut seen = Vec::new();
        for server in servers {
            seen.push((server.server.id.clone(), builds_of(server).await));
        }
        if seen.iter().all(|(_, (on_disk, on_board))| *on_disk == wanted && *on_board == wanted) {
            return;
        }
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "the servers did not get to {wanted:?} : (on the disk, on the board) {seen:?}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Two servers of one installation, each with its folder of languages : a version an admin adds, changes and removes
/// is installed and removed on both, on the word of the server where it was saved. Neither looks by itself during the
/// test ([`LOOK_EVERY`]), and the second never hears that the admin user changed (no events of its cache run here) :
/// what it installs, it was told, and read from the database itself.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_an_admin_wants_reaches_every_server_and_leaves_with_it() {
    let publisher = publisher_of_node().await;
    let folders = Folder::new("servers");
    let (first_folder, second_folder) = (
        folders.0.join("first").join(FOLDER).display().to_string(),
        folders.0.join("second").join(FOLDER).display().to_string(),
    );
    let more = [
        ("uniqueServerId", "native-languages-first"),
        (FOLDER_VARIABLE, first_folder.as_str()),
        (SOURCES_VARIABLE, publisher.base.as_str()),
    ];
    let Some((first, _first_root)) = crate::testing::installation_with("native_languages_servers", &more).await else {
        return;
    };
    let (second, _second_root) = crate::testing::another_server(
        &first,
        &[("uniqueServerId", "native-languages-second"), (FOLDER_VARIABLE, second_folder.as_str())],
    )
    .await;
    let servers = [&first, &second];
    // What an earlier run read of its publisher (at another address), and the boards its servers wrote, are not used.
    let boards: Vec<String> = servers.iter().map(|server| format!("{BOARD_PREFIX}{}", server.server.id)).collect();
    let releases: Vec<String> = ["node"].iter().map(|id| format!("{RELEASES_PREFIX}{id}:{}", here())).collect();
    let earlier: Vec<&str> = boards.iter().chain(&releases).map(String::as_str).collect();
    crate::kv::remove(&first, &earlier).await;
    let admin = crate::testing::person(&first, "ADMIN", "languages@example.com", "the password").await;
    let admin = admin.get_str("_id").expect("an id").to_owned();
    start(&first);
    start(&second);
    // A server writes its board once it listens to what the admins change : what is saved from then on, it hears.
    for (server, board) in servers.iter().zip(&boards) {
        let started = std::time::Instant::now();
        while crate::kv::get(server, board).await.is_none() {
            assert!(started.elapsed() < Duration::from_secs(60), "{} did not start", server.server.id);
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
    every_server_has(&servers, &[]).await;

    // The admin installs a version : every server installs it.
    choose(&first, &admin, doc! { "node": { "versions": [NODE_FIRST], "use": NODE_FIRST } }).await;
    every_server_has(&servers, &[("node", NODE_FIRST)]).await;

    // Another version of Node.js instead : every server installs it, and lets go of the first version.
    choose(&first, &admin, doc! { "node": { "versions": [NODE_NEXT], "use": NODE_NEXT } }).await;
    every_server_has(&servers, &[("node", NODE_NEXT)]).await;
    for server in servers {
        assert!(
            server.native_languages.store().get("node", NODE_FIRST, here()).is_none(),
            "{} kept a version nobody wants",
            server.server.id
        );
    }

    // The admin is removed : what it installed leaves every server.
    let mut call = crate::sites::generic::Call::new(Model::Users, crate::sites::generic::Operation::Remove);
    call.id = Some(admin.clone());
    let answer = crate::sites::generic::run(&first, &mut call).await;
    assert!(answer.get("success").is_some_and(am_value::js::value::is_truthy), "the removal : {answer}");
    every_server_has(&servers, &[]).await;
    crate::testing::drop_database(&first).await;
}
