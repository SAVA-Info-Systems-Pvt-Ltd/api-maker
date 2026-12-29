//! Resumable uploads (TUS 1.0.0). The live test needs a database with Storage's schema (`AM_TEST_SUPABASE_DB`).

use std::sync::Arc;

use serde_json::json;

use super::*;

#[test]
fn the_metadata_of_an_upload_is_read() {
    let encode = |text: &str| base64::engine::general_purpose::STANDARD.encode(text);
    let text = format!(
        "bucketName {},objectName {}, contentType {},empty",
        encode("docs"),
        encode("a/b c.txt"),
        encode("text/plain")
    );
    let read = metadata_of(&text).unwrap();
    assert_eq!(read[0], ("bucketName".to_owned(), "docs".to_owned()));
    assert_eq!(read[1], ("objectName".to_owned(), "a/b c.txt".to_owned()));
    assert_eq!(read[2], ("contentType".to_owned(), "text/plain".to_owned()));
    assert_eq!(read[3], ("empty".to_owned(), String::new()));
    for wrong in ["bad !!!notbase64", "", "a YQ==,a Yg==", "a YQ== more", ",a YQ=="] {
        assert_eq!(metadata_of(wrong), None, "{wrong}");
    }
}

/// A project whose database nobody asks.
fn project(folder: &std::path::Path) -> Context {
    let own = folder.join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    let settings = "[project]\nname = \"t\"\n\n[db]\nurl = \"postgresql://u:p@127.0.0.1:1/p\"\n";
    std::fs::write(own.join("config.toml"), settings).unwrap();
    Context::of_folder(&own, &|_| None).unwrap()
}

#[test]
fn a_client_is_told_what_this_server_takes() {
    let folder = tempfile::tempdir().unwrap();
    let reply = capabilities(&project(folder.path()));
    assert_eq!(reply.status, 204);
    let header = |name: &str| reply.headers.iter().find(|(found, _)| found == name).map(|(_, value)| value.clone());
    assert_eq!(header("tus-resumable").as_deref(), Some("1.0.0"));
    assert_eq!(header("tus-version").as_deref(), Some("1.0.0"));
    assert!(header("tus-extension").is_some_and(|extensions| extensions.contains("creation-defer-length")));
    assert_eq!(header("tus-max-size").as_deref(), Some("52428800"));
    assert!(header("access-control-expose-headers").is_some_and(|exposed| exposed.contains("Upload-Offset")));
}

#[test]
fn an_id_is_one_of_this_server() {
    let folder = tempfile::tempdir().unwrap();
    let context = project(folder.path());
    assert!(folder_of(&context, "0123abcd").is_some());
    for wrong in ["", "../x", "a/b", "a.b", &"x".repeat(65)] {
        assert!(folder_of(&context, wrong).is_none(), "{wrong}");
    }
}

fn header<'a>(reply: &'a Reply, name: &str) -> Option<&'a str> {
    reply.headers.iter().find(|(found, _)| found == name).map(|(_, value)| value.as_str())
}

