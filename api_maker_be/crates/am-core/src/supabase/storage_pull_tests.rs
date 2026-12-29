//! `storage pull` : the address and the requests it makes, and (with a scratch Supabase database,
//! `AM_TEST_SUPABASE_DB`) a whole pull from a stand-in of Supabase's Storage API into a folder and into S3.

use std::collections::HashMap;
use std::sync::Arc;

use bytes::Bytes;
use http_body_util::BodyExt as _;
use serde_json::json;

use super::*;
use crate::s3::fake::Fake;

#[test]
fn the_address_of_supabase_is_taken_as_it_is_written() {
    assert_eq!(source_of("https://abc.supabase.co/").unwrap(), "https://abc.supabase.co");
    assert_eq!(source_of(" https://abc.supabase.co/storage/v1 ").unwrap(), "https://abc.supabase.co");
    assert_eq!(source_of("http://127.0.0.1:54321/storage/v1/s3").unwrap(), "http://127.0.0.1:54321");
    assert!(source_of("abc.supabase.co").is_err());
    assert!(source_of("https://").is_err());
    let listed = Listed {
        bucket: "team files".to_owned(),
        name: "a folder/é b.png".to_owned(),
        version: "v1".to_owned(),
        size: None,
        etag: None,
        kind: String::new(),
    };
    assert_eq!(
        object_url("https://abc.supabase.co", &listed),
        "https://abc.supabase.co/storage/v1/object/authenticated/team%20files/a%20folder/%C3%A9%20b.png"
    );
    assert_eq!(
        headers_of("sb_secret_x"),
        [
            ("apikey".to_owned(), "sb_secret_x".to_owned()),
            ("authorization".to_owned(), "Bearer sb_secret_x".to_owned())
        ]
    );
    assert_eq!(bare("W/\"abc\""), "abc");
}

/// What the stand-in of Supabase answers for a path : a status, a body, an `ETag`.
type Answers = HashMap<String, (u16, Vec<u8>, Option<String>)>;

/// The requests a stand-in took : the path and the headers of each.
type Requests = Arc<parking_lot::Mutex<Vec<(String, Vec<(String, String)>)>>>;

/// A stand-in of Supabase's Storage API : its answers by path, and the headers of every request it took.
struct Supabase {
    address: String,
    asked: Requests,
}

async fn supabase(answers: Answers) -> Supabase {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let answers = Arc::new(answers);
    let asked = Arc::new(parking_lot::Mutex::new(Vec::new()));
    let noted = Arc::clone(&asked);
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let (answers, noted) = (Arc::clone(&answers), Arc::clone(&noted));
            tokio::spawn(async move {
                let service = hyper::service::service_fn(move |request: hyper::Request<hyper::body::Incoming>| {
                    let (answers, noted) = (Arc::clone(&answers), Arc::clone(&noted));
                    async move {
                        let path = request.uri().path().to_owned();
                        let headers = request
                            .headers()
                            .iter()
                            .map(|(name, value)| (name.to_string(), value.to_str().unwrap_or_default().to_owned()))
                            .collect();
                        noted.lock().push((path.clone(), headers));
                        let _ = request.into_body().collect().await;
                        let (status, body, etag) = answers.get(&path).cloned().unwrap_or((
                            400,
                            br#"{"statusCode":"404","error":"not_found","message":"Object not found"}"#.to_vec(),
                            None,
                        ));
                        let mut builder = hyper::Response::builder().status(status);
                        if let Some(etag) = etag {
                            builder = builder.header("etag", etag);
                        }
                        Ok::<_, std::convert::Infallible>(
                            builder.body(http_body_util::Full::new(Bytes::from(body))).unwrap(),
                        )
                    }
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(hyper_util::rt::TokioIo::new(stream), service)
                    .await;
            });
        }
    });
    Supabase { address, asked }
}

/// A project of a scratch Supabase database, its bytes where `storage` says.
fn project(url: &str, storage: &str) -> (tempfile::TempDir, Context) {
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(
        own.join("config.toml"),
        format!("[project]\nname = \"pull\"\n\n[db]\nurl = \"{url}\"\n\n{storage}"),
    )
    .unwrap();
    let context = Context::of_folder(&own, &|_| None).unwrap();
    (folder, context)
}

fn md5_etag(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    format!("\"{}\"", hex::encode(md5::Md5::digest(bytes)))
}

