//! The S3 protocol of Storage. The signature is checked against the example AWS publishes ; the live test signs its
//! requests with API Maker's own client of S3 (`crate::s3::sign`), and needs a database with Storage's schema
//! (`AM_TEST_SUPABASE_DB`) : else it does nothing.

use std::sync::Arc;

use super::*;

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

/// The example of « Signature Calculations for the Authorization Header » of S3 (GET Object, with a range).
#[test]
fn a_signature_is_checked_as_aws_computes_it() {
    let headers = vec![
        ("host".to_owned(), "examplebucket.s3.amazonaws.com".to_owned()),
        ("range".to_owned(), "bytes=0-9".to_owned()),
        ("x-amz-content-sha256".to_owned(), sign::EMPTY_SHA256.to_owned()),
        ("x-amz-date".to_owned(), "20130524T000000Z".to_owned()),
        (
            "authorization".to_owned(),
            "AWS4-HMAC-SHA256 Credential=AKIAIOSFODNN7EXAMPLE/20130524/us-east-1/s3/aws4_request,SignedHeaders=host;range;x-amz-content-sha256;x-amz-date,Signature=f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41".to_owned(),
        ),
    ];
    let request = asked("GET", "/test.txt", "", headers, Vec::new());
    let signed = signed_of(&request, &[]).expect("signed");
    assert_eq!(signed.access_key, "AKIAIOSFODNN7EXAMPLE");
    assert_eq!((signed.day.as_str(), signed.region.as_str(), signed.service.as_str()), ("20130524", "us-east-1", "s3"));
    assert_eq!(signed.signed_headers, ["host", "range", "x-amz-content-sha256", "x-amz-date"]);
    let expected =
        expected_signature(&request, &[], &signed, "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY", sign::EMPTY_SHA256)
            .expect("computed");
    assert_eq!(expected, "f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41");
    // A missing signed header is said.
    let mut without = request;
    without.headers.retain(|(name, _)| name != "range");
    assert!(expected_signature(&without, &[], &signed, "x", sign::EMPTY_SHA256).is_err());
}

#[test]
fn paths_and_queries_are_read_as_they_were_signed() {
    assert_eq!(canonical_path("/storage/v1/s3/b/a%20b/c+d.txt"), "/storage/v1/s3/b/a%20b/c%2Bd.txt");
    assert_eq!(canonical_path("/b/caf%C3%A9"), "/b/caf%C3%A9");
    assert_eq!(
        pairs_of("list-type=2&prefix=a%2Fb&delimiter=%2F&uploads"),
        [
            ("list-type".to_owned(), "2".to_owned()),
            ("prefix".to_owned(), "a/b".to_owned()),
            ("delimiter".to_owned(), "/".to_owned()),
            ("uploads".to_owned(), String::new()),
        ]
    );
    assert_eq!(bucket_and_key("/docs/a/b%20c.txt"), ("docs".to_owned(), "a/b c.txt".to_owned()));
    assert_eq!(bucket_and_key("/docs"), ("docs".to_owned(), String::new()));
}

#[test]
fn a_body_sent_in_pieces_is_read_whole() {
    let body = b"5;chunk-signature=abc\r\nhello\r\n6;chunk-signature=def\r\n world\r\n0;chunk-signature=0\r\nx-amz-checksum-crc32:AAAA\r\n\r\n";
    let headers = vec![
        ("content-encoding".to_owned(), "aws-chunked".to_owned()),
        ("x-amz-decoded-content-length".to_owned(), "11".to_owned()),
    ];
    assert_eq!(body_of(&asked("PUT", "/b/k", "", headers.clone(), body.to_vec())).unwrap(), b"hello world");
    // Without chunk signatures (`STREAMING-UNSIGNED-PAYLOAD-TRAILER`).
    let plain = b"b\r\nhello world\r\n0\r\n\r\n";
    let streaming = vec![("x-amz-content-sha256".to_owned(), "STREAMING-UNSIGNED-PAYLOAD-TRAILER".to_owned())];
    assert_eq!(body_of(&asked("PUT", "/b/k", "", streaming, plain.to_vec())).unwrap(), b"hello world");
    // A length which is not the one said, a broken piece.
    let mut wrong = headers.clone();
    wrong[1].1 = "12".to_owned();
    assert!(body_of(&asked("PUT", "/b/k", "", wrong, body.to_vec())).is_err());
    assert!(body_of(&asked("PUT", "/b/k", "", headers, b"zz\r\nx".to_vec())).is_err());
    // A plain body is the body.
    assert_eq!(body_of(&asked("PUT", "/b/k", "", Vec::new(), b"as it is".to_vec())).unwrap(), b"as it is");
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
        let encoded = canonical_path(&full);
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
    let Ok(url) = std::env::var("AM_TEST_SUPABASE_DB") else { return };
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
    }
    let parts = client.send("GET", &format!("/{bucket}/big.bin"), &[("uploadId", &id)], &[], b"").await;
    assert_eq!(crate::s3::xml::texts(&text(&parts), "PartNumber"), ["1", "2"]);
    let complete = "<CompleteMultipartUpload><Part><PartNumber>1</PartNumber><ETag>x</ETag></Part><Part><PartNumber>2</PartNumber><ETag>y</ETag></Part></CompleteMultipartUpload>";
    let done = client.send("POST", &format!("/{bucket}/big.bin"), &[("uploadId", &id)], &[], complete.as_bytes()).await;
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
    let link_path = canonical_path(&format!("/storage/v1/s3/{bucket}/top.txt"));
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
    assert!(text(&stranger.send("GET", "", &[], &[], b"").await).contains("<Code>InvalidAccessKeyId</Code>"));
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
    assert_eq!(seen.status, 404, "the bucket is not the user's to see : {}", text(&seen));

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
