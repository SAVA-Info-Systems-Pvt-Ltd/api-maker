//! The two places of the bytes of Storage : a folder, and a bucket of S3 (the store of the tests, which checks every
//! signature as S3 does).

use am_supabase::config::Project;

use super::*;
use crate::s3::fake::Fake;

fn project(text: &str, env: &[(&str, &str)]) -> Result<Project, String> {
    let env: Vec<(String, String)> =
        env.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
    Project::read(Some(text), None, &move |name| {
        env.iter().find(|(found, _)| found == name).map(|(_, value)| value.clone())
    })
}

fn backend(text: &str) -> Result<Backend, String> {
    Backend::of(&project(text, &[])?, Path::new("/tmp/storage"))
}

/// A backend of S3 on the store of a test.
fn on_fake(fake: &Fake, prefix: &str) -> Backend {
    let bucket = fake.bucket();
    let keys = crate::s3::fake::keys();
    let text = format!(
        "[storage]\nbackend = \"s3\"\n\n[storage.s3]\nbucket = \"{}\"\nendpoint = \"{}\"\nregion = \"{}\"\n\
         access_key_id = \"env(KEY_ID)\"\nsecret_access_key = \"env(KEY_SECRET)\"\nprefix = \"{prefix}\"\nforce_path_style = true\n",
        bucket.name, bucket.endpoint, bucket.region
    );
    let project =
        project(&text, &[("KEY_ID", &keys.access_key), ("KEY_SECRET", &keys.secret_key)]).expect("settings of S3");
    Backend::of(&project, Path::new("/tmp/storage")).expect("a backend of S3")
}

#[test]
fn a_place_never_climbs_out_of_its_folder() {
    assert_eq!(place("avatars", "u1/me.png", "v1").as_deref(), Some("avatars/u1/me.png/v1"));
    assert_eq!(place("avatars", "me.png", "").as_deref(), Some("avatars/me.png"), "a row of an old Supabase");
    // Names Storage takes : the folder some clients make, two slashes in a row.
    assert_eq!(place("avatars", "u1/", "v1").as_deref(), Some("avatars/u1//v1"));
    assert_eq!(place("avatars", "a//b.png", "v").as_deref(), Some("avatars/a//b.png/v"));
    for (bucket, name, version) in [
        ("..", "a.png", "v"),
        ("avatars", "../a.png", "v"),
        ("avatars", "a/../../b", "v"),
        ("avatars", "a.png", ".."),
        ("avatars", "a.png", "v/../w"),
        ("a/b", "a.png", "v"),
        ("", "a.png", "v"),
        ("avatars", "", "v"),
        ("avatars", "/", "v"),
        ("avatars", "a\n.png", "v"),
        ("avatars", "a/./b.png", "v"),
    ] {
        assert_eq!(place(bucket, name, version), None, "{bucket} {name} {version}");
    }
}

