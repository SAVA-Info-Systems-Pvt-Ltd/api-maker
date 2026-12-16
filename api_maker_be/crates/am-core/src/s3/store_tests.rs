//! The client of S3 against the store of the tests ([`super::fake`]), which checks every signature as S3 does.

use std::sync::Arc;

use tokio_util::sync::CancellationToken;

use super::fake::Fake;
use super::{Driver, UploadOptions};

/// A file of `bytes` bytes in a folder of the test, its bytes counting up.
fn file_of(folder: &std::path::Path, name: &str, bytes: usize) -> (std::path::PathBuf, Vec<u8>) {
    let content: Vec<u8> = (0..bytes).map(|at| u8::try_from(at % 253).unwrap_or(0)).collect();
    let path = folder.join(name);
    std::fs::write(&path, &content).expect("written");
    (path, content)
}

fn quiet() -> impl Fn(u64, u64) + Send + Sync {
    |_: u64, _: u64| {}
}

#[tokio::test]
async fn a_small_file_goes_in_one_request_and_a_large_one_in_parts_which_are_tried_again() {
    let fake = Fake::start("backups").await;
    let bucket = fake.bucket();
    let driver = Driver::new().expect("a driver");
    let folder = tempfile::tempdir().expect("a folder");
    let cancel = CancellationToken::new();
    let (small, small_bytes) = file_of(folder.path(), "small.zip", 1000);
    let options = UploadOptions {
        headers: vec![
            ("x-amz-meta-am-plan".to_owned(), "nightly".to_owned()),
            ("content-type".to_owned(), "application/zip".to_owned()),
        ],
        ..UploadOptions::default()
    };
    let progress = quiet();
    bucket.upload_file(&driver, "shop/small one.zip", &small, &options, &progress, &cancel).await.expect("sent");
    assert_eq!(fake.object("shop/small one.zip").as_deref(), Some(small_bytes.as_slice()));
    assert_eq!(fake.metadata("shop/small one.zip"), [("am-plan".to_owned(), "nightly".to_owned())]);
    assert!(driver.kept() >= 1, "the connection is kept for the next request");

    // 21 MiB : three parts of 8 MiB, the last one smaller ; the second part fails twice on its way.
    let (large, large_bytes) = file_of(folder.path(), "large.zip", 21 * 1024 * 1024);
    fake.fail_next("partNumber=2", 500, 2);
    let told = Arc::new(parking_lot::Mutex::new(Vec::<u64>::new()));
    let seen = Arc::clone(&told);
    let progress = move |done: u64, _: u64| seen.lock().push(done);
    let etag = bucket.upload_file(&driver, "shop/large.zip", &large, &options, &progress, &cancel).await.expect("sent");
    assert!(etag.ends_with("-3"), "an object of three parts : {etag}");
    assert_eq!(fake.object("shop/large.zip").map(|bytes| bytes == large_bytes), Some(true));
    assert_eq!(told.lock().last().copied(), Some(21 * 1024 * 1024));
    assert_eq!(fake.uploads_open(), 0);
    let tries = fake.requests().iter().filter(|line| line.contains("partNumber=2&")).count();
    assert_eq!(tries, 3, "the part failed twice, then went");
}

#[tokio::test]
async fn an_upload_which_fails_for_good_or_is_stopped_leaves_no_part_in_the_store() {
    let fake = Fake::start("backups").await;
    let bucket = fake.bucket();
    let driver = Driver::new().expect("a driver");
    let folder = tempfile::tempdir().expect("a folder");
    let (large, _) = file_of(folder.path(), "large.zip", 17 * 1024 * 1024);
    fake.fail_next("partNumber=3", 500, 10);
    let cancel = CancellationToken::new();
    let progress = quiet();
    let options = UploadOptions { parallel: 1, ..UploadOptions::default() };
    let error = bucket.upload_file(&driver, "x.zip", &large, &options, &progress, &cancel).await.expect_err("failed");
    assert_eq!(error.status, 500);
    assert_eq!(fake.uploads_open(), 0, "the upload was aborted");
    assert!(fake.object("x.zip").is_none());
    // Stopped before it starts : nothing goes.
    cancel.cancel();
    let stopped = bucket.upload_file(&driver, "y.zip", &large, &options, &progress, &cancel).await;
    assert!(stopped.is_err());
    assert_eq!(fake.uploads_open(), 0);
}

