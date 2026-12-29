//! Links to upload a file (`createSignedUploadUrl`) : who may make one, and what a link lets do ; the files of a folder in
//! every order. What is expected is what Supabase's Storage answered to the same requests (27 Dec 2026). The tests need a
//! database with Storage's schema (`AM_TEST_SUPABASE_DB`).

use serde_json::{Value, json};

use super::*;

/// The policy says it with the name of the file, as many projects do : the first folder is the id of the user.
fn policy(bucket: &str) -> String {
    format!(
        "CREATE POLICY \"{bucket}\" ON storage.objects FOR INSERT TO anon, authenticated WITH CHECK (CASE WHEN bucket_id = \
         '{bucket}' THEN (storage.foldername(name))[1]::uuid = (nullif(current_setting('request.jwt.claims', true), '')::jsonb \
         ->> 'sub')::uuid ELSE false END)"
    )
}

struct Asks<'a> {
    context: &'a Context,
}

impl Asks<'_> {
    /// The status of the answer, and its body.
    async fn ask(
        &self,
        method: &str,
        address: &str,
        key: Option<&str>,
        headers: &[(&str, &str)],
        body: &str,
    ) -> (u16, Value) {
        let (path, query) = address.split_once('?').unwrap_or((address, ""));
        let mut all: Vec<(String, String)> =
            headers.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
        if let Some(key) = key {
            all.push(("apikey".to_owned(), self.context.keys.publishable[0].clone()));
            all.push(("authorization".to_owned(), format!("Bearer {key}")));
        }
        let asked = Asked {
            method: method.to_owned(),
            path: format!("/storage/v1{path}"),
            query: query.to_owned(),
            headers: all,
            body: Bytes::from(body.to_owned()),
            remote: std::net::IpAddr::from([127, 0, 0, 1]),
        };
        let reply = handle(self.context, &asked, chrono::Utc::now().timestamp()).await;
        let text = String::from_utf8_lossy(&reply.body).into_owned();
        (reply.status, serde_json::from_str(&text).unwrap_or(Value::String(text)))
    }

    /// A link to upload a file, asked for as somebody.
    async fn link(&self, key: &str, file: &str, upsert: bool) -> (u16, Value) {
        let headers: &[(&str, &str)] = if upsert { &[("x-upsert", "true")] } else { &[] };
        self.ask("POST", &format!("/object/upload/sign/{file}"), Some(key), headers, "").await
    }
}

/// `statusCode`, `code` and `message` of a refusal : its HTTP status is always 400.
fn refusal((status, body): &(u16, Value)) -> (&str, &str, &str) {
    let text = |name: &str| body[name].as_str().unwrap_or_default();
    assert_eq!(*status, 400, "{body}");
    (text("statusCode"), text("code"), text("message"))
}