fn asked(context: &Context, key: &str, method: &str, path: &str, headers: &[(&str, String)], body: &[u8]) -> Asked {
    let mut all = vec![
        ("apikey".to_owned(), key.to_owned()),
        ("authorization".to_owned(), format!("Bearer {key}")),
        ("tus-resumable".to_owned(), "1.0.0".to_owned()),
        ("host".to_owned(), format!("127.0.0.1:{}", context.project.port)),
    ];
    all.extend(headers.iter().map(|(name, value)| ((*name).to_owned(), value.clone())));
    Asked {
        method: method.to_owned(),
        path: path.to_owned(),
        query: String::new(),
        headers: all,
        body: Bytes::from(body.to_vec()),
        remote: std::net::IpAddr::from([127, 0, 0, 1]),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_is_uploaded_in_pieces_as_tus_sends_it() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("config.toml"), format!("[project]\nname = \"tus\"\n\n[db]\nurl = \"{url}\"\n")).unwrap();
    let context = Arc::new(Context::of_folder(&own, &|_| None).unwrap());
    let now = chrono::Utc::now().timestamp();
    let service = context.keys.service_role_key.clone();
    let bucket = format!("tus{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let made = super::super::storage::handle(
        &context,
        &asked(
            &context,
            &service,
            "POST",
            "/storage/v1/bucket",
            &[("content-type", "application/json".to_owned())],
            json!({ "id": bucket, "name": bucket, "file_size_limit": 64, "allowed_mime_types": ["text/*"] })
                .to_string()
                .as_bytes(),
        ),
        now,
    )
    .await;
    assert_eq!(made.status, 200, "{}", String::from_utf8_lossy(&made.body));
    let encode = |text: &str| base64::engine::general_purpose::STANDARD.encode(text);
    let metadata = |name: &str, kind: &str| {
        format!(
            "bucketName {},objectName {},contentType {},cacheControl {}",
            encode(&bucket),
            encode(name),
            encode(kind),
            encode("60")
        )
    };
    let storage = |asked: Asked| {
        let context = Arc::clone(&context);
        async move { super::super::storage::handle(&context, &asked, chrono::Utc::now().timestamp()).await }
    };

    // Made, then two pieces : the second one at the wrong place first.
    let create = asked(
        &context,
        &service,
        "POST",
        "/storage/v1/upload/resumable",
        &[("upload-length", "11".to_owned()), ("upload-metadata", metadata("notes/hello.txt", "text/plain"))],
        b"",
    );
    let reply = storage(create).await;
    assert_eq!(reply.status, 201, "{}", String::from_utf8_lossy(&reply.body));
    let location = header(&reply, "location").expect("a location").to_owned();
    assert!(
        location.starts_with(&format!("http://127.0.0.1:{}/storage/v1/upload/resumable/", context.project.port)),
        "{location}"
    );
    let path = location.split_once("/storage/v1").map(|(_, path)| format!("/storage/v1{path}")).unwrap();
    let piece = |offset: &str, bytes: &[u8]| {
        asked(
            &context,
            &service,
            "PATCH",
            &path,
            &[("upload-offset", offset.to_owned()), ("content-type", "application/offset+octet-stream".to_owned())],
            bytes,
        )
    };
    let reply = storage(piece("0", b"hello ")).await;
    assert_eq!((reply.status, header(&reply, "upload-offset")), (204, Some("6")));
    let reply = storage(piece("0", b"again")).await;
    assert_eq!((reply.status, &reply.body[..]), (409, &b"Upload-Offset conflict\n"[..]));
    let reply = storage(asked(&context, &service, "HEAD", &path, &[], b"")).await;
    assert_eq!(
        (reply.status, header(&reply, "upload-offset"), header(&reply, "upload-length")),
        (200, Some("6"), Some("11"))
    );
    let reply = storage(piece("6", b"world")).await;
    assert_eq!((reply.status, header(&reply, "upload-offset")), (204, Some("11")));
    assert_eq!(header(&reply, "tus-complete"), Some("1"));
    assert!(header(&reply, "supabase-object-id").is_some_and(|id| uuid::Uuid::parse_str(id).is_ok()));
    // The file is there, as an upload of Storage makes it ; the upload says that it is whole.
    let file =
        storage(asked(&context, &service, "GET", &format!("/storage/v1/object/{bucket}/notes/hello.txt"), &[], b""))
            .await;
    assert_eq!((file.status, &file.body[..]), (200, &b"hello world"[..]));
    assert_eq!(header(&file, "cache-control"), Some("max-age=60"));
    let reply = storage(asked(&context, &service, "HEAD", &path, &[], b"")).await;
    assert_eq!((reply.status, header(&reply, "upload-offset")), (200, Some("11")));
    assert!(header(&reply, "supabase-object-version-id").is_some());

    // The bytes with the creation : one request.
    let whole = asked(
        &context,
        &service,
        "POST",
        "/storage/v1/upload/resumable",
        &[
            ("upload-length", "3".to_owned()),
            ("upload-metadata", metadata("one.txt", "text/plain")),
            ("content-type", "application/offset+octet-stream".to_owned()),
        ],
        b"abc",
    );
    let reply = storage(whole).await;
    assert_eq!((reply.status, header(&reply, "upload-offset")), (201, Some("3")));
    let file =
        storage(asked(&context, &service, "GET", &format!("/storage/v1/object/{bucket}/one.txt"), &[], b"")).await;
    assert_eq!(&file.body[..], b"abc");

    // The limits of the bucket are checked when the upload is made.
    let large = asked(
        &context,
        &service,
        "POST",
        "/storage/v1/upload/resumable",
        &[("upload-length", "65".to_owned()), ("upload-metadata", metadata("big.txt", "text/plain"))],
        b"",
    );
    // TUS answers an error with the status Storage names and its message as the body, as storage-api's TUS server.
    let refused = storage(large).await;
    assert_eq!(refused.status, 413, "{:?}", refused.body);
    assert!(!refused.body.is_empty() && refused.body[0] != b'{', "{:?}", refused.body);
    let image = asked(
        &context,
        &service,
        "POST",
        "/storage/v1/upload/resumable",
        &[("upload-length", "5".to_owned()), ("upload-metadata", metadata("a.png", "image/png"))],
        b"",
    );
    assert_eq!(storage(image).await.status, 415);
    // The policies decide who writes : anon has none on this bucket.
    let anon = context.keys.anon_key.clone();
    let not_allowed = asked(
        &context,
        &anon,
        "POST",
        "/storage/v1/upload/resumable",
        &[("upload-length", "5".to_owned()), ("upload-metadata", metadata("anon.txt", "text/plain"))],
        b"",
    );
    let refused = storage(not_allowed).await;
    assert_eq!(
        (refused.status, String::from_utf8_lossy(&refused.body).into_owned()),
        (403, "new row violates row-level security policy".to_owned())
    );

    // Bytes are added, and an upload forgotten, by whom the policies let write the file.
    let started = storage(asked(
        &context,
        &service,
        "POST",
        "/storage/v1/upload/resumable",
        &[("upload-length", "4".to_owned()), ("upload-metadata", metadata("later.txt", "text/plain"))],
        b"",
    ))
    .await;
    let path = header(&started, "location")
        .and_then(|location| location.split_once("/storage/v1"))
        .map(|(_, path)| format!("/storage/v1{path}"))
        .unwrap();
    let bytes = [("upload-offset", "0".to_owned()), ("content-type", "application/offset+octet-stream".to_owned())];
    assert_eq!(storage(asked(&context, &anon, "PATCH", &path, &bytes, b"abcd")).await.status, 403);
    assert_eq!(storage(asked(&context, &anon, "DELETE", &path, &[], b"")).await.status, 403);
    assert_eq!(storage(asked(&context, &service, "DELETE", &path, &[], b"")).await.status, 204);
    assert_eq!(storage(asked(&context, &service, "HEAD", &path, &[], b"")).await.status, 404);
    // A client of another version of TUS, and the capabilities without a key.
    let mut old = asked(&context, &service, "HEAD", &path, &[], b"");
    old.headers.retain(|(name, _)| name != "tus-resumable");
    old.headers.push(("tus-resumable".to_owned(), "0.2.2".to_owned()));
    assert_eq!(storage(old).await.status, 400);
    let mut none = asked(&context, &service, "HEAD", &path, &[], b"");
    none.headers.retain(|(name, _)| name != "tus-resumable");
    assert_eq!(storage(none).await.status, 412);
    let mut options = asked(&context, "", "OPTIONS", "/storage/v1/upload/resumable", &[], b"");
    options.headers.clear();
    assert_eq!(storage(options).await.status, 204);
}

