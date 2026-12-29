//! The S3 protocol of Storage. The live tests sign their requests with API Maker's own client of S3 (`crate::s3::sign`), and need a
//! database with Storage's schema (`AM_TEST_SUPABASE_DB`). The answers themselves are compared with the ones
//! of Supabase by `tools/supabase_compat` (`stories/s3.mjs`).

use std::sync::Arc;

use bytes::Bytes;

use super::*;
use crate::s3::sign;

fn asked(method: &str, path: &str, query: &str, headers: Vec<(String, String)>, body: Vec<u8>) -> Asked {
    Asked {
        method: method.to_owned(),
        path: path.to_owned(),
        query: query.to_owned(),
        headers,
        body: Bytes::from(body),
        remote: std::net::IpAddr::from([127, 0, 0, 1]),
    }
}

#[test]
fn a_path_is_a_bucket_and_a_file() {
    for (path, bucket, key) in [
        ("/docs/a/b%20c.txt", "docs", "a/b c.txt"),
        ("/docs", "docs", ""),
        ("/docs/", "docs", ""),
        ("/docs/folder/", "docs", "folder/"),
        ("/a%20b%2Fc", "a b/c", ""),
        ("", "", ""),
    ] {
        assert_eq!(bucket_and_key(path), (bucket.to_owned(), key.to_owned()), "{path}");
    }
}

#[test]
fn the_source_of_a_copy_is_read_as_clients_write_it() {
    let source = |text: &str| {
        let headers = vec![("x-amz-copy-source".to_owned(), text.to_owned())];
        source_of(&asked("PUT", "/", "", headers, Vec::new())).map_err(|error| error.code)
    };
    let is = |bucket: &str, key: &str| Ok((bucket.to_owned(), key.to_owned()));
    assert_eq!(source("/b/a%20b.txt"), is("b", "a b.txt"));
    assert_eq!(source("b/f/a+b.txt"), is("b", "f/a+b.txt"));
    assert_eq!(source("b%2Ff%2Fa.txt"), is("b", "f/a.txt"));
    assert_eq!(source("b/50%.txt"), is("b", "50%.txt"));
    assert_eq!(source("b/a.txt?versionId=x"), Err("NotSupported".to_owned()));
}

#[test]
fn the_range_of_a_head_is_read_as_s3_reads_it() {
    for (range, size, is) in [
        ("bytes=0-1", 8, Some((0, 1))),
        ("bytes=2-", 8, Some((2, 7))),
        ("bytes=-3", 8, Some((5, 7))),
        ("bytes=-30", 8, Some((0, 7))),
        ("bytes=0-99", 8, Some((0, 7))),
        ("bytes=5-1", 8, None),
        ("bytes=x", 8, None),
        ("bytes=0-0,2-2", 8, None),
        ("bytes=-5", 0, None),
        ("items=0-1", 8, None),
    ] {
        assert_eq!(range_of_a_head(range, size), Ok(is), "{range}");
    }
    assert_eq!(range_of_a_head("bytes=8-", 8).unwrap_err().status, "416");
}

#[test]
fn what_an_app_says_of_a_file_are_headers() {
    let row =
        json!({ "user_metadata": { "By": "Ann", "by": "Ben", "ü": "x", "name": "Jürgen", "n": 1, "line": "a\nb" } });
    let headers = said_by_the_app(&row);
    assert_eq!(
        headers,
        [("x-amz-meta-by".to_owned(), "Ann,Ben".to_owned()), ("x-amz-missing-meta".to_owned(), "4".to_owned())]
    );
    assert!(said_by_the_app(&json!({ "user_metadata": null })).is_empty());
}

#[test]
fn a_date_of_expires_is_read_however_it_is_written() {
    let date = Some("Wed, 21 Oct 2026 07:28:00 GMT".to_owned());
    for text in [
        "Wed, 21 Oct 2026 07:28:00 GMT",
        "21 Oct 2026 07:28:00 +0000",
        "2026-10-21T07:28:00Z",
        "2026-10-21T09:28:00.5+02:00",
    ] {
        assert_eq!(expires_of(Some(text)), date, "{text}");
    }
    assert_eq!(expires_of(Some("2026-10-21")).as_deref(), Some("Wed, 21 Oct 2026 00:00:00 GMT"));
    assert_eq!((expires_of(Some("tomorrow")), expires_of(Some("")), expires_of(None)), (None, None, None));
}

/// A request signed as AWS's SDKs sign one, with the project's access keys (or a session).
struct Client {
    context: Arc<Context>,
    keys: sign::Keys,
    host: String,
}

