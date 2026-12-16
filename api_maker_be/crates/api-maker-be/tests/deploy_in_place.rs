//! Deploy API Maker puts a new version in the place of the running one whatever laid the server out and whatever runs
//! it (`am_core::self_update`). The program of this crate is installed the way servers are (a folder of its own with
//! the files of the person next to it ; the installer's layout started by something else than systemd), started by
//! the test the way a supervisor starts it, and sent a package the way the admin panel sends one : pieces of 4 MiB
//! through Redis, then the deployment. The new version takes the place of the running one in the same process : the
//! process the test started keeps running, as the new version, as it keeps running for systemd, PM2, Docker, the
//! `api-maker` command of npm or a terminal. A version which does not start gives its place back.
//!
//! The package holds this very program (its `--version` says the version of the workspace) ; the folder says it runs
//! another version (its `VERSION`, and the `package.json` whose version the server reports), so that the two are told
//! apart.
//!
//! It needs Linux (a server updates itself there only) and a Redis (`AM_TEST_REDIS`, `host:port`) : it does nothing
//! without them. Each server keeps its data in the SQLite file of its own folder. What the server of a test printed is
//! shown when the test fails.

#![allow(clippy::expect_used, reason = "a test says what it expects")]
#![allow(clippy::print_stderr, reason = "says why a test did nothing")]

use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// The program of this crate, as cargo built it for the tests.
const PROGRAM: &str = env!("CARGO_BIN_EXE_api_maker_be");
/// The version the program says.
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The version the folder of a test says it runs.
const OLD: &str = "4.0.0-old.1";
/// The token the servers are started with : the requests of the test are the installation's own.
const TOKEN: &str = "deploy-in-place-token";
/// The bytes of a piece the page sends.
const PIECE: usize = 4 * 1024 * 1024;
/// The type of a form of [`form_of`].
const FORM_KIND: &str = "multipart/form-data; boundary=form";
/// One test at a time : the servers of one Redis are the servers of one installation, and a deployment goes to all of
/// them.
static ONE_AT_A_TIME: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

/// What the machine has to have.
struct Needs {
    redis_host: String,
    redis_port: u16,
}

fn needs(name: &str) -> Option<Needs> {
    if !cfg!(target_os = "linux") {
        eprintln!("a server updates itself on Linux only : skipped");
        return None;
    }
    let Some(redis) = std::env::var("AM_TEST_REDIS").ok().filter(|value| !value.is_empty()) else {
        eprintln!("AM_TEST_REDIS is not set : {name} skipped");
        return None;
    };
    let (host, port) = redis.split_once(':')?;
    Some(Needs { redis_host: host.to_owned(), redis_port: port.parse().ok()? })
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").expect("a port").local_addr().expect("an address").port()
}

/// The settings of a server of a new installation, as its `.env` holds them : API Maker serves its admin panel from
/// `panel`.
fn env_file(needs: &Needs, port: u16, panel: &Path) -> String {
    env_file_of(needs, port, Some(panel))
}

/// The settings of a server of a new installation : with the admin panel API Maker serves itself, or none (a reverse
/// proxy serves it).
fn env_file_of(needs: &Needs, port: u16, panel: Option<&Path>) -> String {
    let panel = panel.map(|panel| (panel, free_port()));
    [
        "am__dataStore=\"sqlite:data/api_maker.db\"".to_owned(),
        format!(
            "am__redisInternal='{{nodes: [{{port: {}, host: \"{}\", pass: \"\"}}]}}'",
            needs.redis_port, needs.redis_host
        ),
        "am__passCommunication=communication-of-the-deploy-test".to_owned(),
        "am__passJWT=jwt-of-the-deploy-test-0123456789abcdef".to_owned(),
        "am__passDBEncryptDecrypt=0123456789abcdef0123456789abcdef".to_owned(),
        format!("am__port={port}"),
        format!("BE_HOST_PORT=http://127.0.0.1:{port}"),
        "am__logs__enableLogs=false".to_owned(),
        // The servers of these tests are one server : a deployment asks no other one.
        "uniqueServerId=AM_DEPLOY_TEST".to_owned(),
        format!("uniqueProcessId=AM_DEPLOY_TEST_{port}"),
        "isMaster=false".to_owned(),
    ]
    .into_iter()
    .chain(panel.into_iter().flat_map(|(panel, panel_port)| {
        [format!("am__adminPanel__folder=\"{}\"", panel.display()), format!("am__adminPanel__port={panel_port}")]
    }))
    .collect::<Vec<_>>()
    .join("\n")
        + "\n"
}

/// Writes a file, its folders made.
fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("made");
    std::fs::write(path, bytes).expect("written");
}

fn text_of(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{} : {error}", path.display()))
}

/// The program of this crate in a folder, as a package puts it there.
fn copy_program(folder: &Path) {
    std::fs::create_dir_all(folder).expect("made");
    std::fs::copy(PROGRAM, folder.join("api_maker_be")).expect("the program copied");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(folder.join("api_maker_be"), std::fs::Permissions::from_mode(0o755)).expect("runs");
    }
}

/// The manifest of npm of a package of API Maker.
fn manifest(version: &str) -> String {
    json!({
        "name": "@sava-info-systems/api-maker-linux-test",
        "version": version,
        "files": ["api_maker_be", "admin-panel", "VERSION", "README.md"],
    })
    .to_string()
}