/// Policies which let everybody read and add files of a bucket, and nobody change one : a file which is there is not
/// replaced, by a plain upload or by one in pieces, and Storage says that a policy refused it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_is_replaced_by_whom_a_policy_lets_update_it() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("config.toml"), format!("[project]\nname = \"add\"\n\n[db]\nurl = \"{url}\"\n")).unwrap();
    let context = Arc::new(Context::of_folder(&own, &|_| None).unwrap());
    let (service, anon) = (context.keys.service_role_key.clone(), context.keys.anon_key.clone());
    let bucket = format!("add{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let storage = |asked: Asked| {
        let context = Arc::clone(&context);
        async move {
            let reply = super::super::storage::handle(&context, &asked, chrono::Utc::now().timestamp()).await;
            (reply.status, String::from_utf8_lossy(&reply.body).into_owned())
        }
    };
    let json = ("content-type", "application/json".to_owned());
    let made = json!({ "id": bucket, "name": bucket }).to_string();
    let made = storage(asked(&context, &service, "POST", "/storage/v1/bucket", &[json], made.as_bytes())).await;
    assert_eq!(made.0, 200, "{}", made.1);
    let policy = |name: &str, rule: &str| format!("CREATE POLICY {bucket}_{name} ON storage.objects {rule};");
    let of_bucket = format!("(bucket_id = '{bucket}')");
    context
        .sql_script(&format!(
            "{}{}",
            policy("reads", &format!("FOR SELECT TO anon USING {of_bucket}")),
            policy("adds", &format!("FOR INSERT TO anon WITH CHECK {of_bucket}")),
        ))
        .await
        .unwrap();
    let path = format!("/storage/v1/object/{bucket}/one.txt");
    let text = ("content-type", "text/plain".to_owned());
    let upsert = ("x-upsert", "true".to_owned());
    let upload = |method: &str, headers: &[(&str, String)]| asked(&context, &anon, method, &path, headers, b"hello");
    let encode = |text: &str| base64::engine::general_purpose::STANDARD.encode(text);
    let metadata = format!("bucketName {},objectName {}", encode(&bucket), encode("one.txt"));
    let pieces = [("upload-length", "5".to_owned()), ("upload-metadata", metadata), ("x-upsert", "true".to_owned())];
    let in_pieces = || asked(&context, &anon, "POST", "/storage/v1/upload/resumable", &pieces, b"");

    assert_eq!(storage(upload("POST", &[text.clone(), upsert.clone()])).await.0, 200);
    let refused = json!({ "statusCode": "403", "error": "Unauthorized",
        "message": "new row violates row-level security policy", "code": "AccessDenied" });
    for asked in [upload("PUT", std::slice::from_ref(&text)), upload("POST", &[text.clone(), upsert])] {
        let (status, said) = storage(asked).await;
        assert_eq!((status, serde_json::from_str(&said).ok()), (400, Some(refused.clone())));
    }
    let (_, said) = storage(upload("POST", std::slice::from_ref(&text))).await;
    assert!(said.contains("KeyAlreadyExists"), "without an upsert the name is taken : {said}");
    let by_policy = "new row violates row-level security policy".to_owned();
    assert_eq!(storage(in_pieces()).await, (403, by_policy));

    // With a policy for it, both replace the file.
    context.sql_script(&policy("changes", &format!("FOR UPDATE TO anon USING {of_bucket}"))).await.unwrap();
    assert_eq!(storage(upload("PUT", &[text])).await.0, 200);
    assert_eq!(storage(in_pieces()).await.0, 201);
    let gone = ["reads", "adds", "changes"].map(|name| format!("DROP POLICY {bucket}_{name} ON storage.objects;"));
    context.sql_script(&gone.concat()).await.unwrap();
}