#[test]
fn the_settings_say_where_the_bytes_go() {
    assert!(matches!(backend("").unwrap(), Backend::Folder(folder) if folder == Path::new("/tmp/storage")));
    assert!(matches!(backend("[storage]\nbackend = \"folder\"\n").unwrap(), Backend::Folder(_)));
    assert!(matches!(backend("[storage]\nbackend = \"local\"\n").unwrap(), Backend::Folder(_)));
    let error = backend("[storage]\nbackend = \"ftp\"\n").unwrap_err();
    assert_eq!(error, "[storage] backend is \"folder\" or \"s3\", not \"ftp\".");
    let error = backend("[storage]\nbackend = \"s3\"\n").unwrap_err();
    assert!(error.starts_with("[storage.s3] bucket is missing"), "{error}");
    let error = backend("[storage]\nbackend = \"s3\"\n[storage.s3]\nbucket = \"files\"\n").unwrap_err();
    assert!(error.starts_with("[storage.s3] access_key_id is missing"), "{error}");
    // A key named by env() which is not set is no key.
    let error = backend(
        "[storage]\nbackend = \"s3\"\n[storage.s3]\nbucket = \"files\"\naccess_key_id = \"env(NOT_SET)\"\nsecret_access_key = \"x\"\n",
    )
    .unwrap_err();
    assert!(error.starts_with("[storage.s3] access_key_id is missing"), "{error}");
    let error = backend(
        "[storage]\nbackend = \"s3\"\n[storage.s3]\nbucket = \"f\"\naccess_key_id = \"a\"\nsecret_access_key = \"b\"\nendpoint = \"s3.example.com\"\n",
    )
    .unwrap_err();
    assert!(error.contains("begins with https:// or http://"), "{error}");
    let error = backend(
        "[storage]\nbackend = \"s3\"\n[storage.s3]\nbucket = \"f\"\naccess_key_id = \"a\"\nsecret_access_key = \"b\"\nprefix = \"a/../b\"\n",
    )
    .unwrap_err();
    assert!(error.contains("prefix is a folder of the bucket"), "{error}");

    // Amazon S3 by its region, the keys from the environment, the prefix as a folder.
    let settings = project(
        "[storage]\nbackend = \"S3\"\n[storage.s3]\nbucket = \"team-files\"\nregion = \"eu-central-1\"\n\
         access_key_id = \"env(ID)\"\nsecret_access_key = \"env(SECRET)\"\nprefix = \"/storage-single-tenant/\"\n",
        &[("ID", "AKIAEXAMPLE"), ("SECRET", "secret")],
    )
    .unwrap();
    let made = Backend::of(&settings, Path::new("/tmp/storage")).unwrap();
    let Backend::S3(s3) = &made else { panic!("a bucket of S3") };
    assert_eq!(s3.bucket.endpoint, "https://s3.eu-central-1.amazonaws.com");
    assert_eq!(s3.bucket.keys.access_key, "AKIAEXAMPLE");
    assert!(!s3.bucket.path_style);
    assert_eq!(s3.prefix, "storage-single-tenant/");
    assert_eq!(s3.key("avatars/a.png/v1"), "storage-single-tenant/avatars/a.png/v1");
    // What the panel shows : never a key.
    let described = made.describe().to_string();
    assert!(described.contains("\"kind\":\"s3\"") && described.contains("team-files"), "{described}");
    assert!(!described.contains("AKIAEXAMPLE") && !described.contains("secret"), "{described}");
}

#[tokio::test]
async fn a_name_longer_than_a_file_system_takes_is_kept_too() {
    let folder = tempfile::tempdir().expect("a folder");
    let backend = Backend::Folder(folder.path().to_path_buf());
    let (long, other) = (format!("a/{}.txt", "é".repeat(200)), format!("a/{}.csv", "é".repeat(200)));
    for name in [&long, &other] {
        backend.write("b", name, "v1", name.as_bytes(), "text/plain").await.expect("written");
    }
    for name in [&long, &other] {
        assert_eq!(backend.read("b", name, "v1").await.expect("read"), name.as_bytes(), "{name}");
    }
    let mut pieces = std::fs::read_dir(folder.path().join("b").join("a"))
        .expect("a folder")
        .map(|entry| entry.unwrap().file_name().len());
    assert!(pieces.all(|length| length <= LONGEST));
    assert_eq!(below(folder.path(), "b/a.txt/v1"), folder.path().join("b/a.txt/v1"), "any other name as it is");
}

#[tokio::test]
async fn a_folder_keeps_one_file_per_version() {
    let folder = tempfile::tempdir().unwrap();
    let backend = Backend::Folder(folder.path().to_path_buf());
    backend.check().await.unwrap();
    assert_eq!(backend.read("files", "a.txt", "v1").await, Err(Unread::Missing));
    assert!(!backend.has("files", "a.txt", "v1").await.unwrap());
    backend.write("files", "docs/a.txt", "v1", b"one", "text/plain").await.unwrap();
    assert_eq!(std::fs::read(folder.path().join("files/docs/a.txt/v1")).unwrap(), b"one");
    assert!(backend.has("files", "docs/a.txt", "v1").await.unwrap());
    assert_eq!(backend.read("files", "docs/a.txt", "v1").await.unwrap(), b"one");
    // The folder of a name is no file of it.
    assert_eq!(backend.read("files", "docs", "a.txt").await, Err(Unread::Missing));

    backend.copy(("files", "docs/a.txt", "v1"), ("files", "b.txt", "v2"), "text/plain").await.unwrap();
    assert_eq!(backend.read("files", "b.txt", "v2").await.unwrap(), b"one");
    backend.rename(("files", "b.txt", "v2"), ("other", "c.txt", "v3"), "text/plain").await.unwrap();
    assert_eq!(backend.read("files", "b.txt", "v2").await, Err(Unread::Missing));
    assert_eq!(backend.read("other", "c.txt", "v3").await.unwrap(), b"one");
    assert_eq!(backend.copy(("files", "gone.txt", "v9"), ("files", "x", "v"), "").await, Err(Unread::Missing));

    // A file of this machine moves in.
    let outside = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(outside.path(), b"pulled").unwrap();
    backend.write_file("files", "p.bin", "v4", outside.path(), "").await.unwrap();
    assert_eq!(backend.read("files", "p.bin", "v4").await.unwrap(), b"pulled");
    assert!(!outside.path().exists(), "moved, not copied");

    backend.remove("files", "docs/a.txt", "v1").await.unwrap();
    backend.remove("files", "docs/a.txt", "v1").await.unwrap();
    assert!(!backend.has("files", "docs/a.txt", "v1").await.unwrap());
    backend.remove_bucket("files").await.unwrap();
    assert!(!folder.path().join("files").exists());
    assert!(folder.path().join("other").exists(), "another bucket stays");
    backend.remove_bucket("..").await.unwrap();
    assert!(folder.path().exists());
    assert!(backend.write("files", "../x", "v", b"no", "").await.is_err());
}