/// A package of API Maker as a release makes one, `package/` in a `.tgz` : the program of this crate and `files`.
fn package(dir: &Path, name: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
    let stage = dir.join(format!("{name}-stage"));
    copy_program(&stage.join("package"));
    for (path, bytes) in files {
        put(&stage.join("package").join(path), bytes);
    }
    let out = dir.join(format!("{name}.tgz"));
    let packed =
        Command::new("tar").arg("-czf").arg(&out).arg("-C").arg(&stage).arg("package").status().expect("tar runs");
    assert!(packed.success(), "the package is made");
    std::fs::remove_dir_all(&stage).expect("removed");
    std::fs::read(&out).expect("the package")
}

/// A form of several parts : its fields, then a file of bytes (in the field `files`).
fn form_of(fields: &[(&str, &str)], file: Option<(&str, &[u8])>) -> Vec<u8> {
    let mut form = Vec::new();
    for (name, value) in fields {
        form.extend(format!("--form\r\ncontent-disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").bytes());
    }
    if let Some((file_name, content)) = file {
        form.extend(
            format!(
                "--form\r\ncontent-disposition: form-data; name=\"files\"; filename=\"{file_name}\"\r\ncontent-type: application/octet-stream\r\n\r\n"
            )
            .bytes(),
        );
        form.extend_from_slice(content);
        form.extend(b"\r\n");
    }
    form.extend(b"--form--\r\n");
    form
}

/// The status and the answer of a request of the installation : `None` while nothing answers on the port.
fn ask(port: u16, method: &str, path: &str, kind: &str, body: &[u8]) -> Option<(u16, Value)> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    // A deployment waits for the servers : 20 minutes at the most.
    stream.set_read_timeout(Some(Duration::from_secs(25 * 60))).ok()?;
    let head = format!(
        "{method} {path} HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\nauthorization: {TOKEN}\r\ncontent-type: {kind}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).ok()?;
    stream.write_all(body).ok()?;
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).ok()?;
    let end = answer.windows(4).position(|window| window == b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&answer[..end]).to_lowercase();
    let status = head.split_whitespace().nth(1)?.parse().ok()?;
    let mut body = answer[end + 4..].to_vec();
    if head.contains("transfer-encoding: chunked") {
        body = unchunked(&body);
    }
    Some((status, serde_json::from_slice(&body).unwrap_or(Value::Null)))
}

/// The content of a body sent in chunks.
fn unchunked(mut rest: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(line) = rest.windows(2).position(|window| window == b"\r\n") {
        let size = String::from_utf8_lossy(&rest[..line]);
        let size = usize::from_str_radix(size.split(';').next().unwrap_or("0").trim(), 16).unwrap_or(0);
        if size == 0 {
            break;
        }
        let start = line + 2;
        out.extend_from_slice(&rest[start..(start + size).min(rest.len())]);
        rest = &rest[(start + size + 2).min(rest.len())..];
    }
    out
}

/// A server the test started, as a supervisor starts one : its process, its port, the log it prints into.
struct Server {
    child: Child,
    port: u16,
    log: PathBuf,
}

impl Server {
    fn start(program: &Path, args: &[String], cwd: &Path, port: u16, log: &Path) -> Self {
        Self::start_with(program, args, cwd, port, log, &[])
    }