impl Client {
    async fn send(
        &self,
        method: &str,
        path: &str,
        query: &[(&str, &str)],
        headers: &[(&str, &str)],
        body: &[u8],
    ) -> Reply {
        let pairs: Vec<(String, String)> =
            query.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
        let full = format!("/storage/v1/s3{path}");
        let encoded = sign::uri_encode(&full, true);
        let extra: Vec<(String, String)> =
            headers.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
        let payload = sign::sha256_hex(body);
        let request = sign::Request { method, path: &encoded, query: &pairs, headers: &extra, payload: &payload };
        let signed = sign::headers(&self.keys, REGION, &self.host, &request, chrono::Utc::now().timestamp_millis());
        let mut all = vec![("host".to_owned(), self.host.clone())];
        all.extend(extra);
        all.extend(signed);
        let query_text = pairs
            .iter()
            .map(|(name, value)| {
                if value.is_empty() {
                    sign::uri_encode(name, false)
                } else {
                    format!("{}={}", sign::uri_encode(name, false), sign::uri_encode(value, false))
                }
            })
            .collect::<Vec<_>>()
            .join("&");
        handle(&self.context, &asked(method, &encoded, &query_text, all, body.to_vec()), chrono::Utc::now().timestamp())
            .await
    }
}

fn text(reply: &Reply) -> String {
    String::from_utf8_lossy(&reply.body).into_owned()
}

