//! Clones, pushes and lists the branches of repositories served by `git http-backend` (the smart HTTP of git
//! itself), and checks what git sees afterwards. Needs git on the computer : skipped without it.

#![expect(clippy::expect_used, reason = "a test says what it expects")]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use am_git::object::{Commit, Kind, Person};
use am_git::{Error, Oid, Remote, Request, Response, remote};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};

fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git").args(args).current_dir(dir).output().expect("git runs");
    assert!(output.status.success(), "git {args:?} : {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn has_git() -> bool {
    Command::new("git").arg("--version").output().is_ok_and(|output| output.status.success())
}

/// A folder of its own under the temporary folder of the system, removed at the end.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("am-git-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("a folder");
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Serves `git http-backend` for the repositories of a folder, one connection after the other, on a free port.
async fn serve(root: PathBuf) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let port = listener.local_addr().expect("an address").port();
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else { return };
            let root = root.clone();
            tokio::spawn(async move { answer(stream, &root).await });
        }
    });
    port
}

async fn read_request(stream: &mut TcpStream) -> (String, String, Vec<(String, String)>, Vec<u8>) {
    let mut buffer = Vec::new();
    let mut chunk = [0_u8; 8192];
    let head_end = loop {
        let read = stream.read(&mut chunk).await.expect("a request");
        assert!(read > 0, "the request ended early");
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(at) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            break at;
        }
    };
    let head = String::from_utf8_lossy(&buffer[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let method = first.next().unwrap_or_default().to_owned();
    let target = first.next().unwrap_or_default().to_owned();
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(": ").map(|(name, value)| (name.to_lowercase(), value.to_owned())))
        .collect();
    let length: usize = headers
        .iter()
        .find(|(name, _)| name == "content-length")
        .and_then(|(_, value)| value.parse().ok())
        .unwrap_or(0);
    let mut body = buffer[head_end + 4..].to_vec();
    while body.len() < length {
        let read = stream.read(&mut chunk).await.expect("a body");
        assert!(read > 0, "the body ended early");
        body.extend_from_slice(&chunk[..read]);
    }
    (method, target, headers, body)
}

async fn answer(mut stream: TcpStream, root: &Path) {
    let (method, target, headers, body) = read_request(&mut stream).await;
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    let header =
        |name: &str| headers.iter().find(|(key, _)| key == name).map(|(_, value)| value.clone()).unwrap_or_default();
    let mut child = tokio::process::Command::new("git")
        .arg("http-backend")
        .env("GIT_PROJECT_ROOT", root)
        .env("GIT_HTTP_EXPORT_ALL", "1")
        .env("REQUEST_METHOD", &method)
        .env("PATH_INFO", path)
        .env("QUERY_STRING", query)
        .env("CONTENT_TYPE", header("content-type"))
        .env("CONTENT_LENGTH", body.len().to_string())
        .env("REMOTE_USER", "tester")
        .env("REMOTE_ADDR", "127.0.0.1")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        // What git says there (`Not a git repository: '…'`, no end of line) stays out of the output of the run : on
        // the output it would share with the test runner, the line the runner writes next (as the JSON events an
        // IDE reads) would be glued to it and lost.
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("git http-backend");
    if let Some(mut input) = child.stdin.take() {
        input.write_all(&body).await.expect("the body");
    }
    let output = child.wait_with_output().await.expect("its answer");
    let out = output.stdout;
    let head_end = out
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .map(|at| (at, 4))
        .or_else(|| out.windows(2).position(|window| window == b"\n\n").map(|at| (at, 2)));
    let (cgi_head, cgi_body) = match head_end {
        Some((at, size)) => (String::from_utf8_lossy(&out[..at]).into_owned(), out[at + size..].to_vec()),
        None => (String::new(), out),
    };
    let mut status = "200 OK".to_owned();
    let mut response_headers = String::new();
    for line in cgi_head.lines() {
        if let Some(value) = line.strip_prefix("Status: ") {
            value.clone_into(&mut status);
        } else if !line.is_empty() {
            response_headers.push_str(line);
            response_headers.push_str("\r\n");
        }
    }
    let head = format!(
        "HTTP/1.1 {status}\r\n{response_headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
        cgi_body.len()
    );
    stream.write_all(head.as_bytes()).await.expect("the head");
    stream.write_all(&cgi_body).await.expect("the body");
}

/// A client of HTTP/1.1 without TLS, a connection per request, for the server above.
struct Plain;