    fn start_with(
        program: &Path,
        args: &[String],
        cwd: &Path,
        port: u16,
        log: &Path,
        variables: &[(&str, &str)],
    ) -> Self {
        let out = std::fs::OpenOptions::new().create(true).append(true).open(log).expect("a log");
        let mut command = Command::new(program);
        command.args(args).current_dir(cwd).env_clear();
        for name in ["PATH", "HOME", "TMPDIR"] {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        command.env("AM_LOG", "info");
        command.envs(variables.iter().copied());
        let child = command
            .stdin(Stdio::null())
            .stdout(out.try_clone().expect("the log twice"))
            .stderr(out)
            .spawn()
            .expect("the server starts");
        Self { child, port, log: log.to_path_buf() }
    }

    /// What the server printed.
    fn said(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }

    /// Waits until `found` finds something, `what` it waits for : the server must keep running all along (the same
    /// process).
    fn wait_for<T>(&mut self, what: &str, patience: Duration, mut found: impl FnMut(&Self) -> Option<T>) -> T {
        let started = Instant::now();
        loop {
            if let Some(found) = found(self) {
                return found;
            }
            if let Ok(Some(status)) = self.child.try_wait() {
                panic!("the server ended ({status}) while the test waited for {what} :\n{}", self.said());
            }
            assert!(
                started.elapsed() < patience,
                "{what} : not within {patience:?}. The server said :\n{}",
                self.said()
            );
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    /// The API path of the root user, once the server made it.
    fn root_path(&mut self) -> String {
        let body = json!({ "find": { "userType": "ROOT" } }).to_string();
        self.wait_for("the root user", Duration::from_secs(180), |server| {
            let (_, found) = ask(server.port, "POST", "/api/sites/users/query", "application/json", body.as_bytes())?;
            found["data"][0]["apiPath"].as_str().map(str::to_owned)
        })
    }

    /// What the server says it is (`get-full-system-information`, this server first) : `None` while it does not
    /// answer.
    fn information(&self, api_path: &str) -> Option<Value> {
        let path = format!("/api/sites/instances/{api_path}/get-full-system-information");
        let (status, answer) = ask(self.port, "GET", &path, "application/json", b"")?;
        (status == 200).then(|| answer["data"][0].clone())
    }

    /// Sends a package as the admin panel sends one, in pieces, then asks for its deployment : the answer of this
    /// server.
    fn deploy(&self, api_path: &str, package: &[u8], deploy_id: &str) -> Value {
        let route = format!("/api/sites/instances/{api_path}/deploy-api-maker?deployId={deploy_id}");
        let pieces: Vec<&[u8]> = package.chunks(PIECE).collect();
        let count = pieces.len().to_string();
        for (at, piece) in pieces.iter().enumerate() {
            let at_text = at.to_string();
            let fields = [("deployId", deploy_id), ("piece", at_text.as_str()), ("pieces", count.as_str())];
            let form = form_of(&fields, Some(("package.tgz", piece)));
            let (status, answer) = ask(self.port, "POST", &route, FORM_KIND, &form).expect("the server answers");
            assert_eq!(status, 200, "piece {at} : {answer}");
        }
        let body = json!({ "deployId": deploy_id, "uploadedPieces": pieces.len(), "uploadedBytes": package.len() });
        let (status, answer) = ask(self.port, "POST", &route, "application/json", body.to_string().as_bytes())
            .expect("the server answers");
        assert_eq!(status, 200, "{answer}\nThe server said :\n{}", self.said());
        let answers = answer["data"].as_array().cloned().unwrap_or_default();
        assert_eq!(answers.len(), 1, "one server : {answer}");
        answers[0].clone()
    }

    /// Asks for the deployment of a version of npm, as the admin panel asks for one : the answer of this server.
    fn deploy_version(&self, api_path: &str, version: &str, deploy_id: &str) -> Value {
        let route = format!("/api/sites/instances/{api_path}/deploy-api-maker");
        let body = json!({ "deployId": deploy_id, "version": version });
        let (status, answer) = ask(self.port, "POST", &route, "application/json", body.to_string().as_bytes())
            .expect("the server answers");
        assert_eq!(status, 200, "{answer}\nThe server said :\n{}", self.said());
        let answers = answer["data"].as_array().cloned().unwrap_or_default();
        assert_eq!(answers.len(), 1, "one server : {answer}");
        answers[0].clone()
    }

    /// Stops the server as a supervisor does (`SIGTERM`), and waits for its end.
    fn stop(mut self) {
        let _ = Command::new("kill").arg("-TERM").arg(self.child.id().to_string()).status();
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(90) {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// When a server started : the start of its process, for a later start to be told apart.
fn started_at(information: &Value) -> i64 {
    information["startedAt"].as_i64().unwrap_or_default()
}

/// The state of the note of the last switch of a folder of the work of the deployments.
fn switch_state(work: &Path) -> Option<String> {
    let note: Value = serde_json::from_slice(&std::fs::read(work.join("switch.json")).ok()?).ok()?;
    note["state"].as_str().map(str::to_owned)
}

/// A folder of one's own (`/root/projects/<name>`) with a version of API Maker in it, which the server runs from :
/// the settings, the notes, the uploads of the person next to the files of the version.
fn folder_of_its_own(root: &Path, needs: &Needs, port: u16) -> PathBuf {
    let folder = root.join("root/projects/sava_api_maker_dev");
    copy_program(&folder);
    put(&folder.join("VERSION"), format!("{OLD}\n").as_bytes());
    put(&folder.join("package.json"), manifest(OLD).as_bytes());
    put(&folder.join("admin-panel/index.html"), b"<html>the panel of the running version</html>");
    // A file of the running version the new one does not have.
    put(&folder.join("AM-BUILD-NAME"), b"0123456789abcdef");
    put(&folder.join(".env"), env_file(needs, port, &folder.join("admin-panel")).as_bytes());
    put(&folder.join("notes.txt"), b"the notes of the person");
    put(&folder.join("uploads/kept.txt"), b"an upload of an API");
    folder
}

#[test]
fn a_folder_of_its_own_takes_the_new_version_in_the_same_process() {
    let _one = ONE_AT_A_TIME.lock();
    let Some(needs) = needs("deploy_folder") else { return };
    let root = tempfile::tempdir().expect("a folder");
    let port = free_port();
    let folder = folder_of_its_own(root.path(), &needs, port);
    let env_before = text_of(&folder.join(".env"));
    // Started in its folder as a service starts it : the settings in `.env` of the folder, the folder its root.
    let mut server = Server::start(
        &folder.join("api_maker_be"),
        &[format!("--ACCESS_TOKEN={TOKEN}")],
        &folder,
        port,
        &root.path().join("server.log"),
    );
    let api_path = server.root_path();
    let before = server
        .wait_for("the information of the server", Duration::from_secs(60), |server| server.information(&api_path));
    assert_eq!(before["version"], json!(OLD), "the version of its package.json : {before}");
    let process = server.child.id();

    let package = package(
        root.path(),
        "new",
        &[
            ("VERSION", format!("{VERSION}\n").as_bytes()),
            ("package.json", manifest(VERSION).as_bytes()),
            ("admin-panel/index.html", b"<html>the panel of the new version</html>"),
            ("README.md", b"# API Maker"),
        ],
    );
    let answer = server.deploy(&api_path, &package, "0a1b2c3d-folder-of-its-own");
    assert_eq!(answer["error"], Value::Null, "{answer}\nThe server said :\n{}", server.said());
    assert_eq!(answer["deployedVersion"], json!(VERSION), "{answer}");

    // The same process starts again as the new version : its package.json says so.
    let after = server.wait_for("the new version", Duration::from_secs(180), |server| {
        server.information(&api_path).filter(|information| information["version"] == json!(VERSION))
    });
    assert!(started_at(&after) > started_at(&before), "a start of its own : {before} {after}");
    assert_eq!(server.child.id(), process);
    assert!(matches!(server.child.try_wait(), Ok(None)), "the process the test started runs, as the new version");
    let work = folder.join(".am-deploy");
    server.wait_for("the switch noted as serving", Duration::from_secs(30), |_| {
        (switch_state(&work).as_deref() == Some("serving")).then_some(())
    });
    // The files of the new version in place, the ones of the person where they were.
    assert_eq!(text_of(&folder.join("VERSION")), format!("{VERSION}\n"));
    assert_eq!(text_of(&folder.join("admin-panel/index.html")), "<html>the panel of the new version</html>");
    assert_eq!(text_of(&folder.join("README.md")), "# API Maker");
    assert!(!folder.join("AM-BUILD-NAME").exists(), "what the new version does not have went with the old one");
    assert_eq!(text_of(&folder.join(".env")), env_before);
    assert_eq!(text_of(&folder.join("notes.txt")), "the notes of the person");
    assert_eq!(text_of(&folder.join("uploads/kept.txt")), "an upload of an API");
    // The way back : the version which ran, whole.
    let previous = work.join("previous");
    assert_eq!(text_of(&previous.join("VERSION")), format!("{OLD}\n"));
    assert_eq!(text_of(&previous.join("AM-BUILD-NAME")), "0123456789abcdef");
    assert!(previous.join("api_maker_be").is_file());
    let said = server.said();
    assert!(said.contains(&format!("Version {VERSION} serves : it took the place of {OLD}.")), "{said}");

    // The same version again : it runs already.
    let again = server.deploy(&api_path, &package, "0a1b2c3d-the-same-again");
    assert!(
        again["error"].as_str().is_some_and(|error| error.contains(&format!("Version {VERSION} runs already"))),
        "{again}"
    );
    server.stop();
}

/// A registry of npm with what a server asks of it, for as long as the test runs : the versions of the package of this
/// machine, and its tarball. Its address.
fn registry_with(tarball: Vec<u8>, version: &'static str, older: &'static str) -> String {
    use sha2::Digest as _;
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = format!("http://{}", listener.local_addr().expect("an address"));
    let integrity = format!("sha512-{}", am_value::base64::encode(&sha2::Sha512::digest(&tarball)));
    let metadata = json!({
        "dist-tags": { "latest": version },
        "versions": {
            version: { "dist": { "tarball": format!("{address}/package.tgz"), "integrity": integrity } },
            older: { "dist": { "tarball": format!("{address}/package.tgz"), "integrity": integrity } },
        },
    })
    .to_string();
    std::thread::spawn(move || {
        for connection in listener.incoming().flatten() {
            let (metadata, tarball) = (metadata.clone(), tarball.clone());
            std::thread::spawn(move || {
                let mut connection = connection;
                let mut asked = Vec::new();
                let mut buffer = [0_u8; 4096];
                while !asked.windows(4).any(|end| end == b"\r\n\r\n") {
                    match connection.read(&mut buffer) {
                        Ok(0) | Err(_) => return,
                        Ok(read) => asked.extend_from_slice(&buffer[..read]),
                    }
                }
                let line = String::from_utf8_lossy(&asked);
                let body = if line.starts_with("GET /package.tgz") { tarball } else { metadata.into_bytes() };
                let head = format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len());
                let _ = connection.write_all(head.as_bytes()).and_then(|()| connection.write_all(&body));
            });
        }
    });
    address
}

#[test]
fn an_engine_webhook_installs_a_version_of_npm_on_the_server_and_says_how_it_went() {
    let _one = ONE_AT_A_TIME.lock();
    let Some(needs) = needs("deploy_webhook") else { return };
    let root = tempfile::tempdir().expect("a folder");
    let port = free_port();
    let folder = folder_of_its_own(root.path(), &needs, port);
    let new_version = package(
        root.path(),
        "new",
        &[
            ("VERSION", format!("{VERSION}\n").as_bytes()),
            ("package.json", manifest(VERSION).as_bytes()),
            ("admin-panel/index.html", b"<html>the panel of the new version</html>"),
        ],
    );
    let registry = registry_with(new_version, VERSION, "1.0.0");
    let mut server = Server::start_with(
        &folder.join("api_maker_be"),
        &[format!("--ACCESS_TOKEN={TOKEN}")],
        &folder,
        port,
        &root.path().join("server.log"),
        &[("npm_config_registry", registry.as_str())],
    );
    let api_path = server.root_path();
    let before = server
        .wait_for("the information of the server", Duration::from_secs(60), |server| server.information(&api_path));
    let process = server.child.id();
    let root_of_installation = {
        let body = json!({ "find": { "apiPath": api_path } }).to_string();
        let (_, found) =
            ask(port, "POST", "/api/sites/users/query", "application/json", body.as_bytes()).expect("an answer");
        found["data"][0]["_id"].as_str().expect("an id").to_owned()
    };

    // The webhook, as the page makes it : its secret encrypted for the way, as a request from outside the channel sends it.
    let secret = "the secret of the pipeline";
    let sent =
        am_crypto::passphrase::encrypt(am_crypto::passphrase::Cipher::Aes, secret, "communication-of-the-deploy-test")
            .expect("encrypted");
    let hook = json!({
        "name": "Release pipeline", "hookUrl": "release_hook", "hookAccessToken": "token_of_the_hook", "hookSecret": sent,
        "user": root_of_installation, "allowDowngrade": false, "allowedIPs": [],
    })
    .to_string();
    let (status, made) =
        ask(port, "POST", "/api/sites/engine-hooks", "application/json", hook.as_bytes()).expect("an answer");
    assert_eq!(status, 200, "{made}");
    assert!(made["data"]["hookSecret"].is_null(), "a secret is never answered : {made}");
    let hook_id = made["data"]["_id"].as_str().expect("an id").to_owned();

    let address = format!("/api/sites/engine-update/{api_path}/release_hook");
    let call = |path: &str, more: Value| {
        let mut body = json!({ "token": "token_of_the_hook", "secret": secret });
        for (name, value) in more.as_object().expect("an object") {
            body[name] = value.clone();
        }
        ask(port, "POST", path, "application/json", body.to_string().as_bytes())
    };

    // What is refused, before anything is asked of the servers.
    let (status, answer) = ask(
        port,
        "POST",
        &address,
        "application/json",
        br#"{"token":"token_of_the_hook","secret":"wrong","version":"latest"}"#,
    )
    .expect("an answer");
    assert_eq!(status, 401, "{answer}");
    let (status, answer) = call(&address, json!({ "version": "9.9.9" })).expect("an answer");
    assert_eq!(status, 400, "{answer}");
    assert!(
        answer["errors"][0]["message"].as_str().is_some_and(|said| said.contains("has no version '9.9.9'")),
        "{answer}"
    );
    let (status, answer) = call(&address, json!({ "version": "1.0.0" })).expect("an answer");
    assert_eq!(status, 403, "this webhook does not downgrade : {answer}");

    // Checked : nothing is installed.
    let (status, answer) = call(&address, json!({ "version": "latest", "dryRun": true })).expect("an answer");
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["data"]["state"], json!("CHECKED"), "{answer}");
    assert_eq!(answer["data"]["version"], json!(VERSION), "latest is the version of the registry : {answer}");
    assert_eq!(answer["data"]["direction"], json!("UPGRADE"), "{answer}");
    assert_eq!(server.information(&api_path).expect("it runs")["version"], json!(OLD));

    // The run : it answers at once, and the same process comes back as the new version.
    let (status, answer) = call(&address, json!({ "version": "latest" })).expect("an answer");
    assert_eq!(status, 200, "{answer}\nThe server said :\n{}", server.said());
    assert_eq!(answer["data"]["state"], json!("RUNNING"), "{answer}");
    let deploy_id = answer["data"]["deployId"].as_str().expect("the name of the run").to_owned();
    let status_of_run = format!("{address}/status");
    let done = server.wait_for("the run to be over", Duration::from_secs(240), |_| {
        let (_, answer) = call(&status_of_run, json!({ "deployId": deploy_id }))?;
        matches!(answer["data"]["state"].as_str(), Some("DONE" | "FAILED")).then_some(answer)
    });
    assert_eq!(done["data"]["state"], json!("DONE"), "{done}\nThe server said :\n{}", server.said());
    assert_eq!(done["data"]["servers"][0]["version"], json!(VERSION), "{done}");
    let after = server.information(&api_path).expect("it runs");
    assert!(started_at(&after) > started_at(&before), "a start of its own");
    assert_eq!(server.child.id(), process, "the same process, as the new version");
    assert_eq!(text_of(&folder.join("VERSION")), format!("{VERSION}\n"));

    // The same version again : nothing to do.
    let (status, answer) = call(&address, json!({ "version": VERSION })).expect("an answer");
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["data"]["state"], json!("UNCHANGED"), "{answer}");

    // What the page shows : every call, the newest first, refused ones too.
    let body = json!({ "hookId": hook_id }).to_string();
    let calls = format!("/api/sites/engine-hooks/{api_path}/recent-calls");
    let (status, answer) = ask(port, "POST", &calls, "application/json", body.as_bytes()).expect("an answer");
    assert_eq!(status, 200, "{answer}");
    let states: Vec<&str> =
        answer["data"].as_array().expect("the calls").iter().filter_map(|call| call["state"].as_str()).collect();
    assert_eq!(states, ["UNCHANGED", "DONE", "CHECKED", "REFUSED", "REFUSED", "REFUSED"], "{answer}");
    server.stop();
}

#[test]
fn a_version_which_does_not_start_gives_its_place_back() {
    let _one = ONE_AT_A_TIME.lock();
    let Some(needs) = needs("deploy_back") else { return };
    let root = tempfile::tempdir().expect("a folder");
    let port = free_port();
    let folder = folder_of_its_own(root.path(), &needs, port);
    let env_before = text_of(&folder.join(".env"));
    let mut server = Server::start(
        &folder.join("api_maker_be"),
        &[format!("--ACCESS_TOKEN={TOKEN}")],
        &folder,
        port,
        &root.path().join("server.log"),
    );
    let api_path = server.root_path();
    let before = server
        .wait_for("the information of the server", Duration::from_secs(60), |server| server.information(&api_path));
    let process = server.child.id();

    // An admin panel without its page : the server the settings name it for can not serve it, so it does not start.
    let package = package(
        root.path(),
        "broken",
        &[
            ("VERSION", format!("{VERSION}\n").as_bytes()),
            ("package.json", manifest(VERSION).as_bytes()),
            ("admin-panel/main.js", b"no index.html"),
        ],
    );
    let answer = server.deploy(&api_path, &package, "0a1b2c3d-it-does-not-start");
    assert_eq!(answer["deployedVersion"], json!(VERSION), "the package is fine : {answer}");

    // It starts, fails, and the version which ran takes its place again, in the same process.
    let work = folder.join(".am-deploy");
    server.wait_for("the switch undone", Duration::from_secs(180), |_| {
        (switch_state(&work).as_deref() == Some("undone")).then_some(())
    });
    let after = server.wait_for("the version which ran", Duration::from_secs(180), |server| {
        server.information(&api_path).filter(|information| started_at(information) > started_at(&before))
    });
    assert_eq!(after["version"], json!(OLD), "{after}");
    assert_eq!(server.child.id(), process);
    assert!(matches!(server.child.try_wait(), Ok(None)), "the process the test started runs, as the version before");
    assert_eq!(text_of(&folder.join("VERSION")), format!("{OLD}\n"));
    assert_eq!(text_of(&folder.join("admin-panel/index.html")), "<html>the panel of the running version</html>");
    assert!(!folder.join("admin-panel/main.js").exists());
    assert_eq!(text_of(&folder.join("AM-BUILD-NAME")), "0123456789abcdef");
    assert_eq!(text_of(&folder.join(".env")), env_before);
    assert_eq!(text_of(&folder.join("notes.txt")), "the notes of the person");
    assert_eq!(text_of(&folder.join("uploads/kept.txt")), "an upload of an API");
    let note: Value = serde_json::from_slice(&std::fs::read(work.join("switch.json")).expect("a note")).expect("JSON");
    let reason = note["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("it did not start") && reason.contains("admin panel"), "{note}");
    let said = server.wait_for("the version which runs again says why", Duration::from_secs(30), |server| {
        let said = server.said();
        said.contains(&format!("The deployment of version {VERSION} was undone")).then_some(said)
    });
    assert!(said.contains(&format!("Version {VERSION} goes back to {OLD}")), "{said}");
    server.stop();
}

#[cfg(unix)]
#[test]
fn the_layout_of_the_installer_run_by_another_than_systemd_moves_current() {
    let _one = ONE_AT_A_TIME.lock();
    let Some(needs) = needs("deploy_releases") else { return };
    let root = tempfile::tempdir().expect("a folder");
    let port = free_port();
    let app_root = root.path().join("root/projects/api_maker");
    let running = app_root.join("releases").join(OLD);
    copy_program(&running);
    put(&running.join("VERSION"), format!("{OLD}\n").as_bytes());
    put(&running.join("admin-panel/index.html"), b"<html>the panel of the running version</html>");
    std::os::unix::fs::symlink(&running, app_root.join("current")).expect("linked");
    put(&app_root.join("notes.txt"), b"the notes of the person");
    let env = root.path().join("root/config/.env");
    put(&env, env_file(&needs, port, &app_root.join("current/admin-panel")).as_bytes());
    // As the unit of the installer starts it, by another than systemd (a terminal, a supervisor of one's own).
    let mut server = Server::start(
        &app_root.join("current/api_maker_be"),
        &[
            format!("--appRoot={}", app_root.display()),
            format!("--envPath={}", env.display()),
            format!("--ACCESS_TOKEN={TOKEN}"),
        ],
        &app_root,
        port,
        &root.path().join("server.log"),
    );
    let api_path = server.root_path();
    let before = server
        .wait_for("the information of the server", Duration::from_secs(60), |server| server.information(&api_path));
    let process = server.child.id();
    let package = package(
        root.path(),
        "new",
        &[
            ("VERSION", format!("{VERSION}\n").as_bytes()),
            ("admin-panel/index.html", b"<html>the panel of the new version</html>"),
        ],
    );
    let answer = server.deploy(&api_path, &package, "0a1b2c3d-the-installer-s-layout");
    assert_eq!(answer["error"], Value::Null, "{answer}\nThe server said :\n{}", server.said());
    let work = app_root.join(".am-deploy");
    server.wait_for("the switch noted as serving", Duration::from_secs(180), |_| {
        (switch_state(&work).as_deref() == Some("serving")).then_some(())
    });
    let after = server.wait_for("the new version", Duration::from_secs(60), |server| {
        server.information(&api_path).filter(|information| started_at(information) > started_at(&before))
    });
    assert!(started_at(&after) > started_at(&before));
    assert_eq!(server.child.id(), process);
    assert!(matches!(server.child.try_wait(), Ok(None)), "the process the test started runs, as the new version");
    let current = std::fs::canonicalize(app_root.join("current")).expect("current");
    assert_eq!(current, std::fs::canonicalize(app_root.join("releases").join(VERSION)).expect("the new release"));
    assert_eq!(text_of(&app_root.join("current/admin-panel/index.html")), "<html>the panel of the new version</html>");
    assert!(running.join("api_maker_be").is_file(), "the version which ran stays, for a way back");
    assert_eq!(text_of(&app_root.join("notes.txt")), "the notes of the person");
    server.stop();
}

/// The address of the API the admin panel a reverse proxy serves calls (Launchpad writes it in its code).
const PROXY_API: &str = "http://203.0.113.10:8080";

/// A server as API Maker Launchpad installs one (its Cloud mode) : the folder of API Maker with the record Launchpad
/// writes (`.amcr-install.json`), its settings in `/root/config/.env`, and the copy of the admin panel its reverse proxy
/// serves (`/root/projects/sava_api_maker_admin_panel/<the folder its configuration names>`, the address of the API in
/// its code, a record of its own).
struct Launchpad {
    app: PathBuf,
    env: PathBuf,
    copies: PathBuf,
    served: PathBuf,
}

impl Launchpad {
    /// `panel_by_itself` : API Maker serves an admin panel itself too, from a folder of the one of its version
    /// (`admin-panel/by-itself`) : a version whose admin panel has no such folder does not start.
    fn new(root: &Path, needs: &Needs, port: u16, panel_by_itself: bool) -> Self {
        let app = root.join("root/projects/sava_api_maker");
        copy_program(&app);
        put(&app.join("VERSION"), format!("{OLD}\n").as_bytes());
        put(&app.join("package.json"), manifest(OLD).as_bytes());
        put(
            &app.join("admin-panel/index.html"),
            b"<html>the panel of ____VERSION____ calling ____BE_HOST_PORT____</html>",
        );
        put(&app.join("admin-panel/by-itself/index.html"), b"<html>the panel API Maker serves itself</html>");
        // As apimaker_prepare.sh writes it (jq).
        let record = json!({
            "package": "@sava-info-systems/api-maker", "version": OLD, "edition": "framework", "runtime": "native",
            "integrity": "sha512-of-the-running-one", "preparedAt": "2026-11-03T11:17:34Z",
        });
        put(&app.join(".amcr-install.json"), serde_json::to_string_pretty(&record).expect("JSON").as_bytes());
        put(&app.join("notes.txt"), b"the notes of the person");
        put(&app.join("uploads/kept.txt"), b"an upload of an API");
        let env = root.join("root/config/.env");
        let own = panel_by_itself.then(|| app.join("admin-panel/by-itself"));
        put(&env, env_file_of(needs, port, own.as_deref()).as_bytes());
        // As admin_panel.sh makes it.
        let copies = root.join("root/projects/sava_api_maker_admin_panel");
        let served = copies.join(format!("{OLD}_0123456789"));
        put(&served.join("index.html"), format!("<html>the panel of {OLD} calling {PROXY_API}</html>").as_bytes());
        let said = json!({
            "package": "@sava-info-systems/api-maker", "version": OLD, "api": PROXY_API, "webSocket": PROXY_API,
            "edition": "framework", "preparedAt": "2026-11-03T11:17:41Z",
        });
        put(&served.join(".amcr-admin-panel.json"), said.to_string().as_bytes());
        put(&copies.join(".serving"), format!("{OLD}_0123456789\n").as_bytes());
        Self { app, env, copies, served }
    }

    /// The server, started as its systemd service (or PM2, or its container) starts it.
    fn start(&self, root: &Path, port: u16, variables: &[(&str, &str)]) -> Server {
        Server::start_with(
            &self.app.join("api_maker_be"),
            &[
                format!("--appRoot={}", self.app.display()),
                format!("--envPath={}", self.env.display()),
                format!("--ACCESS_TOKEN={TOKEN}"),
            ],
            &self.app,
            port,
            &root.join("server.log"),
            variables,
        )
    }

    fn record(&self) -> Value {
        serde_json::from_str(&text_of(&self.app.join(".amcr-install.json"))).expect("the record of Launchpad")
    }

    fn panel_record(&self) -> Value {
        serde_json::from_str(&text_of(&self.served.join(".amcr-admin-panel.json"))).expect("the record of the copy")
    }

    /// The copies of the admin panel a deployment made and never switched.
    fn left_over(&self) -> Vec<String> {
        std::fs::read_dir(&self.copies)
            .expect("the copies")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with(".am-deploy-"))
            .collect()
    }
}

/// The package of the new version, its admin panel built with the placeholders of its code.
fn package_with_panel(dir: &Path, name: &str, index: &[u8]) -> Vec<u8> {
    package(
        dir,
        name,
        &[
            ("VERSION", format!("{VERSION}\n").as_bytes()),
            ("package.json", manifest(VERSION).as_bytes()),
            ("admin-panel/index.html", index),
            ("admin-panel/main.js", b"main()"),
            ("README.md", b"# API Maker"),
        ],
    )
}

#[test]
fn a_server_launchpad_installed_takes_a_version_of_npm_with_the_admin_panel_its_reverse_proxy_serves() {
    let _one = ONE_AT_A_TIME.lock();
    let Some(needs) = needs("deploy_launchpad") else { return };
    let root = tempfile::tempdir().expect("a folder");
    let port = free_port();
    let launchpad = Launchpad::new(root.path(), &needs, port, false);
    let env_before = text_of(&launchpad.env);
    let new_version = package_with_panel(
        root.path(),
        "new",
        b"<html>the panel of ____VERSION____ calling ____BE_HOST_PORT____</html>",
    );
    let integrity = {
        use sha2::Digest as _;
        format!("sha512-{}", am_value::base64::encode(&sha2::Sha512::digest(&new_version)))
    };
    let registry = registry_with(new_version, VERSION, "1.0.0");
    let mut server = launchpad.start(root.path(), port, &[("npm_config_registry", registry.as_str())]);
    let api_path = server.root_path();
    let before = server
        .wait_for("the information of the server", Duration::from_secs(60), |server| server.information(&api_path));
    assert_eq!(before["version"], json!(OLD), "{before}");
    let process = server.child.id();

    // Upgrade/Downgrade Engine : a version of npm.
    let answer = server.deploy_version(&api_path, VERSION, "0a1b2c3d-launchpad-npm");
    assert_eq!(answer["error"], Value::Null, "{answer}\nThe server said :\n{}", server.said());
    assert_eq!(answer["deployedVersion"], json!(VERSION), "{answer}");
    let after = server.wait_for("the new version", Duration::from_secs(180), |server| {
        server.information(&api_path).filter(|information| information["version"] == json!(VERSION))
    });
    assert!(started_at(&after) > started_at(&before), "a start of its own : {before} {after}");
    assert_eq!(server.child.id(), process, "the same process : systemd, PM2 or Docker keep it");
    let work = launchpad.app.join(".am-deploy");
    server.wait_for("the switch noted as serving", Duration::from_secs(30), |_| {
        (switch_state(&work).as_deref() == Some("serving")).then_some(())
    });

    // The admin panel the reverse proxy serves is the one of the new version, under the name its configuration says,
    // calling the address it called.
    assert_eq!(
        text_of(&launchpad.served.join("index.html")),
        format!("<html>the panel of {VERSION} calling {PROXY_API}</html>")
    );
    assert_eq!(text_of(&launchpad.served.join("main.js")), "main()");
    let panel = launchpad.panel_record();
    assert_eq!((&panel["version"], &panel["api"]), (&json!(VERSION), &json!(PROXY_API)), "{panel}");
    assert_eq!(panel["preparedBy"], json!("api_maker_be"), "{panel}");
    let way_back = launchpad.copies.join(format!("{OLD}_0123456789.am-previous"));
    assert_eq!(text_of(&way_back.join("index.html")), format!("<html>the panel of {OLD} calling {PROXY_API}</html>"));
    assert_eq!(text_of(&launchpad.copies.join(".serving")), format!("{OLD}_0123456789\n"));
    assert!(launchpad.left_over().is_empty(), "{:?}", launchpad.left_over());
    // The record says the version which runs, as npm gives its package : Launchpad keeps it.
    let record = launchpad.record();
    assert_eq!(record["version"], json!(VERSION), "{record}");
    assert_eq!(record["integrity"], json!(integrity), "{record}");
    assert_eq!((&record["installedBy"], &record["installedFrom"]), (&json!("api_maker_be"), &json!(OLD)), "{record}");
    assert_eq!(
        (&record["package"], &record["edition"], &record["runtime"]),
        (&json!("@sava-info-systems/api-maker"), &json!("framework"), &json!("native")),
        "{record}"
    );
    // The program and the files of the version in place, the ones of the person as they were.
    assert_eq!(text_of(&launchpad.app.join("VERSION")), format!("{VERSION}\n"));
    assert_eq!(text_of(&launchpad.env), env_before);
    assert_eq!(text_of(&launchpad.app.join("notes.txt")), "the notes of the person");
    assert_eq!(text_of(&launchpad.app.join("uploads/kept.txt")), "an upload of an API");
    server.stop();
}

#[test]
fn a_server_launchpad_installed_whose_new_version_does_not_start_gets_back_its_admin_panel_and_its_record() {
    let _one = ONE_AT_A_TIME.lock();
    let Some(needs) = needs("deploy_launchpad_back") else { return };
    let root = tempfile::tempdir().expect("a folder");
    let port = free_port();
    // API Maker serves an admin panel itself too, from a folder the admin panel of the new version does not have : it
    // can not start. The admin panel of the reverse proxy is made for it all the same.
    let launchpad = Launchpad::new(root.path(), &needs, port, true);
    let record_before = launchpad.record();
    let mut server = launchpad.start(root.path(), port, &[]);
    let api_path = server.root_path();
    let before = server
        .wait_for("the information of the server", Duration::from_secs(60), |server| server.information(&api_path));
    let process = server.child.id();
    let broken = package_with_panel(
        root.path(),
        "broken",
        b"<html>the panel of ____VERSION____ calling ____BE_HOST_PORT____</html>",
    );
    let answer = server.deploy(&api_path, &broken, "0a1b2c3d-launchpad-back");
    assert_eq!(answer["deployedVersion"], json!(VERSION), "the package is fine : {answer}");

    let work = launchpad.app.join(".am-deploy");
    server.wait_for("the switch undone", Duration::from_secs(180), |_| {
        (switch_state(&work).as_deref() == Some("undone")).then_some(())
    });
    let after = server.wait_for("the version which ran", Duration::from_secs(180), |server| {
        server.information(&api_path).filter(|information| started_at(information) > started_at(&before))
    });
    assert_eq!(after["version"], json!(OLD), "{after}");
    assert_eq!(server.child.id(), process);
    // Everything as it was : the files, the admin panel the reverse proxy serves, the record of Launchpad.
    assert_eq!(text_of(&launchpad.app.join("VERSION")), format!("{OLD}\n"));
    assert_eq!(
        text_of(&launchpad.app.join("admin-panel/by-itself/index.html")),
        "<html>the panel API Maker serves itself</html>"
    );
    assert_eq!(
        text_of(&launchpad.served.join("index.html")),
        format!("<html>the panel of {OLD} calling {PROXY_API}</html>")
    );
    assert_eq!(launchpad.panel_record()["version"], json!(OLD));
    assert!(
        !launchpad.copies.join(format!("{OLD}_0123456789.am-previous")).exists(),
        "the copy came back in its place"
    );
    assert!(launchpad.left_over().is_empty(), "{:?}", launchpad.left_over());
    assert_eq!(launchpad.record(), record_before);
    assert_eq!(text_of(&launchpad.app.join("notes.txt")), "the notes of the person");
    let note: Value = serde_json::from_slice(&std::fs::read(work.join("switch.json")).expect("a note")).expect("JSON");
    assert!(note["reason"].as_str().is_some_and(|reason| reason.contains("it did not start")), "{note}");
    server.stop();
}