fn header<'a>(reply: &'a Reply, name: &str) -> Option<&'a str> {
    reply.headers.iter().find(|(found, _)| found == name).map(|(_, value)| value.as_str())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_operation_of_s3_works_on_the_files_of_storage() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("config.toml"), format!("[project]\nname = \"s3proj\"\n\n[db]\nurl = \"{url}\"\n"))
        .unwrap();
    let context = Arc::new(Context::of_folder(&own, &|_| None).unwrap());
    let project_keys = keys(&context);
    assert_eq!(keys(&context), project_keys, "made once, kept");
    let client = Client {
        context: Arc::clone(&context),
        keys: sign::Keys {
            access_key: project_keys.access_key_id.clone(),
            secret_key: project_keys.secret_access_key.clone(),
            session_token: None,
        },
        host: "127.0.0.1:54321".to_owned(),
    };
    let bucket = format!("s3b{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);

    // Buckets.
    assert_eq!(client.send("PUT", &format!("/{bucket}"), &[], &[], b"").await.status, 200);
    let again = client.send("PUT", &format!("/{bucket}"), &[], &[], b"").await;
    assert_eq!(again.status, 409, "{}", text(&again));
    assert!(text(&again).contains("<Code>BucketAlreadyOwnedByYou</Code>"));
    let listed = client.send("GET", "", &[], &[], b"").await;
    assert_eq!(listed.status, 200);
    assert!(text(&listed).contains(&format!("<Name>{bucket}</Name>")), "{}", text(&listed));
    assert_eq!(client.send("HEAD", &format!("/{bucket}"), &[], &[], b"").await.status, 200);
    assert_eq!(client.send("HEAD", "/no-such-bucket-here", &[], &[], b"").await.status, 404);

    // Objects : put, list with a delimiter and pages, get with a range, head, copy.
    for (key, body) in
        [("docs/a.txt", "hello world"), ("docs/b.txt", "second"), ("docs/deep/c.txt", "third"), ("top.txt", "top")]
    {
        let put = client
            .send("PUT", &format!("/{bucket}/{key}"), &[], &[("content-type", "text/plain")], body.as_bytes())
            .await;
        assert_eq!(put.status, 200, "{}", text(&put));
        assert!(header(&put, "etag").is_some_and(|etag| etag.starts_with('"')));
    }
    let list = client
        .send("GET", &format!("/{bucket}"), &[("list-type", "2"), ("prefix", "docs/"), ("delimiter", "/")], &[], b"")
        .await;
    let body = text(&list);
    assert!(body.contains("<Key>docs/a.txt</Key>") && body.contains("<Key>docs/b.txt</Key>"), "{body}");
    assert!(body.contains("<CommonPrefixes><Prefix>docs/deep/</Prefix></CommonPrefixes>"), "{body}");
    assert!(!body.contains("top.txt") && body.contains("<KeyCount>3</KeyCount>"), "{body}");
    let page = client.send("GET", &format!("/{bucket}"), &[("list-type", "2"), ("max-keys", "2")], &[], b"").await;
    let body = text(&page);
    assert!(body.contains("<IsTruncated>true</IsTruncated>"), "{body}");
    let token = crate::s3::xml::text(&body, "NextContinuationToken").expect("a token");
    let next = client
        .send(
            "GET",
            &format!("/{bucket}"),
            &[("list-type", "2"), ("max-keys", "2"), ("continuation-token", &token)],
            &[],
            b"",
        )
        .await;
    let body = text(&next);
    assert!(body.contains("<Key>docs/deep/c.txt</Key>") && body.contains("<Key>top.txt</Key>"), "{body}");
    let ranged = client.send("GET", &format!("/{bucket}/docs/a.txt"), &[], &[("range", "bytes=0-4")], b"").await;
    assert_eq!((ranged.status, &ranged.body[..]), (206, &b"hello"[..]));
    assert_eq!(header(&ranged, "content-range"), Some("bytes 0-4/11"));
    let head = client.send("HEAD", &format!("/{bucket}/docs/a.txt"), &[], &[], b"").await;
    assert_eq!((head.status, header(&head, "content-length"), head.body.len()), (200, Some("11"), 0));
    assert_eq!(header(&head, "content-type"), Some("text/plain"));
    let missing = client.send("GET", &format!("/{bucket}/none.txt"), &[], &[], b"").await;
    assert!(text(&missing).contains("<Code>NoSuchKey</Code>"), "{}", text(&missing));
    let copy_source = format!("/{bucket}/docs/a.txt");
    let copied =
        client.send("PUT", &format!("/{bucket}/copy.txt"), &[], &[("x-amz-copy-source", &copy_source)], b"").await;
    assert!(text(&copied).contains("<CopyObjectResult"), "{}", text(&copied));
    assert_eq!(&client.send("GET", &format!("/{bucket}/copy.txt"), &[], &[], b"").await.body[..], b"hello world");
    // The same file is a file of /storage/v1 : its row is there.
    let row = context
        .sql(
            "SELECT metadata->>'mimetype' FROM storage.objects WHERE bucket_id = $1::text AND name = 'docs/a.txt'",
            &[Some(bucket.clone())],
        )
        .await
        .unwrap();
    assert_eq!(row.rows[0][0].as_deref(), Some("text/plain"));

    // Uploads in parts.
    let started = client
        .send(
            "POST",
            &format!("/{bucket}/big.bin"),
            &[("uploads", "")],
            &[("content-type", "application/octet-stream")],
            b"",
        )
        .await;
    let id = crate::s3::xml::text(&text(&started), "UploadId").expect("an upload");
    let mut etags = Vec::new();
    for (number, part) in [("1", "part one, "), ("2", "part two")] {
        let sent = client
            .send(
                "PUT",
                &format!("/{bucket}/big.bin"),
                &[("partNumber", number), ("uploadId", &id)],
                &[],
                part.as_bytes(),
            )
            .await;
        assert_eq!(sent.status, 200, "{}", text(&sent));
        etags.push(header(&sent, "etag").unwrap_or_default().to_owned());
    }
    let parts = client.send("GET", &format!("/{bucket}/big.bin"), &[("uploadId", &id)], &[], b"").await;
    assert_eq!(crate::s3::xml::texts(&text(&parts), "PartNumber"), ["1", "2"]);
    // The upload and its parts are rows of Storage, which its own dashboards read.
    let kept = "SELECT (SELECT in_progress_size FROM storage.s3_multipart_uploads WHERE id = $1::text)::text, \
                (SELECT count(*) FROM storage.s3_multipart_uploads_parts WHERE upload_id = $1::text)::text";
    let rows = context.sql(kept, &[Some(id.clone())]).await.unwrap();
    assert_eq!(rows.rows[0], [Some("18".to_owned()), Some("2".to_owned())]);
    let complete = |first: &str| {
        format!(
            "<CompleteMultipartUpload><Part><PartNumber>1</PartNumber><ETag>{first}</ETag></Part><Part><PartNumber>2</PartNumber><ETag>{}</ETag></Part></CompleteMultipartUpload>",
            etags[1]
        )
    };
    let wrong =
        client.send("POST", &format!("/{bucket}/big.bin"), &[("uploadId", &id)], &[], complete("x").as_bytes()).await;
    assert!(text(&wrong).contains("<Code>InvalidChecksum</Code>"), "{}", text(&wrong));
    let done = client
        .send("POST", &format!("/{bucket}/big.bin"), &[("uploadId", &id)], &[], complete(&etags[0]).as_bytes())
        .await;
    assert_eq!(context.sql(kept, &[Some(id.clone())]).await.unwrap().rows[0], [None, Some("0".to_owned())]);
    assert!(text(&done).contains("<CompleteMultipartUploadResult"), "{}", text(&done));
    assert_eq!(&client.send("GET", &format!("/{bucket}/big.bin"), &[], &[], b"").await.body[..], b"part one, part two");
    let aborted = client.send("POST", &format!("/{bucket}/gone.bin"), &[("uploads", "")], &[], b"").await;
    let gone_id = crate::s3::xml::text(&text(&aborted), "UploadId").unwrap();
    assert_eq!(
        client.send("DELETE", &format!("/{bucket}/gone.bin"), &[("uploadId", &gone_id)], &[], b"").await.status,
        204
    );
    assert!(
        text(&client.send("GET", &format!("/{bucket}/gone.bin"), &[("uploadId", &gone_id)], &[], b"").await)
            .contains("NoSuchUpload")
    );

    // A link which signs itself.
    let millis = chrono::Utc::now().timestamp_millis();
    let link_path = format!("/storage/v1/s3/{bucket}/top.txt");
    let query = sign::presigned_query(
        &client.keys,
        REGION,
        &client.host,
        &sign::Link { method: "GET", path: &link_path, pairs: &[], seconds: 60 },
        millis,
    );
    let linked = handle(
        &context,
        &asked("GET", &link_path, &query, vec![("host".to_owned(), client.host.clone())], Vec::new()),
        chrono::Utc::now().timestamp(),
    )
    .await;
    assert_eq!((linked.status, &linked.body[..]), (200, &b"top"[..]), "{}", text(&linked));

    // Refused : another secret, a key nobody has, nothing signed, a body which is not its hash.
    let wrong = Client {
        keys: sign::Keys { secret_key: "not the secret".to_owned(), ..client.keys.clone() },
        context: Arc::clone(&context),
        host: client.host.clone(),
    };
    assert!(text(&wrong.send("GET", "", &[], &[], b"").await).contains("<Code>SignatureDoesNotMatch</Code>"));
    let stranger = Client {
        keys: sign::Keys { access_key: "nobody".to_owned(), ..client.keys.clone() },
        context: Arc::clone(&context),
        host: client.host.clone(),
    };
    assert!(text(&stranger.send("GET", "", &[], &[], b"").await).contains("<Message>Invalid Access Key</Message>"));
    let unsigned =
        handle(&context, &asked("GET", "/storage/v1/s3", "", Vec::new(), Vec::new()), chrono::Utc::now().timestamp())
            .await;
    assert_eq!(unsigned.status, 403);

    // A user's session : the policies decide, and none lets an authenticated user read this bucket.
    let user_token = am_crypto::jws::sign_hs256(
        serde_json::json!({ "sub": uuid::Uuid::new_v4().to_string(), "role": "authenticated", "exp": chrono::Utc::now().timestamp() + 600 }).as_object().unwrap(),
        context.keys.jwt_secret.as_bytes(),
    );
    let session = Client {
        context: Arc::clone(&context),
        keys: sign::Keys {
            access_key: "s3proj".to_owned(),
            secret_key: context.keys.anon_key.clone(),
            session_token: Some(user_token),
        },
        host: client.host.clone(),
    };
    let seen = session.send("GET", &format!("/{bucket}"), &[("list-type", "2")], &[], b"").await;
    assert!(seen.status == 200 && !text(&seen).contains("<Key>"), "no file is the user's to see : {}", text(&seen));
    for (method, path, status) in
        [("GET", "top.txt", 404), ("HEAD", "top.txt", 404), ("PUT", "mine.txt", 403), ("POST", "mine.txt", 403)]
    {
        let query: &[(&str, &str)] = if method == "POST" { &[("uploads", "")] } else { &[] };
        let reply = session.send(method, &format!("/{bucket}/{path}"), query, &[], b"").await;
        assert_eq!(reply.status, status, "{method} {path} : {}", text(&reply));
    }

    // Delete many, then the bucket.
    let delete = "<Delete><Object><Key>docs/a.txt</Key></Object><Object><Key>docs/b.txt</Key></Object><Object><Key>never.txt</Key></Object></Delete>";
    let deleted = client.send("POST", &format!("/{bucket}"), &[("delete", "")], &[], delete.as_bytes()).await;
    assert_eq!(crate::s3::xml::texts(&text(&deleted), "Key"), ["docs/a.txt", "docs/b.txt", "never.txt"]);
    let not_empty = client.send("DELETE", &format!("/{bucket}"), &[], &[], b"").await;
    assert!(text(&not_empty).contains("<Code>BucketNotEmpty</Code>"));
    for key in ["docs/deep/c.txt", "top.txt", "copy.txt", "big.bin"] {
        assert_eq!(client.send("DELETE", &format!("/{bucket}/{key}"), &[], &[], b"").await.status, 204);
    }
    assert_eq!(client.send("DELETE", &format!("/{bucket}"), &[], &[], b"").await.status, 204);
}