#[tokio::test]
async fn a_bucket_of_s3_keeps_one_object_per_version_below_its_prefix() {
    let fake = Fake::start("project-files").await;
    let backend = on_fake(&fake, "stub");
    backend.check().await.unwrap();
    assert_eq!(backend.read("avatars", "u1/me.png", "v1").await, Err(Unread::Missing));
    assert!(!backend.has("avatars", "u1/me.png", "v1").await.unwrap());

    backend.write("avatars", "u1/me.png", "v1", b"png bytes", "image/png").await.unwrap();
    assert_eq!(fake.keys_stored(), ["stub/avatars/u1/me.png/v1"]);
    assert!(backend.has("avatars", "u1/me.png", "v1").await.unwrap());
    assert_eq!(backend.read("avatars", "u1/me.png", "v1").await.unwrap(), b"png bytes");

    backend.copy(("avatars", "u1/me.png", "v1"), ("avatars", "u2/me.png", "v2"), "image/png").await.unwrap();
    backend.rename(("avatars", "u2/me.png", "v2"), ("docs", "moved.png", "v3"), "image/png").await.unwrap();
    assert_eq!(fake.keys_stored(), ["stub/avatars/u1/me.png/v1", "stub/docs/moved.png/v3"]);
    assert_eq!(fake.object("stub/docs/moved.png/v3").unwrap(), b"png bytes");

    // A file of this machine is sent, then removed.
    let outside = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(outside.path(), b"pulled bytes").unwrap();
    backend.write_file("docs", "big.bin", "v4", outside.path(), "application/octet-stream").await.unwrap();
    assert_eq!(fake.object("stub/docs/big.bin/v4").unwrap(), b"pulled bytes");
    assert!(!outside.path().exists());

    backend.remove("avatars", "u1/me.png", "v1").await.unwrap();
    backend.remove("avatars", "u1/me.png", "v1").await.unwrap();
    // Another program's object beside them stays : only the bucket's own go.
    fake.put_object("stub/docsandmore/x/v", b"x", 0);
    fake.put_object("other-tenant/docs/y/v", b"y", 0);
    backend.remove_bucket("docs").await.unwrap();
    assert_eq!(fake.keys_stored(), ["other-tenant/docs/y/v", "stub/docsandmore/x/v"]);
}

#[tokio::test]
async fn a_large_object_comes_in_windows() {
    let fake = Fake::start("big").await;
    let backend = on_fake(&fake, "");
    let size = usize::try_from(READ_WHOLE).unwrap() + 3 * 1024 * 1024 + 7;
    let bytes: Vec<u8> = (0..size).map(|at| u8::try_from(at % 251).unwrap()).collect();
    fake.put_object("films/a.mp4/v1", &bytes, 0);
    let read = backend.read("films", "a.mp4", "v1").await.unwrap();
    assert_eq!(read.len(), bytes.len());
    assert!(read == bytes, "the same bytes");
    assert!(
        fake.requests().iter().any(|request| request.starts_with("GET /big/films/a.mp4/v1")),
        "{:?}",
        fake.requests()
    );
}