const REFUSED: (&str, &str, &str) = ("403", "AccessDenied", "new row violates row-level security policy");
const TAKEN: (&str, &str, &str) = ("409", "KeyAlreadyExists", "The resource already exists");

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_link_to_upload_is_made_for_who_may_write_the_file_and_lets_do_that_alone() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("config.toml"), format!("[project]\nname = \"links\"\n\n[db]\nurl = \"{url}\"\n")).unwrap();
    let context = Context::of_folder(&own, &|_| None).unwrap();
    let asks = Asks { context: &context };
    let now = chrono::Utc::now().timestamp();
    let (server, visitor) = (context.keys.service_role_key.clone(), context.keys.anon_key.clone());
    let (ann, bob) = (uuid::Uuid::new_v4().to_string(), uuid::Uuid::new_v4().to_string());
    let person = signed_token(
        &context,
        json!({ "role": "authenticated", "aud": "authenticated", "sub": ann, "iat": now, "exp": now + 600 }),
    );
    let bucket = format!("links{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let made =
        asks.ask("POST", "/bucket", Some(&server), &[], &json!({ "id": bucket, "name": bucket }).to_string()).await;
    assert_eq!(made.0, 200, "{}", made.1);
    context.sql(&policy(&bucket), &[]).await.expect("the policy");
    let rows = async |name: &str| {
        let sql = "SELECT count(*)::text FROM storage.objects WHERE bucket_id = $1::text AND name = $2::text";
        let found = context.sql(sql, &[Some(bucket.clone()), Some(name.to_owned())]).await.expect("the rows");
        found.rows[0][0].clone().unwrap_or_default()
    };

    // A visitor has no folder, Ann has hers and not the one of Bob.
    let (hers, his) = (format!("{ann}/a b.txt"), format!("{bob}/a.txt"));
    for (who, file) in [(&visitor, &hers), (&visitor, &his), (&person, &his)] {
        for upsert in [false, true] {
            assert_eq!(refusal(&asks.link(who, &format!("{bucket}/{file}"), upsert).await), REFUSED, "{file} {upsert}");
        }
    }
    // A name the policy can not read : the message of the database, and no error of the server.
    let unread = asks.link(&person, &format!("{bucket}/nobody/a.txt"), false).await;
    assert_eq!(refusal(&unread), ("400", "InvalidParameter", "invalid input syntax for type uuid: \"nobody\""));
    // A bucket which is not there.
    assert_eq!(refusal(&asks.link(&visitor, "no-such-bucket/a.txt", false).await), REFUSED);
    let nowhere = asks.link(&server, "no-such-bucket/a.txt", false).await;
    assert_eq!(refusal(&nowhere), ("404", "InvalidRequest", "The related resource does not exist"));

    // Her own : the link is made, nothing is written before the bytes come, and they come without any key.
    let (status, link) = asks.link(&person, &format!("{bucket}/{ann}/a%20b.txt"), false).await;
    assert_eq!(status, 200, "{link}");
    assert_eq!(rows(&hers).await, "0", "the check leaves no row");
    let address = link["url"].as_str().expect("a link").to_owned();
    // (The name as it is : supabase-js escapes the link it is given.)
    assert!(address.starts_with(&format!("/object/upload/sign/{bucket}/{ann}/a b.txt?token=")), "{address}");
    let text = [("content-type", "text/plain")];
    let (status, kept) = asks.ask("PUT", &address, None, &text, "hello").await;
    assert_eq!((status, kept["Key"].as_str()), (200, Some(format!("{bucket}/{hers}").as_str())), "{kept}");
    assert_eq!(rows(&hers).await, "1");
    // Once : the file is there now. Whatever key comes with the link says nothing.
    assert_eq!(refusal(&asks.ask("PUT", &address, None, &text, "again").await), TAKEN);
    assert_eq!(refusal(&asks.ask("PUT", &address, Some("no key"), &text, "again").await), TAKEN);
    // A link for a name which is taken : not without `upsert`, and with it only for who may update the file.
    assert_eq!(refusal(&asks.link(&person, &format!("{bucket}/{hers}"), false).await), TAKEN);
    for who in [&person, &visitor] {
        assert_eq!(refusal(&asks.link(who, &format!("{bucket}/{hers}"), true).await), REFUSED);
    }
    let (status, over) = asks.link(&server, &format!("{bucket}/{hers}"), true).await;
    assert_eq!(status, 200, "{over}");
    let (status, _) = asks.ask("PUT", over["url"].as_str().unwrap(), None, &text, "written over").await;
    assert_eq!(status, 200);

    // What a token lets do : a link to read a file writes none, a link to upload one reads none.
    let (status, read) =
        asks.ask("POST", &format!("/object/sign/{bucket}/{hers}"), Some(&server), &[], r#"{"expiresIn":60}"#).await;
    assert_eq!(status, 200, "{read}");
    let to_read = read["signedURL"].as_str().expect("a link").to_owned();
    assert_eq!(asks.ask("GET", &to_read, None, &[], "").await, (200, json!("written over")));
    let turned = asks.ask("PUT", &to_read.replace("/object/sign/", "/object/upload/sign/"), None, &text, "x").await;
    assert_eq!(refusal(&turned), ("400", "InvalidSignature", "Token is not scoped for upload"));
    let to_write = over["url"].as_str().unwrap();
    let turned = asks.ask("GET", &to_write.replace("/object/upload/sign/", "/object/sign/"), None, &[], "").await;
    assert_eq!(refusal(&turned), ("400", "InvalidSignature", "Token is not scoped for download"));

    // Tokens which are none, or not for this file. (`upsert` alone : a link made before its token said its scope.)
    let file = format!("{bucket}/{hers}");
    let signed = |claims: Value| format!("?token={}", signed_token(&context, claims));
    let of = |scope: &str, exp: i64| json!({ "url": file, "scope": scope, "iat": now, "exp": exp });
    for (verb, base, scope, other) in
        [("GET", "/object/sign", "download", "upload"), ("PUT", "/object/upload/sign", "upload", "download")]
    {
        let not_scoped = format!("Token is not scoped for {scope}");
        let cases = [
            (String::new(), ("400", "InvalidRequest", "querystring must have required property 'token'")),
            ("?token=".to_owned(), ("400", "InvalidJWT", "Invalid Compact JWS")),
            ("?token=abc".to_owned(), ("400", "InvalidJWT", "Invalid Compact JWS")),
            (format!("{}x", signed(of(scope, now + 60))), ("400", "InvalidJWT", "signature verification failed")),
            (signed(of(scope, now - 60)), ("400", "InvalidJWT", "\"exp\" claim timestamp check failed")),
            (signed(json!({ "url": file, "scope": scope })), ("400", "InvalidSignature", "Invalid signature")),
            (
                signed(json!({ "url": "other/a.txt", "scope": scope, "exp": now + 60 })),
                ("400", "InvalidSignature", "Invalid signature"),
            ),
            (signed(of(other, now + 60)), ("400", "InvalidSignature", not_scoped.as_str())),
            (signed(of("both", now + 60)), ("400", "InvalidSignature", not_scoped.as_str())),
        ];
        for (token, wanted) in cases {
            let answer = asks.ask(verb, &format!("{base}/{file}{token}"), None, &text, "x").await;
            assert_eq!(refusal(&answer), wanted, "{verb} {token}");
        }
    }
    let older = |claims: Value| format!("{file}{}", signed(claims));
    let plain = older(json!({ "url": file, "exp": now + 60 }));
    let of_upload = older(json!({ "url": file, "upsert": false, "exp": now + 60 }));
    assert_eq!(asks.ask("GET", &format!("/object/sign/{plain}"), None, &[], "").await.0, 200);
    assert_eq!(
        refusal(&asks.ask("GET", &format!("/object/sign/{of_upload}"), None, &[], "").await).1,
        "InvalidSignature"
    );
    assert_eq!(
        refusal(&asks.ask("PUT", &format!("/object/upload/sign/{plain}"), None, &text, "x").await).1,
        "InvalidSignature"
    );
    assert_eq!(refusal(&asks.ask("PUT", &format!("/object/upload/sign/{of_upload}"), None, &text, "x").await), TAKEN);

    context.sql(&format!("DROP POLICY \"{bucket}\" ON storage.objects"), &[]).await.expect("the policy goes");
    asks.ask("POST", &format!("/bucket/{bucket}/empty"), Some(&server), &[], "").await;
    assert_eq!(asks.ask("DELETE", &format!("/bucket/{bucket}"), Some(&server), &[], "").await.0, 200);
}

/// A project with one connection to its database : an upload which holds it and asks for a second one waits for ever.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn uploads_at_once_need_one_connection_each() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    let settings = format!("[project]\nname = \"one\"\n\n[db]\nurl = \"{url}\"\nmax_connections = 1\n");
    std::fs::write(own.join("config.toml"), settings).unwrap();
    let context = Context::of_folder(&own, &|_| None).unwrap();
    let asks = Asks { context: &context };
    let server = context.keys.service_role_key.clone();
    let bucket = format!("one{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let made =
        asks.ask("POST", "/bucket", Some(&server), &[], &json!({ "id": bucket, "name": bucket }).to_string()).await;
    assert_eq!(made.0, 200, "{}", made.1);
    let text = [("content-type", "text/plain")];
    // Each file twice : new, then over the one which is there.
    for round in ["first", "second"] {
        let all = futures_util::future::join_all((0..6).map(|n| {
            let (asks, bucket, server) = (&asks, &bucket, &server);
            async move {
                let (status, link) = asks.link(server, &format!("{bucket}/{n}.txt"), true).await;
                assert_eq!(status, 200, "{link}");
                let address = link["url"].as_str().expect("a link").to_owned();
                asks.ask("PUT", &address, None, &text, round).await.0
            }
        }));
        let done = tokio::time::timeout(std::time::Duration::from_secs(20), all).await;
        assert_eq!(done.expect("an upload waits for a connection which never comes"), vec![200; 6], "{round}");
    }
    for n in 0..6 {
        let (_, file) = asks.ask("GET", &format!("/object/{bucket}/{n}.txt"), Some(&server), &[], "").await;
        assert_eq!(file, "second", "{n}");
    }
    assert_eq!(asks.ask("POST", &format!("/bucket/{bucket}/empty"), Some(&server), &[], "").await.0, 200);
    assert_eq!(asks.ask("DELETE", &format!("/bucket/{bucket}"), Some(&server), &[], "").await.0, 200);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn files_are_listed_as_storage_lists_them() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("config.toml"), format!("[project]\nname = \"lists\"\n\n[db]\nurl = \"{url}\"\n")).unwrap();
    let context = Context::of_folder(&own, &|_| None).unwrap();
    let asks = Asks { context: &context };
    let server = context.keys.service_role_key.clone();
    let bucket = format!("lists{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let made =
        asks.ask("POST", "/bucket", Some(&server), &[], &json!({ "id": bucket, "name": bucket }).to_string()).await;
    assert_eq!(made.0, 200, "{}", made.1);
    let names = [
        "Zebra.txt",
        "apple.txt",
        "Banana/1.txt",
        "Banana/2.txt",
        "a_b/1.txt",
        "a_b/2.txt",
        "axb/1.txt",
        "axb/3.txt",
        "a.txt",
        "a/1.txt",
        "a/2.txt",
        "100x.txt",
    ];
    for name in names {
        let kept = asks
            .ask(
                "POST",
                &format!("/object/{bucket}/many/{name}"),
                Some(&server),
                &[("content-type", "text/plain")],
                name,
            )
            .await;
        assert_eq!(kept.0, 200, "{name} {}", kept.1);
    }
    // A folder has no id : it is written with a slash here.
    let list = async |prefix: &str, more: Value| {
        let mut body = json!({ "prefix": prefix, "limit": 100, "offset": 0 });
        body.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let (status, found) =
            asks.ask("POST", &format!("/object/list/{bucket}"), Some(&server), &[], &body.to_string()).await;
        assert_eq!(status, 200, "{found}");
        let name =
            |one: &Value| format!("{}{}", one["name"].as_str().unwrap(), if one["id"].is_null() { "/" } else { "" });
        found.as_array().unwrap().iter().map(name).collect::<Vec<String>>().join(" ")
    };
    let by = |column: &str, order: &str| json!({ "sortBy": { "column": column, "order": order } });
    let by_name = "100x.txt a.txt a/ a_b/ apple.txt axb/ Banana/ Zebra.txt";
    assert_eq!(list("many", json!({})).await, by_name);
    assert_eq!(list("many/", by("name", "asc")).await, by_name);
    assert_eq!(list("many", by("name", "desc")).await, "Zebra.txt Banana/ axb/ apple.txt a_b/ a/ a.txt 100x.txt");
    // By a time, the folders come first, by their names.
    assert_eq!(list("many", by("created_at", "asc")).await, "a/ a_b/ axb/ Banana/ Zebra.txt apple.txt a.txt 100x.txt");
    assert_eq!(list("many", by("updated_at", "desc")).await, "Banana/ axb/ a_b/ a/ 100x.txt a.txt apple.txt Zebra.txt");
    assert_eq!(list("many", json!({ "limit": 3, "offset": 2 })).await, "a/ a_b/ apple.txt");
    assert_eq!(list("many", json!({ "offset": 50 })).await, "");
    // `_` is a letter of a name, no pattern : the files of `axb` are not the ones of `a_b`.
    assert_eq!(list("many/a_b", json!({})).await, "1.txt 2.txt");
    assert_eq!(list("many/a_b", by("created_at", "asc")).await, "1.txt 2.txt");
    assert_eq!(list("many", json!({ "search": "100_" })).await, "");
    // A search is how a name begins, in letters of any size.
    assert_eq!(list("many", json!({ "search": "a" })).await, "a.txt a/ a_b/ apple.txt axb/");
    assert_eq!(list("many", json!({ "search": "APP" })).await, "apple.txt");
    assert_eq!(list("many", json!({ "search": "ppl" })).await, "");
    assert_eq!(list("nothing", json!({})).await, "");

    // A bucket which is not public is not there for who has no key ; a file which is not in a public one is.
    let (_, hidden) = asks.ask("GET", &format!("/object/public/{bucket}/many/a.txt"), None, &[], "").await;
    assert_eq!((hidden["error"].as_str(), hidden["code"].as_str()), (Some("Bucket not found"), Some("NoSuchBucket")));
    asks.ask("PUT", &format!("/bucket/{bucket}"), Some(&server), &[], &json!({ "public": true }).to_string()).await;
    let (_, none) = asks.ask("GET", &format!("/object/public/{bucket}/many/none.txt"), None, &[], "").await;
    assert_eq!((none["error"].as_str(), none["code"].as_str()), (Some("not_found"), Some("NoSuchKey")));

    asks.ask("POST", &format!("/bucket/{bucket}/empty"), Some(&server), &[], "").await;
    let gone = asks.ask("DELETE", &format!("/bucket/{bucket}"), Some(&server), &[], "").await;
    assert_eq!(gone.0, 200, "{}", gone.1);
}