#[tokio::test]
async fn objects_are_listed_page_after_page_looked_at_brought_back_and_removed() {
    let fake = Fake::start("backups").await;
    let bucket = fake.bucket();
    let driver = Driver::new().expect("a driver");
    for (at, name) in ["shop/a.zip", "shop/a.json", "shop/b.zip", "shop/2026/c.zip", "blog/d.zip"].iter().enumerate() {
        fake.put_object(name, name.as_bytes(), 1_793_412_005_000 + i64::try_from(at).unwrap_or(0));
    }
    fake.set_page(2);
    let all = bucket.list_all(&driver, "shop/", 100).await.expect("listed");
    let keys: Vec<&str> = all.iter().map(|object| object.key.as_str()).collect();
    assert_eq!(keys, ["shop/2026/c.zip", "shop/a.json", "shop/a.zip", "shop/b.zip"]);
    assert_eq!(all[1].size, 11);
    assert!(all[0].last_modified > 1_793_412_000_000);
    let page = bucket.list(&driver, "shop/", Some("/"), None).await.expect("listed");
    assert_eq!(page.folders, ["shop/2026/"]);
    assert!(page.next.is_some());
    assert_eq!(bucket.list_all(&driver, "shop/", 3).await.expect("listed").len(), 3);

    let head = bucket.head(&driver, "shop/a.zip").await.expect("looked at").expect("there");
    assert_eq!(head.size, 10);
    assert!(bucket.head(&driver, "shop/none.zip").await.expect("looked at").is_none());
    assert_eq!(bucket.get_bytes(&driver, "shop/a.json", 100).await.expect("read"), b"shop/a.json");
    assert!(bucket.get_bytes(&driver, "shop/a.json", 3).await.is_err());

    let folder = tempfile::tempdir().expect("a folder");
    let large: Vec<u8> = (0..(3 * 1024 * 1024)).map(|at: usize| u8::try_from(at % 199).unwrap_or(0)).collect();
    fake.put_object("shop/large.zip", &large, 1_793_412_005_000);
    // The window is cut once on its way : asked again.
    fake.fail_next("GET /backups/shop/large.zip", 503, 1);
    let target = folder.path().join("back.zip");
    let progress = quiet();
    let written = bucket
        .download(&driver, "shop/large.zip", &target, &progress, &CancellationToken::new())
        .await
        .expect("brought back");
    assert_eq!(written, large.len() as u64);
    assert_eq!(std::fs::read(&target).expect("read"), large);
    assert!(bucket.download(&driver, "shop/none.zip", &target, &progress, &CancellationToken::new()).await.is_err());

    bucket.delete(&driver, "shop/a.zip").await.expect("removed");
    bucket.delete(&driver, "shop/a.zip").await.expect("an object which is not there is no error");
    assert!(fake.object("shop/a.zip").is_none());
}

#[tokio::test]
async fn a_link_downloads_without_the_keys_for_its_time_and_wrong_keys_are_said_so() {
    let fake = Fake::start("backups").await;
    let bucket = fake.bucket();
    fake.put_object("shop/a.zip", b"the archive", 1_793_412_005_000);
    let link = bucket.link("shop/a.zip", "a.zip", 600, crate::instance::now_millis()).expect("a link");
    let asked =
        crate::fetch::Asked { method: "GET".to_owned(), url: link.clone(), headers: Vec::new(), body: Vec::new() };
    let answered = crate::fetch::once(asked, std::time::Duration::from_secs(10), 1 << 20).await.expect("answered");
    assert_eq!((answered.status, answered.body.as_slice()), (200, b"the archive".as_slice()));
    // A link which was changed is refused.
    let changed = link.replace("filename%3D%22a.zip", "filename%3D%22b.zip");
    let asked = crate::fetch::Asked { method: "GET".to_owned(), url: changed, headers: Vec::new(), body: Vec::new() };
    let answered = crate::fetch::once(asked, std::time::Duration::from_secs(10), 1 << 20).await.expect("answered");
    assert_eq!(answered.status, 403);

    let driver = Driver::new().expect("a driver");
    let mut wrong = bucket.clone();
    wrong.keys.secret_key = "another secret".to_owned();
    let error = wrong.check(&driver).await.expect_err("refused");
    assert_eq!(error.code, "SignatureDoesNotMatch");
    assert_eq!(error.to_string(), "The secret key is not the one of this access key.");
    bucket.check(&driver).await.expect("the bucket is there");
    let missing = super::Bucket { name: "nothing".to_owned(), ..bucket };
    assert_eq!(missing.check(&driver).await.expect_err("no bucket").code, "NoSuchBucket");
}

