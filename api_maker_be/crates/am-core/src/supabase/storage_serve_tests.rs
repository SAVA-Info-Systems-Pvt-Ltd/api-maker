//! How a file is given, against what Supabase's Storage answered to the same requests (`testdata/storage/served.jsonl`, recorded by
//! `record.mjs` beside it). No database : the row of each file is made here.

use serde_json::json;

use super::*;

/// The files of the recording : their type, their bytes, and what they were sent with.
fn files() -> Vec<(&'static str, &'static str, Vec<u8>, &'static str)> {
    let mut hundred = b"a line of ten.".to_vec();
    hundred.extend("0123456789".bytes().cycle().take(86));
    let of = |name, kind, bytes: &[u8]| (name, kind, bytes.to_vec(), "no-cache");
    vec![
        of("page.html", "text/html", b"<h1>Hello</h1><script>alert(1)</script>"),
        of("page-utf8.html", "text/html; charset=utf-8", b"<h1>Hello</h1>"),
        of("drawing.svg", "image/svg+xml", b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>"),
        of("page.xhtml", "application/xhtml+xml", b"<html xmlns=\"http://www.w3.org/1999/xhtml\"/>"),
        of("data.xml", "text/xml", b"<a/>"),
        of("feed.xml", "application/xml", b"<a/>"),
        of("data.json", "application/json", b"{\"a\":1}"),
        of("notes.txt", "text/plain", &hundred),
        of("notes.md", "text/markdown", b"# Hello"),
        of("table.csv", "text/csv", b"a,b"),
        of("picture.png", "image/png", b"png"),
        of("paper.pdf", "application/pdf", b"%PDF-1.4"),
        of("film.mp4", "video/mp4", b"mp4"),
        of("bytes.bin", "application/octet-stream", b"bin"),
        of("style.css", "text/css", b"a{}"),
        of("code.js", "text/javascript", b"1"),
        ("cached.txt", "text/plain", b"cached".to_vec(), "31536000"),
    ]
}

/// A project on a database which is not there : what is given comes from the folder of its files.
fn project() -> (tempfile::TempDir, Context) {
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(
        own.join("config.toml"),
        "[project]\nname = \"served\"\n\n[db]\nurl = \"postgresql://u:p@127.0.0.1:1/p\"\n",
    )
    .unwrap();
    let context = Context::of_folder(&own, &|_| None).unwrap();
    (folder, context)
}

fn asking(method: &str, headers: Vec<(String, String)>) -> Asked {
    Asked {
        method: method.to_owned(),
        path: String::new(),
        query: String::new(),
        headers,
        body: Bytes::new(),
        remote: std::net::IpAddr::from([127, 0, 0, 1]),
    }
}

const MODIFIED: &str = "2026-12-28T00:30:41.517Z";

/// The row of a file, as an upload writes it.
fn row(kind: &str, bytes: &[u8], cache: &str, with_size: bool) -> Served {
    use md5::Digest as _;
    let mut metadata = json!({
        "eTag": format!("\"{}\"", hex::encode(md5::Md5::digest(bytes))),
        "mimetype": kind, "cacheControl": cache, "lastModified": MODIFIED, "size": bytes.len(),
    });
    if !with_size {
        metadata.as_object_mut().unwrap().remove("size");
    }
    Served { version: "v1".to_owned(), metadata }
}

#[tokio::test]
async fn a_file_is_given_as_supabase_s_storage_gives_it() {
    let (_folder, context) = project();
    let files = files();
    for (name, kind, bytes, _) in &files {
        context.storage.write("open", name, "v1", bytes, kind).await.unwrap();
    }
    let modified = DateTime::parse_from_rfc3339(MODIFIED).unwrap().with_timezone(&Utc);
    let day = |days| (modified + chrono::Duration::days(days)).format(HTTP_TIME).to_string();
    let mut asked_for = 0;
    for line in include_str!("testdata/storage/served.jsonl").lines() {
        let case: Value = serde_json::from_str(line).unwrap();
        let path = case["path"].as_str().unwrap();
        let (address, query) = path.split_once('?').unwrap_or((path, ""));
        let name = address.rsplit('/').next().unwrap();
        // (A file which is not there has no row : `find_object` says so before.)
        let Some((_, kind, bytes, cache)) = files.iter().find(|(known, ..)| *known == name) else { continue };
        // A row says the length of its file, but for the ones of an older Storage : the answer is the same.
        for with_size in [true, false] {
            let served = row(kind, bytes, cache, with_size);
            let etag = served.metadata["eTag"].as_str().unwrap().to_owned();
            let real = |text: &str| {
                text.replace("<etag>", &etag)
                    .replace("<modified>", &day(0))
                    .replace("<the day before>", &day(-1))
                    .replace("<the day after>", &day(1))
            };
            let headers = case["headers"].as_object().unwrap();
            let headers =
                headers.iter().map(|(name, value)| (name.clone(), real(value.as_str().unwrap()))).collect::<Vec<_>>();
            let asked = asking(case["method"].as_str().unwrap(), headers);
            let extra: Vec<(&str, String)> = match query {
                "" => Vec::new(),
                "download" => vec![("content-disposition", "attachment;".to_owned())],
                named => {
                    let name = named.strip_prefix("download=").unwrap();
                    vec![("content-disposition", format!("attachment; filename={name}; filename*=UTF-8''{name}"))]
                }
            };
            let reply = serve_file(&context, "open", name, &served, &asked, &extra).await;
            let mut reply = reply.unwrap_or_else(|refused| refused.reply());
            super::super::say_the_charset(reply.status, &mut reply.headers);
            let what = format!("{} ({with_size}) : {}", case["name"], String::from_utf8_lossy(&reply.body));
            assert_eq!(json!(reply.status), case["status"], "{what}");
            let told =
                |name: &str| reply.headers.iter().find(|(known, _)| known == name).map(|(_, value)| value.clone());
            if reply.status >= 400 {
                assert_eq!(serde_json::from_slice::<Value>(&reply.body).unwrap(), case["answer"], "{what}");
            } else {
                for header in
                    ["content-type", "content-range", "accept-ranges", "etag", "last-modified", "cache-control"]
                        .into_iter()
                        .chain(["content-disposition", "x-robots-tag", "content-security-policy", "vary", "expires"])
                {
                    let wanted = case["answers"][header].as_str().map(real);
                    assert_eq!(told(header), wanted, "{what} : {header}");
                }
                // The length is the one of the body, which a `HEAD` does not have. (`304` : there is no body to say it of.)
                let length = told("content-length").unwrap_or_else(|| reply.body.len().to_string());
                assert_eq!(json!(length), case["answers"]["content-length"], "{what}");
                assert_eq!(String::from_utf8_lossy(&reply.body), case["answer"].as_str().unwrap(), "{what}");
            }
            asked_for += 1;
        }
    }
    assert!(asked_for > 180, "{asked_for}");
}

#[tokio::test]
async fn a_part_of_another_version_is_the_whole_file() {
    let (_folder, context) = project();
    context.storage.write("open", "a.txt", "v1", b"0123456789", "text/plain").await.unwrap();
    let served = row("text/plain", b"0123456789", "max-age=3600", true);
    let etag = served.metadata["eTag"].as_str().unwrap();
    let give = async |part_of: &str| {
        let headers = [("range", "bytes=2-4"), ("if-range", part_of)];
        let headers = headers.map(|(name, value)| (name.to_owned(), value.to_owned())).to_vec();
        let reply = serve_file(&context, "open", "a.txt", &served, &asking("GET", headers), &[]).await.unwrap();
        (reply.status, String::from_utf8(reply.body.to_vec()).unwrap())
    };
    let part = (206, "234".to_owned());
    let whole = (200, "0123456789".to_owned());
    assert_eq!(give(etag).await, part);
    assert_eq!(give("Mon, 28 Dec 2026 00:30:41 GMT").await, part);
    assert_eq!(give("\"the one before\"").await, whole);
    assert_eq!(give("Sun, 27 Dec 2026 00:30:41 GMT").await, whole);
    assert_eq!(give(&format!("W/{etag}")).await, whole, "a weak one proves nothing");
}

#[tokio::test]
async fn the_bytes_of_a_part_are_the_only_ones_read() {
    let (_folder, context) = project();
    context.storage.write("open", "a.txt", "v1", b"0123456789", "text/plain").await.unwrap();
    assert_eq!(context.storage.read_part("open", "a.txt", "v1", (0, 9)).await.unwrap(), b"0123456789");
    assert_eq!(context.storage.read_part("open", "a.txt", "v1", (9, 9)).await.unwrap(), b"9");
    let short = context.storage.read_part("open", "a.txt", "v1", (5, 20)).await;
    assert!(matches!(short, Err(super::super::storage_backend::Unread::Failed(_))), "a file which ends before");
    let none = context.storage.read_part("open", "b.txt", "v1", (0, 1)).await;
    assert!(matches!(none, Err(super::super::storage_backend::Unread::Missing)));
}

#[test]
fn cache_control_says_a_thing_once() {
    assert_eq!(with_directive("max-age=3600", "must-revalidate"), "max-age=3600, must-revalidate");
    let said = "max-age=60, Stale-While-Revalidate=10";
    assert_eq!(with_directive(said, "stale-while-revalidate=30"), said);
    let quoted = "private=\"stale-while-revalidate, x\"";
    assert_eq!(with_directive(quoted, "stale-while-revalidate=30"), format!("{quoted}, stale-while-revalidate=30"));
}
