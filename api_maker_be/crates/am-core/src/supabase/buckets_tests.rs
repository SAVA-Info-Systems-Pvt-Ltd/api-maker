//! `[storage.buckets]` : the files of an `objects_path` and their metadata, read and checked as the Supabase CLI does ;
//! and, with a database with Supabase's roles (`AM_TEST_SUPABASE_DB`), the buckets made, set again and filled at the
//! start of the project.

use std::sync::Arc;

use super::*;

/// An app with these files below `supabase/`.
fn files(paths: &[(&str, &[u8])]) -> tempfile::TempDir {
    let app = tempfile::tempdir().unwrap();
    for (path, bytes) in paths {
        let path = app.path().join("supabase").join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    app
}

#[test]
fn the_files_of_an_objects_path_are_found_as_the_supabase_cli_finds_them() {
    let app = files(&[
        ("images/b.png", b"b"),
        ("images/a.png", b"a"),
        ("images/icons/x.svg", b"<svg/>"),
        ("images/.DS_Store", b"os"),
        ("images/icons/Thumbs.db", b"os"),
        ("images/icons/desktop.ini", b"os"),
        ("readme.md", b"# one file"),
    ]);
    let supabase = app.path().join("supabase");
    #[cfg(unix)]
    std::os::unix::fs::symlink(supabase.join("readme.md"), supabase.join("images/link.md")).unwrap();
    let found = uploads_of(&supabase, "./images").unwrap();
    let keys: Vec<(&str, &str)> = found.iter().map(|upload| (upload.key.as_str(), upload.shown.as_str())).collect();
    assert_eq!(
        keys,
        [
            ("a.png", "supabase/images/a.png"),
            ("b.png", "supabase/images/b.png"),
            ("icons/x.svg", "supabase/images/icons/x.svg")
        ],
        "links and what an operating system leaves are not uploaded"
    );
    assert_eq!(found[0].path, supabase.join("images/a.png"));
    // One file : its name is its key.
    let one = uploads_of(&supabase, "readme.md").unwrap();
    assert_eq!((one[0].key.as_str(), one[0].shown.as_str()), ("readme.md", "supabase/readme.md"));
    // A path which is not there is said.
    assert!(uploads_of(&supabase, "./nothing").unwrap_err().starts_with("supabase/nothing : "));
}

#[test]
fn the_metadata_of_the_files_is_checked_as_the_supabase_cli_checks_it() {
    let app = files(&[
        ("images/a.png", b"a"),
        ("images/icons/x.svg", b"<svg/>"),
        ("meta/good.json", br#"{ "a.png": { "owner": "ann" }, "icons/x.svg": { "kind": "icon" } }"#),
        ("meta/unknown.json", br#"{ "a.png": {}, "b.png": {}, "c.png": {} }"#),
        ("meta/not-objects.json", br#"{ "a.png": "ann", "icons/x.svg": 1 }"#),
        ("meta/list.json", b"[]"),
        ("meta/broken.json", b"{ nope"),
        ("images/meta.json", b"{}"),
    ]);
    let supabase = app.path().join("supabase");
    let uploads = uploads_of(&supabase, "./images").unwrap();
    let read = |path: &str| metadata_of_uploads(&supabase, "pics", path, "supabase/images", &uploads);
    let good = read("./meta/good.json").unwrap();
    assert_eq!(Value::Object(good), json!({ "a.png": { "owner": "ann" }, "icons/x.svg": { "kind": "icon" } }));
    let start = "Invalid objects_metadata_path for bucket pics: ";
    assert_eq!(
        read("./meta/unknown.json").unwrap_err(),
        format!(
            "{start}supabase/meta/unknown.json lists keys with no matching file under supabase/images: b.png, c.png. Keys must be exact object paths, such as a.png, with / separators."
        )
    );
    assert_eq!(
        read("./meta/not-objects.json").unwrap_err(),
        format!("{start}supabase/meta/not-objects.json has non-object metadata for keys: a.png, icons/x.svg.")
    );
    assert_eq!(
        read("./meta/list.json").unwrap_err(),
        format!("{start}supabase/meta/list.json must contain a JSON object.")
    );
    assert_eq!(read("./meta/broken.json").unwrap_err(), format!("{start}supabase/meta/broken.json is not valid JSON."));
    assert_eq!(read("./meta/none.json").unwrap_err(), format!("{start}supabase/meta/none.json does not exist."));
    assert_eq!(read("./meta").unwrap_err(), format!("{start}supabase/meta is not a file."));
    assert_eq!(
        read("./images/meta.json").unwrap_err(),
        format!("{start}supabase/images/meta.json is inside objects_path for bucket pics.")
    );
    let large = format!(r#"{{ "a.png": {{ "text": "{}" }} }}"#, "x".repeat(MOST_METADATA));
    std::fs::write(supabase.join("meta/large.json"), large).unwrap();
    assert_eq!(
        read("./meta/large.json").unwrap_err(),
        format!("{start}supabase/meta/large.json has metadata over 6000 bytes of JSON for keys: a.png.")
    );
    assert!(is_bucket_name("avatars") && is_bucket_name("My Files (2)") && is_bucket_name("a.b-c_d"));
    assert!(!is_bucket_name("a/b") && !is_bucket_name("é") && !is_bucket_name("a#b"));
}

/// A project of a scratch database whose settings name these buckets, with files below `supabase/`.
fn project(url: &str, buckets: &str, paths: &[(&str, &[u8])]) -> (tempfile::TempDir, Arc<Context>) {
    let app = files(paths);
    let own = app.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("config.toml"), format!("[project]\nname = \"buckets\"\n\n[db]\nurl = \"{url}\"\n"))
        .unwrap();
    std::fs::write(
        app.path().join("supabase").join("config.toml"),
        format!("project_id = \"buckets\"\n\n[storage]\nfile_size_limit = \"10MiB\"\n\n{buckets}"),
    )
    .unwrap();
    let context = Arc::new(Context::of_folder(&own, &|_| None).unwrap());
    (app, context)
}

/// A bucket's settings as its row says them, and its files with their types and metadata.
async fn state(context: &Context, bucket: &str) -> (String, String) {
    let row = context
        .sql(
            "SELECT public || ' ' || coalesce(file_size_limit::text, '-') || ' ' || coalesce(array_to_string(allowed_mime_types, ','), '-') \
             FROM storage.buckets WHERE id = $1::text",
            &[Some(bucket.to_owned())],
        )
        .await
        .unwrap();
    let objects = context
        .sql(
            "SELECT coalesce(string_agg(name || ' ' || (metadata ->> 'mimetype') || ' ' || (metadata ->> 'cacheControl') || ' ' \
             || coalesce(user_metadata, '{}'::jsonb)::text, ' ; ' ORDER BY name), '') FROM storage.objects WHERE bucket_id = $1::text",
            &[Some(bucket.to_owned())],
        )
        .await
        .unwrap();
    let first = |rows: &crate::engine::postgres::Rows| {
        rows.rows.first().and_then(|row| row.first().cloned().flatten()).unwrap_or_default()
    };
    (first(&row), first(&objects))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_buckets_of_the_settings_are_made_set_and_filled_as_supabase_start_does() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let suffix = &uuid::Uuid::new_v4().simple().to_string()[..8];
    let (pics, plain) = (format!("pics-{suffix}"), format!("plain-{suffix}"));
    let settings = |public: bool| {
        format!(
            "[storage.buckets.{pics}]\npublic = {public}\nfile_size_limit = \"1MiB\"\nallowed_mime_types = [\"image/png\", \"image/svg+xml\"]\n\
             objects_path = \"./images\"\nobjects_metadata_path = \"./images.json\"\n\n[storage.buckets.{plain}]\n"
        )
    };
    let paths: [(&str, &[u8]); 4] = [
        ("images/a.png", include_bytes!("testdata/photo.png")),
        ("images/icons/x.svg", b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>"),
        ("images/.DS_Store", b"os"),
        ("images.json", br#"{ "a.png": { "owner": "ann" } }"#),
    ];
    let (app, context) = project(&url, &settings(true), &paths);
    let said = seed_buckets(&context).await.unwrap();
    assert_eq!(
        said,
        [
            format!("Creating Storage bucket: {pics}"),
            format!("Creating Storage bucket: {plain}"),
            format!("Uploading: supabase/images/a.png => {pics}/a.png"),
            format!("Uploading: supabase/images/icons/x.svg => {pics}/icons/x.svg"),
        ]
    );
    let (row, objects) = state(&context, &pics).await;
    assert_eq!(row, "true 1048576 image/png,image/svg+xml");
    assert_eq!(objects, r#"a.png image/png max-age=3600 {"owner": "ann"} ; icons/x.svg image/svg+xml max-age=3600 {}"#);
    assert_eq!(
        state(&context, &plain).await,
        ("false 10485760 -".to_owned(), String::new()),
        "the defaults of the CLI"
    );
    // The bytes are the file's : a public bucket serves them.
    let now = chrono::Utc::now().timestamp();
    let served = handle(
        &context,
        &Asked {
            method: "GET".to_owned(),
            path: format!("/storage/v1/object/public/{pics}/a.png"),
            query: String::new(),
            headers: Vec::new(),
            body: Bytes::new(),
            remote: std::net::IpAddr::from([127, 0, 0, 1]),
        },
        now,
    )
    .await;
    assert_eq!(served.status, 200, "{}", String::from_utf8_lossy(&served.body));
    assert_eq!(served.body.as_ref(), include_bytes!("testdata/photo.png"));

    // Started again : the buckets are set again, a file with the same bytes is left as it is, a changed one replaced.
    std::fs::write(
        app.path().join("supabase/images/icons/x.svg"),
        b"<svg xmlns=\"http://www.w3.org/2000/svg\"><g/></svg>",
    )
    .unwrap();
    std::fs::write(
        app.path().join("supabase/config.toml"),
        format!("project_id = \"buckets\"\n\n[storage]\nfile_size_limit = \"10MiB\"\n\n{}", settings(false)),
    )
    .unwrap();
    let again = Arc::new(Context::of_folder(&app.path().join("api_maker"), &|_| None).unwrap());
    assert_eq!(
        seed_buckets(&again).await.unwrap(),
        [
            format!("Updating Storage bucket: {pics}"),
            format!("Updating Storage bucket: {plain}"),
            format!("Uploading: supabase/images/icons/x.svg => {pics}/icons/x.svg"),
        ]
    );
    assert_eq!(state(&again, &pics).await.0, "false 1048576 image/png,image/svg+xml");
    // A file the bucket does not take stops the seeding, in the words of Storage.
    std::fs::write(app.path().join("supabase/images/notes.txt"), b"text").unwrap();
    let refused = seed_buckets(&again).await.unwrap_err();
    assert!(
        refused.contains(&format!("supabase/images/notes.txt => {pics}/notes.txt")) && refused.contains("text/plain"),
        "{refused}"
    );
    // A bucket larger than Storage allows : nothing is changed.
    std::fs::write(
        app.path().join("supabase/config.toml"),
        format!("project_id = \"buckets\"\n\n[storage]\nfile_size_limit = \"1MB\"\n\n[storage.buckets.{plain}]\nfile_size_limit = \"2MB\"\n"),
    )
    .unwrap();
    let larger = Arc::new(Context::of_folder(&app.path().join("api_maker"), &|_| None).unwrap());
    assert_eq!(
        seed_buckets(&larger).await.unwrap_err(),
        format!(
            "storage.buckets.{plain}.file_size_limit (2MB) exceeds storage.file_size_limit (1MB).\nRaise storage.file_size_limit or lower the bucket limit."
        )
    );
    // Not written : not changed. The public bucket stays public when the settings leave `public` out.
    std::fs::write(
        app.path().join("supabase/config.toml"),
        format!("project_id = \"buckets\"\n\n[storage.buckets.{pics}]\nfile_size_limit = \"1MiB\"\n"),
    )
    .unwrap();
    let silent = Arc::new(Context::of_folder(&app.path().join("api_maker"), &|_| None).unwrap());
    again.sql("UPDATE storage.buckets SET public = true WHERE id = $1::text", &[Some(pics.clone())]).await.unwrap();
    assert_eq!(seed_buckets(&silent).await.unwrap(), [format!("Updating Storage bucket: {pics}")]);
    assert_eq!(state(&silent, &pics).await.0, "true 1048576 -");
    for bucket in [&pics, &plain] {
        let _ = again.sql("DELETE FROM storage.objects WHERE bucket_id = $1::text", &[Some(bucket.clone())]).await;
        let _ = again.sql("DELETE FROM storage.buckets WHERE id = $1::text", &[Some(bucket.clone())]).await;
    }
}