/// A real store of S3 : `AM_TEST_S3_ENDPOINT` (a MinIO of the machine, a region of AWS…) with a bucket which is there,
/// `AM_TEST_S3_BUCKET`, and its keys `AM_TEST_S3_ACCESS_KEY` / `AM_TEST_S3_SECRET_KEY` ; `AM_TEST_S3_REGION`
/// (`us-east-1` when not said), `AM_TEST_S3_VIRTUAL_HOSTS=1` for a bucket in the name of the host.
fn real_store() -> Option<super::Bucket> {
    let said = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    Some(super::Bucket {
        endpoint: said("AM_TEST_S3_ENDPOINT")?,
        region: said("AM_TEST_S3_REGION").unwrap_or_else(|| "us-east-1".to_owned()),
        name: said("AM_TEST_S3_BUCKET")?,
        path_style: said("AM_TEST_S3_VIRTUAL_HOSTS").is_none(),
        keys: super::sign::Keys {
            access_key: said("AM_TEST_S3_ACCESS_KEY")?,
            secret_key: said("AM_TEST_S3_SECRET_KEY")?,
            session_token: said("AM_TEST_S3_SESSION_TOKEN"),
        },
    })
}

#[tokio::test]
async fn a_real_store_takes_what_a_backup_sends_and_gives_it_back() {
    let Some(bucket) = real_store() else { return };
    let driver = Driver::new().expect("a driver");
    let folder = tempfile::tempdir().expect("a folder");
    let cancel = CancellationToken::new();
    let progress = quiet();
    let prefix = format!("am-core-test-{}/", std::process::id());
    bucket.check(&driver).await.expect("the keys reach the bucket");

    // A small object, and one of 17 MiB in parts, its key with spaces and signs as the names of plans have them.
    let small = format!("{prefix}small.json");
    let json = vec![("content-type".to_owned(), "application/json".to_owned())];
    bucket.put(&driver, &small, b"{\"a\":1}".to_vec(), json).await.expect("put");
    let (large, large_bytes) = file_of(folder.path(), "large.zip", 17 * 1024 * 1024);
    let key = format!("{prefix}Shop nightly+1/db-shop (1)=x.zip");
    let headers = vec![("x-amz-meta-am-sha256".to_owned(), "abc".to_owned())];
    let options = UploadOptions { headers, ..UploadOptions::default() };
    let etag = bucket.upload_file(&driver, &key, &large, &options, &progress, &cancel).await.expect("sent in parts");
    assert!(etag.contains('-'), "an object of parts : {etag}");

    // Listed, described, read whole, brought back by ranges, and downloaded through a link.
    let listed = bucket.list_all(&driver, &prefix, 100).await.expect("listed");
    let mut keys: Vec<&str> = listed.iter().map(|object| object.key.as_str()).collect();
    keys.sort_unstable();
    assert_eq!(keys, [key.as_str(), small.as_str()]);
    let head = bucket.head(&driver, &key).await.expect("asked").expect("there");
    assert_eq!(head.size, large_bytes.len() as u64);
    assert!(head.metadata.contains(&("am-sha256".to_owned(), "abc".to_owned())), "{:?}", head.metadata);
    assert_eq!(bucket.get_bytes(&driver, &small, 1024).await.expect("read"), b"{\"a\":1}");
    let target = folder.path().join("back.zip");
    let written = bucket.download(&driver, &key, &target, &progress, &cancel).await.expect("downloaded");
    assert_eq!(written, large_bytes.len() as u64);
    assert!(std::fs::read(&target).expect("read") == large_bytes, "the same bytes");
    let link = bucket.link(&small, "small.json", 300, crate::instance::now_millis()).expect("a link");
    let asked = crate::fetch::Asked { method: "GET".to_owned(), url: link, headers: Vec::new(), body: Vec::new() };
    let answered = crate::fetch::once(asked, std::time::Duration::from_secs(30), 1024).await.expect("answered");
    assert_eq!((answered.status, answered.body.as_slice()), (200, b"{\"a\":1}".as_slice()));

    // Removed : nothing of the test stays in the bucket.
    bucket.delete(&driver, &key).await.expect("removed");
    bucket.delete(&driver, &small).await.expect("removed");
    assert!(bucket.list_all(&driver, &prefix, 100).await.expect("listed").is_empty());
    assert!(bucket.head(&driver, &key).await.expect("asked").is_none());
}