/// A bucket of rows as a copy of a Supabase database has them, with no bytes : `here.png`, `gone.png` (Supabase has
/// no bytes for it), `newer.txt` (uploaded again on Supabase since), `deep/a b.txt`.
async fn rows_of_supabase(context: &Context) -> (String, Answers) {
    let bucket = format!("pull{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    context
        .sql(
            "INSERT INTO storage.buckets (id, name, public) VALUES ($1::text, $1::text, false)",
            &[Some(bucket.clone())],
        )
        .await
        .unwrap();
    let files: [(&str, &[u8], &str); 4] = [
        ("here.png", b"a png", "image/png"),
        ("gone.png", b"lost", "image/png"),
        ("newer.txt", b"old text", "text/plain"),
        ("deep/a b.txt", b"deep text", "text/plain"),
    ];
    let mut answers = Answers::new();
    for (name, bytes, kind) in files {
        let version = uuid::Uuid::new_v4().to_string();
        let metadata = json!({ "eTag": md5_etag(bytes), "size": bytes.len(), "mimetype": kind });
        context
            .sql(
                "INSERT INTO storage.objects (bucket_id, name, metadata, version) VALUES ($1::text, $2::text, $3::jsonb, $4::text)",
                &[Some(bucket.clone()), Some(name.to_owned()), Some(metadata.to_string()), Some(version)],
            )
            .await
            .unwrap();
        let path = format!(
            "/storage/v1/object/authenticated/{bucket}/{}",
            name.split('/')
                .map(|part| percent_encoding::utf8_percent_encode(part, PATH_PART).to_string())
                .collect::<Vec<_>>()
                .join("/")
        );
        match name {
            "gone.png" => {}
            "newer.txt" => {
                answers.insert(path, (200, b"new text!".to_vec(), Some(md5_etag(b"new text!"))));
            }
            _ => {
                answers.insert(path, (200, bytes.to_vec(), Some(md5_etag(bytes))));
            }
        }
    }
    (bucket, answers)
}

fn options(from: &str, bucket: &str) -> PullOptions {
    PullOptions {
        from: from.to_owned(),
        key: "sb_secret_of_supabase".to_owned(),
        buckets: vec![bucket.to_owned()],
        force: false,
        dry_run: false,
        parallel: 3,
    }
}

async fn run(context: &Context, options: &PullOptions) -> PullReport {
    let told = parking_lot::Mutex::new(0_usize);
    let report = pull(context, options, &|_, _| *told.lock() += 1).await.unwrap();
    assert_eq!(*told.lock(), report.listed, "every file is told");
    report
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_files_of_supabase_come_under_the_versions_of_their_rows() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let (_folder, context) = project(&url, "");
    let (bucket, answers) = rows_of_supabase(&context).await;
    let source = supabase(answers).await;

    let planned = run(&context, &PullOptions { dry_run: true, ..options(&source.address, &bucket) }).await;
    assert_eq!((planned.listed, planned.planned.len(), planned.copied), (4, 4, 0));
    assert!(source.asked.lock().is_empty(), "a dry run asks Supabase nothing");

    let report = run(&context, &options(&source.address, &bucket)).await;
    assert_eq!((report.listed, report.copied, report.kept), (4, 2, 0), "{report:?}");
    assert_eq!(report.bytes, u64::try_from(b"a png".len() + b"deep text".len()).unwrap());
    assert_eq!(report.missing, [format!("{bucket}/gone.png")]);
    assert_eq!(report.changed.len(), 1);
    assert_eq!(report.changed[0].0, format!("{bucket}/newer.txt"));
    assert!(report.changed[0].1.contains("ETag"), "{:?}", report.changed);
    assert!(!report.whole());
    // The key went as supabase-js sends it.
    for (_, headers) in source.asked.lock().iter() {
        assert!(headers.contains(&("apikey".to_owned(), "sb_secret_of_supabase".to_owned())), "{headers:?}");
        assert!(headers.contains(&("authorization".to_owned(), "Bearer sb_secret_of_supabase".to_owned())));
    }

    // The bytes are kept under the versions of the rows : the files answer through /storage/v1 at once.
    let found = list(&context, std::slice::from_ref(&bucket)).await.unwrap();
    let here = found.iter().find(|file| file.name == "here.png").unwrap();
    assert_eq!(context.storage.read(&bucket, "here.png", &here.version).await.unwrap(), b"a png");
    let deep = found.iter().find(|file| file.name == "deep/a b.txt").unwrap();
    assert_eq!(context.storage.read(&bucket, "deep/a b.txt", &deep.version).await.unwrap(), b"deep text");
    let newer = found.iter().find(|file| file.name == "newer.txt").unwrap();
    assert!(!context.storage.has(&bucket, "newer.txt", &newer.version).await.unwrap(), "changed bytes are not kept");
    assert!(!super::super::storage::root_of(&context).join(".pull").exists(), "nothing left of the downloads");

    // Again : what is here stays, Supabase is asked for the rest only.
    source.asked.lock().clear();
    let again = run(&context, &options(&source.address, &bucket)).await;
    assert_eq!((again.copied, again.kept, again.missing.len(), again.changed.len()), (0, 2, 1, 1));
    assert_eq!(source.asked.lock().len(), 2);
    // --force brings everything again.
    let forced = run(&context, &PullOptions { force: true, ..options(&source.address, &bucket) }).await;
    assert_eq!((forced.copied, forced.kept), (2, 0));
    // Another bucket named : nothing of this one.
    let other = run(&context, &options(&source.address, "no-such-bucket")).await;
    assert_eq!(other.listed, 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_files_of_supabase_come_into_a_bucket_of_s3() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let fake = Fake::start("project-files").await;
    let keys = crate::s3::fake::keys();
    let settings = format!(
        "[storage]\nbackend = \"s3\"\n\n[storage.s3]\nbucket = \"project-files\"\nendpoint = \"{}\"\naccess_key_id = \"{}\"\n\
         secret_access_key = \"{}\"\nprefix = \"tenant-a\"\nforce_path_style = true\n",
        fake.address, keys.access_key, keys.secret_key
    );
    let (_folder, context) = project(&url, &settings);
    let (bucket, answers) = rows_of_supabase(&context).await;
    let source = supabase(answers).await;
    let report = run(&context, &options(&source.address, &bucket)).await;
    assert_eq!((report.copied, report.missing.len(), report.changed.len()), (2, 1, 1), "{report:?}");
    let stored = fake.keys_stored();
    assert_eq!(stored.len(), 2, "{stored:?}");
    assert!(stored.iter().all(|key| key.starts_with(&format!("tenant-a/{bucket}/"))), "{stored:?}");
    assert!(stored.iter().any(|key| key.contains("/deep/a b.txt/")), "{stored:?}");
}

#[tokio::test]
async fn a_pull_without_a_key_or_an_address_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(
        own.join("config.toml"),
        "[db]\nurl = \"postgresql://nobody@127.0.0.1:1/none\"\n[api]\nport = 54321\n",
    )
    .unwrap();
    let context = Context::of_folder(&own, &|_| None).unwrap();
    let error =
        pull(&context, &PullOptions { key: " ".to_owned(), ..options("https://x.supabase.co", "b") }, &|_, _| {})
            .await
            .unwrap_err();
    assert!(error.starts_with("No key"), "{error}");
    let error = pull(&context, &options("x.supabase.co", "b"), &|_, _| {}).await.unwrap_err();
    assert!(error.starts_with("--from is the address"), "{error}");
}

/// A project whose database is never reached : what `bring` does needs none.
fn offline(storage: &str) -> (tempfile::TempDir, Context) {
    project("postgresql://nobody@127.0.0.1:1/none", storage)
}

fn listed(name: &str, bytes: &[u8], etag: Option<&[u8]>) -> Listed {
    Listed {
        bucket: "docs".to_owned(),
        name: name.to_owned(),
        version: uuid::Uuid::new_v4().to_string(),
        size: Some(u64::try_from(bytes.len()).unwrap()),
        etag: etag.map(|bytes| bare(&md5_etag(bytes))),
        kind: "text/plain".to_owned(),
    }
}

fn path_of(file: &Listed) -> String {
    object_url("", file)
}

#[tokio::test]
async fn each_file_is_brought_checked_and_said_without_a_database() {
    let (_folder, context) = offline("");
    let here = listed("here.txt", b"the bytes", Some(b"the bytes"));
    let newer = listed("newer.txt", b"old", Some(b"old"));
    let resized = Listed { etag: None, ..listed("resized.txt", b"four", None) };
    let gone = listed("gone.txt", b"x", None);
    let locked = listed("locked.txt", b"x", None);
    let broken = listed("broken.txt", b"x", None);
    let mut answers = Answers::new();
    answers.insert(path_of(&here), (200, b"the bytes".to_vec(), Some(md5_etag(b"the bytes"))));
    answers.insert(path_of(&newer), (200, b"new!".to_vec(), Some(md5_etag(b"new!"))));
    answers.insert(path_of(&resized), (200, b"five!".to_vec(), None));
    answers.insert(
        path_of(&locked),
        (400, br#"{"statusCode":"403","error":"Unauthorized","message":"invalid signature"}"#.to_vec(), None),
    );
    answers.insert(path_of(&broken), (500, b"down".to_vec(), None));
    let source = supabase(answers).await;
    let asked = options(&source.address, "docs");

    assert_eq!(bring(&context, &asked, &source.address, &here).await, Outcome::Copied(9));
    assert_eq!(context.storage.read("docs", "here.txt", &here.version).await.unwrap(), b"the bytes");
    // Here already : left, Supabase not asked ; --force asks again.
    let before = source.asked.lock().len();
    assert_eq!(bring(&context, &asked, &source.address, &here).await, Outcome::Kept);
    assert_eq!(source.asked.lock().len(), before);
    let forced = PullOptions { force: true, ..asked.clone() };
    assert_eq!(bring(&context, &forced, &source.address, &here).await, Outcome::Copied(9));

    assert!(
        matches!(bring(&context, &asked, &source.address, &newer).await, Outcome::Changed(why) if why.contains("ETag"))
    );
    assert!(!context.storage.has("docs", "newer.txt", &newer.version).await.unwrap(), "changed bytes are not kept");
    // No ETag in the row : the size tells.
    assert!(matches!(
        bring(&context, &asked, &source.address, &resized).await,
        Outcome::Changed(why) if why == "Supabase has 5 bytes, its row says 4"
    ));
    assert_eq!(bring(&context, &asked, &source.address, &gone).await, Outcome::Missing);
    assert!(matches!(
        bring(&context, &asked, &source.address, &locked).await,
        Outcome::Failed(why) if why.contains("refused the key")
    ));
    assert!(matches!(
        bring(&context, &asked, &source.address, &broken).await,
        Outcome::Failed(why) if why.contains("500") && why.contains("down")
    ));
    // A dry run asks nothing.
    let planned = listed("planned.txt", b"x", None);
    let before = source.asked.lock().len();
    let dry = PullOptions { dry_run: true, ..asked.clone() };
    assert_eq!(bring(&context, &dry, &source.address, &planned).await, Outcome::Planned);
    assert_eq!(source.asked.lock().len(), before);
    // A name which is no place for a file.
    let climbing = Listed { name: "../../etc/passwd".to_owned(), ..listed("x", b"x", None) };
    assert!(matches!(bring(&context, &asked, &source.address, &climbing).await, Outcome::Failed(_)));
    // Nothing is left of the downloads.
    let downloads = super::super::storage::root_of(&context).join(".pull");
    assert!(std::fs::read_dir(&downloads).map(|entries| entries.count()).unwrap_or(0) == 0);
}

#[tokio::test]
async fn a_file_brought_into_s3_is_an_object_under_its_version() {
    let fake = Fake::start("project-files").await;
    let keys = crate::s3::fake::keys();
    let (_folder, context) = offline(&format!(
        "[storage]\nbackend = \"s3\"\n\n[storage.s3]\nbucket = \"project-files\"\nendpoint = \"{}\"\naccess_key_id = \"{}\"\n\
         secret_access_key = \"{}\"\nprefix = \"stub\"\nforce_path_style = true\n",
        fake.address, keys.access_key, keys.secret_key
    ));
    let file = listed("a b/é.txt", b"bytes of s3", Some(b"bytes of s3"));
    let mut answers = Answers::new();
    let encoded = file
        .name
        .split('/')
        .map(|part| percent_encoding::utf8_percent_encode(part, PATH_PART).to_string())
        .collect::<Vec<_>>()
        .join("/");
    answers.insert(
        format!("/storage/v1/object/authenticated/docs/{encoded}"),
        (200, b"bytes of s3".to_vec(), Some(md5_etag(b"bytes of s3"))),
    );
    let source = supabase(answers).await;
    let asked = options(&source.address, "docs");
    assert_eq!(bring(&context, &asked, &source.address, &file).await, Outcome::Copied(11));
    assert_eq!(fake.object(&format!("stub/docs/a b/é.txt/{}", file.version)).unwrap(), b"bytes of s3");
    assert_eq!(bring(&context, &asked, &source.address, &file).await, Outcome::Kept);
}

#[test]
fn a_report_counts_each_outcome() {
    let file = listed("a.txt", b"x", None);
    let mut report = PullReport { listed: 6, ..PullReport::default() };
    for outcome in [
        Outcome::Copied(10),
        Outcome::Copied(5),
        Outcome::Kept,
        Outcome::Missing,
        Outcome::Changed("why".to_owned()),
        Outcome::Failed("down".to_owned()),
    ] {
        report.note(&file, outcome);
    }
    assert_eq!((report.copied, report.bytes, report.kept), (2, 15, 1));
    assert_eq!(report.missing, ["docs/a.txt"]);
    assert_eq!(report.changed, [("docs/a.txt".to_owned(), "why".to_owned())]);
    assert_eq!(report.failed, [("docs/a.txt".to_owned(), "down".to_owned())]);
    assert!(!report.whole());
    let mut planned = PullReport::default();
    planned.note(&file, Outcome::Planned);
    assert_eq!(planned.planned, ["docs/a.txt"]);
    assert!(planned.whole());
}