#[tokio::test]
async fn a_bucket_which_refuses_its_keys_is_said() {
    let fake = Fake::start("files").await;
    let bucket = fake.bucket();
    let text = format!(
        "[storage]\nbackend = \"s3\"\n[storage.s3]\nbucket = \"files\"\nendpoint = \"{}\"\naccess_key_id = \"AKIAWRONG\"\n\
         secret_access_key = \"wrong\"\nforce_path_style = true\n",
        bucket.endpoint
    );
    let backend = Backend::of(&project(&text, &[]).unwrap(), Path::new("/tmp/storage")).unwrap();
    let error = backend.check().await.unwrap_err();
    assert!(error.starts_with(&format!("The bucket files at {}", bucket.endpoint)), "{error}");
    assert!(matches!(backend.read("a", "b", "c").await, Err(Unread::Failed(_))));
    assert!(backend.write("a", "b", "c", b"x", "").await.is_err());
}

/// A real store of S3, as `s3::store_tests` names it : `AM_TEST_S3_ENDPOINT`, `AM_TEST_S3_BUCKET`,
/// `AM_TEST_S3_ACCESS_KEY`, `AM_TEST_S3_SECRET_KEY` (`AM_TEST_S3_REGION`, `AM_TEST_S3_VIRTUAL_HOSTS=1`).
fn real_store(prefix: &str) -> Option<Backend> {
    let said = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    let text = format!(
        "[storage]\nbackend = \"s3\"\n[storage.s3]\nbucket = \"{}\"\nendpoint = \"{}\"\nregion = \"{}\"\n\
         access_key_id = \"{}\"\nsecret_access_key = \"{}\"\nprefix = \"{prefix}\"\nforce_path_style = {}\n",
        said("AM_TEST_S3_BUCKET")?,
        said("AM_TEST_S3_ENDPOINT")?,
        said("AM_TEST_S3_REGION").unwrap_or_else(|| "us-east-1".to_owned()),
        said("AM_TEST_S3_ACCESS_KEY")?,
        said("AM_TEST_S3_SECRET_KEY")?,
        said("AM_TEST_S3_VIRTUAL_HOSTS").is_none(),
    );
    Some(Backend::of(&project(&text, &[]).expect("settings of S3"), Path::new("/tmp/storage")).expect("a backend"))
}

#[tokio::test]
async fn a_real_store_keeps_the_files_of_storage() {
    let prefix = format!("am-storage-test-{}", uuid::Uuid::new_v4().simple());
    let Some(backend) = real_store(&prefix) else { return };
    backend.check().await.expect("the keys reach the bucket");
    assert_eq!(backend.read("avatars", "u1/me.png", "v1").await, Err(Unread::Missing));
    backend.write("avatars", "u1/me.png", "v1", b"png bytes", "image/png").await.unwrap();
    assert!(backend.has("avatars", "u1/me.png", "v1").await.unwrap());
    assert_eq!(backend.read("avatars", "u1/me.png", "v1").await.unwrap(), b"png bytes");
    // A name with spaces and signs, as people name files.
    backend.write("docs", "Plan nightly+1/a (1)=x é.txt", "v2", b"plan", "text/plain").await.unwrap();
    assert_eq!(backend.read("docs", "Plan nightly+1/a (1)=x é.txt", "v2").await.unwrap(), b"plan");
    backend.copy(("avatars", "u1/me.png", "v1"), ("avatars", "u2/me.png", "v3"), "image/png").await.unwrap();
    backend.rename(("avatars", "u2/me.png", "v3"), ("docs", "moved.png", "v4"), "image/png").await.unwrap();
    assert_eq!(backend.read("avatars", "u2/me.png", "v3").await, Err(Unread::Missing));
    assert_eq!(backend.read("docs", "moved.png", "v4").await.unwrap(), b"png bytes");
    // A large file, sent in parts and read back in windows.
    let size = usize::try_from(READ_WHOLE).unwrap() + 1024 * 1024 + 3;
    let bytes: Vec<u8> = (0..size).map(|at| u8::try_from(at % 253).unwrap()).collect();
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), &bytes).unwrap();
    backend.write_file("films", "a.mp4", "v5", file.path(), "video/mp4").await.unwrap();
    assert!(backend.read("films", "a.mp4", "v5").await.unwrap() == bytes, "the same bytes");
    for bucket in ["avatars", "docs", "films"] {
        backend.remove_bucket(bucket).await.unwrap();
    }
    assert!(!backend.has("avatars", "u1/me.png", "v1").await.unwrap());
    assert!(!backend.has("films", "a.mp4", "v5").await.unwrap());
}