impl am_git::Http for Plain {
    async fn send(&self, request: Request) -> Result<Response, String> {
        let address = request.url.strip_prefix("http://").ok_or("http only")?;
        let (host, path) = address.split_once('/').ok_or("no path")?;
        let mut stream = TcpStream::connect(host).await.map_err(|error| error.to_string())?;
        let mut head = format!(
            "{} /{path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nContent-Length: {}\r\n",
            request.method,
            request.body.len()
        );
        for (name, value) in &request.headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str("\r\n");
        stream.write_all(head.as_bytes()).await.map_err(|error| error.to_string())?;
        stream.write_all(&request.body).await.map_err(|error| error.to_string())?;
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).await.map_err(|error| error.to_string())?;
        let at = raw.windows(4).position(|window| window == b"\r\n\r\n").ok_or("no head")?;
        let head = String::from_utf8_lossy(&raw[..at]).into_owned();
        let mut lines = head.split("\r\n");
        let status_line = lines.next().unwrap_or_default();
        let mut parts = status_line.splitn(3, ' ');
        let _version = parts.next();
        let status = parts.next().and_then(|code| code.parse().ok()).unwrap_or(0);
        let status_text = parts.next().unwrap_or_default().to_owned();
        let headers = lines
            .filter_map(|line| line.split_once(": ").map(|(name, value)| (name.to_owned(), value.to_owned())))
            .collect();
        Ok(Response { status, status_text, headers, body: raw[at + 4..].to_vec() })
    }
}

fn person() -> Person {
    Person {
        name: "API Maker".to_owned(),
        email: "git@apimaker.dev".to_owned(),
        timestamp: 1_700_000_000,
        offset_minutes: 330,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_repository_is_cloned_changed_and_pushed_as_git_sees_it() {
    if !has_git() {
        return;
    }
    let scratch = Scratch::new("http");
    let root = scratch.0.join("served");
    std::fs::create_dir_all(&root).expect("a folder");
    let bare = root.join("repo.git");
    git(&root, &["init", "--bare", "-q", "-b", "main", "repo.git"]);
    git(&bare, &["config", "http.receivepack", "true"]);
    git(&root, &["init", "--bare", "-q", "-b", "main", "empty.git"]);

    // A history of two commits, with folders, an executable and a big file.
    let work = scratch.0.join("work");
    std::fs::create_dir_all(work.join("src/custom_apis/hello")).expect("folders");
    std::fs::write(work.join("package.json"), "{ \"name\": \"x\" }\n").expect("a file");
    std::fs::write(work.join("src/custom_apis/hello/hello.config.ts"), "export const x = 1;\n").expect("a file");
    std::fs::write(work.join("run.sh"), "#!/bin/sh\necho hi\n").expect("a file");
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(work.join("run.sh"), std::fs::Permissions::from_mode(0o755)).expect("executable");
    }
    git(&scratch.0, &["init", "-q", "-b", "main", "work"]);
    git(&work, &["add", "."]);
    git(&work, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "first"]);
    let big: String = (0..20_000).map(|line| format!("line {line} of a big file\n")).collect();
    std::fs::write(work.join("src/big.txt"), &big).expect("a file");
    std::fs::write(work.join("src/custom_apis/hello/hello.config.ts"), "export const x = 2;\n").expect("a file");
    git(&work, &["add", "."]);
    git(&work, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "second"]);
    git(&work, &["push", "-q", bare.to_str().expect("a path"), "main"]);

    let port = serve(root.clone()).await;
    let http = Plain;
    let address = format!("http://user:secret@127.0.0.1:{port}/repo.git");
    let remote = Remote::of(&address);
    assert_eq!(remote.url, format!("http://127.0.0.1:{port}/repo.git"));

    // The branches, then a clone one commit deep : the files and blobs git has.
    assert_eq!(remote::branches(&http, &remote).await.expect("branches"), ["main"]);
    let mut repo = remote::clone(&http, &remote, Some("main"), Some(1)).await.expect("a clone");
    assert_eq!(repo.branch.as_deref(), Some("main"));
    assert_eq!(repo.head.map(|oid| oid.to_hex()), Some(git(&bare, &["rev-parse", "main"]).trim().to_owned()));
    let listed = git(&bare, &["ls-tree", "-r", "main"]);
    let expected: BTreeMap<String, (String, String)> = listed
        .lines()
        .map(|line| {
            let (meta, path) = line.split_once('\t').expect("a line of ls-tree");
            let mut meta = meta.split(' ');
            let mode = meta.next().expect("a mode").to_owned();
            let _kind = meta.next();
            (path.to_owned(), (mode, meta.next().expect("an id").to_owned()))
        })
        .collect();
    let files = repo.head_files().expect("files");
    let got: BTreeMap<String, (String, String)> =
        files.iter().map(|(path, entry)| (path.clone(), (entry.mode.to_owned(), entry.oid.to_hex()))).collect();
    assert_eq!(got, expected);
    let big_oid = files["src/big.txt"].oid;
    assert_eq!(repo.blob(&big_oid).expect("the big file"), big.as_bytes());
    // One commit deep : the parent is not there, the commit is shallow.
    assert_eq!(repo.log().expect("the log").len(), 1);
    assert!(repo.shallow.contains(&repo.head.expect("a head")));

    // A change on top of it, pushed : git has the commit and the files.
    let mut paths: BTreeMap<String, Oid> =
        repo.head_files().expect("files").into_iter().map(|(path, entry)| (path, entry.oid)).collect();
    let modes: BTreeMap<String, String> =
        repo.head_files().expect("files").into_iter().map(|(path, entry)| (path, entry.mode.to_owned())).collect();
    let changed = repo.write(Kind::Blob, b"export const x = 3;\n".to_vec());
    paths.insert("src/custom_apis/hello/hello.config.ts".to_owned(), changed);
    paths.remove("src/big.txt");
    let added = repo.write(Kind::Blob, b"name: a\n".to_vec());
    paths.insert("src/groups/a/data.yaml".to_owned(), added);
    let tree = repo.write_tree_of_files(&paths, &|path| modes.get(path).cloned());
    let parent = repo.head.expect("a head");
    let commit = Commit {
        tree,
        parents: vec![parent],
        author: person(),
        committer: person(),
        message: "From API Maker\n".to_owned(),
    };
    let new = repo.write(Kind::Commit, commit.write());
    let pushed = remote::push(&http, &remote, &repo, "main", Some(new), false).await.expect("a push");
    assert!(pushed.ok && pushed.error.is_none(), "{pushed:?}");
    assert_eq!(pushed.refs, [("refs/heads/main".to_owned(), true, String::new())]);
    assert_eq!(git(&bare, &["rev-parse", "main"]).trim(), new.to_hex());
    git(&bare, &["fsck", "--strict"]);
    assert_eq!(git(&bare, &["show", "main:src/custom_apis/hello/hello.config.ts"]), "export const x = 3;\n");
    assert_eq!(git(&bare, &["show", "main:src/groups/a/data.yaml"]), "name: a\n");
    assert!(git(&bare, &["ls-tree", "-r", "--name-only", "main"]).lines().all(|path| path != "src/big.txt"));
    assert!(git(&bare, &["ls-tree", "main", "run.sh"]).starts_with("100755"));

    // A push of the old commit is no fast-forward.
    let refused = remote::push(&http, &remote, &repo, "main", Some(parent), false).await;
    assert_eq!(refused, Err(Error::NotFastForward));

    // A branch is made from the commit, then removed.
    remote::push(&http, &remote, &repo, "dev", Some(new), false).await.expect("a branch");
    assert_eq!(remote::branches(&http, &remote).await.expect("branches"), ["dev", "main"]);
    remote::push(&http, &remote, &repo, "dev", None, false).await.expect("the branch removed");
    assert_eq!(remote::branches(&http, &remote).await.expect("branches"), ["main"]);

    // Two commits deep : the history is there.
    let deep = remote::clone(&http, &remote, Some("main"), Some(2)).await.expect("a clone");
    assert_eq!(deep.log().expect("the log").len(), 2);

    // What isomorphic-git says : a branch which is not there, an empty repository, a wrong address.
    let missing = remote::clone(&http, &remote, Some("nope"), Some(1)).await;
    assert_eq!(missing.map(|_| ()).map_err(|error| error.to_string()), Err("Could not find nope.".to_owned()));
    let empty = Remote::of(&format!("http://127.0.0.1:{port}/empty.git"));
    // git advertises no ref at all for an empty repository : the clone is empty, as isomorphic-git's is.
    let empty_clone = remote::clone(&http, &empty, Some("main"), Some(1)).await.expect("an empty clone");
    assert_eq!((empty_clone.head, empty_clone.branch.as_deref()), (None, Some("main")));
    assert!(empty_clone.head_files().expect("no files").is_empty());
    let wrong = Remote::of(&format!("http://127.0.0.1:{port}/nope.git"));
    let wrong_clone = remote::clone(&http, &wrong, Some("main"), Some(1)).await;
    assert!(matches!(wrong_clone, Err(Error::Http { status: 404, .. })), "{wrong_clone:?}");
}
