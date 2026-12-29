//! What the policies of `storage.objects` let somebody do, against what Supabase's Storage answered to the same requests
//! (`testdata/storage/policies.jsonl`, recorded by `record.mjs` beside it) : policies to read, add, change and delete files in
//! every combination, and every operation on a file under each. The test needs a database with Storage's schema
//! (`AM_TEST_SUPABASE_DB`).

use std::collections::BTreeMap;

use base64::Engine as _;
use serde_json::{Value, json};

use super::*;

struct Asks<'a> {
    context: &'a Context,
    bucket: String,
}

impl Asks<'_> {
    async fn ask(
        &self,
        method: &str,
        path: &str,
        key: &str,
        headers: Vec<(String, String)>,
        body: &str,
    ) -> (u16, Value) {
        let mut all = headers;
        all.push(("apikey".to_owned(), self.context.keys.publishable[0].clone()));
        all.push(("authorization".to_owned(), format!("Bearer {key}")));
        let path = path.replace("{bucket}", &self.bucket);
        let asked = Asked {
            method: method.to_owned(),
            path: format!("/storage/v1{path}"),
            query: String::new(),
            headers: all,
            body: Bytes::from(body.replace("{bucket}", &self.bucket)),
            remote: std::net::IpAddr::from([127, 0, 0, 1]),
        };
        let reply = handle(self.context, &asked, chrono::Utc::now().timestamp()).await;
        let text = String::from_utf8_lossy(&reply.body).into_owned();
        (reply.status, serde_json::from_str(&text).unwrap_or(Value::String(text)))
    }
}

/// What is new in every run, by its kind, as `record.mjs` writes it.
fn kinds(answer: &Value, bucket: &str, person: &str) -> Value {
    let pattern = |text: &str| regex::Regex::new(text).unwrap();
    let text = answer.to_string().replace(bucket, "{bucket}").replace(person, "<person>");
    let text = pattern(r"eyJ[\w-]+\.[\w-]+\.[\w-]+").replace_all(&text, "<token>").into_owned();
    let id = r"[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}";
    let text = pattern(id).replace_all(&text, "<id>").into_owned();
    let time = r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d+)?(Z|[+-]\d\d:\d\d)";
    let text = pattern(time).replace_all(&text, "<time>").into_owned();
    let text = pattern(r#"\\"[0-9a-f]{32}\\"|\\"\w+-\w+\\""#).replace_all(&text, "<etag>").into_owned();
    serde_json::from_str(&text).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_policies_let_do_what_they_let_do_on_supabase() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("config.toml"), format!("[project]\nname = \"policies\"\n\n[db]\nurl = \"{url}\"\n"))
        .unwrap();
    let context = Context::of_folder(&own, &|_| None).unwrap();
    let now = chrono::Utc::now().timestamp();
    let (server, id) = (context.keys.service_role_key.clone(), uuid::Uuid::new_v4().to_string());
    let person = signed_token(
        &context,
        json!({ "role": "authenticated", "aud": "authenticated", "sub": id, "iat": now, "exp": now + 600 }),
    );
    let header = |name: &str, value: &str| vec![(name.to_owned(), value.to_owned())];
    let mut sets: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for line in include_str!("testdata/storage/policies.jsonl").lines() {
        let case: Value = serde_json::from_str(line).unwrap();
        sets.entry(case["policies"].as_str().unwrap().to_owned()).or_default().push(case);
    }
    assert_eq!(sets.len(), 16);
    let mut wrong = Vec::new();
    for (set, cases) in &sets {
        let bucket = format!("pol{}{}", &uuid::Uuid::new_v4().simple().to_string()[..8], set.to_lowercase());
        let asks = Asks { context: &context, bucket: bucket.clone() };
        let made = json!({ "id": bucket, "name": bucket }).to_string();
        assert_eq!(asks.ask("POST", "/bucket", &server, Vec::new(), &made).await.0, 200);
        for command in set.chars() {
            let (name, clause) = match command {
                'S' => ("SELECT", "USING"),
                'I' => ("INSERT", "WITH CHECK"),
                'U' => ("UPDATE", "USING"),
                _ => ("DELETE", "USING"),
            };
            let sql = format!(
                "CREATE POLICY \"{bucket} {command}\" ON storage.objects FOR {name} TO authenticated {clause} (bucket_id = '{bucket}')"
            );
            context.sql(&sql, &[]).await.expect("the policy");
        }
        let names = async |of_whom: &str| {
            let sql = format!(
                "SELECT coalesce(json_agg(name || {of_whom} ORDER BY name), '[]')::text FROM storage.objects WHERE bucket_id = $1::text"
            );
            context.sql_json(&sql, &[Some(bucket.clone())]).await.expect("the files").expect("a list")
        };
        for case in cases {
            let left = names("''").await;
            if left != json!([]) {
                let all = json!({ "prefixes": left }).to_string();
                assert_eq!(asks.ask("DELETE", "/object/{bucket}", &server, Vec::new(), &all).await.0, 200);
            }
            for file in ["there.txt", "second.txt"] {
                let path = format!("/object/{{bucket}}/{file}");
                let kept = asks.ask("POST", &path, &server, header("content-type", "text/plain"), "old").await;
                assert_eq!(kept.0, 200, "{}", kept.1);
            }
            let b64 = |text: &str| base64::engine::general_purpose::STANDARD.encode(text);
            let headers = case["headers"].as_object().unwrap().iter();
            let headers = headers
                .map(|(name, value)| (name.clone(), value.as_str().unwrap().replace(&b64("{bucket}"), &b64(&bucket))))
                .collect();
            let (method, path) = (case["method"].as_str().unwrap(), case["path"].as_str().unwrap());
            let body = case["body"].as_str().unwrap_or_default();
            let (status, answer) = asks.ask(method, path, &person, headers, body).await;
            let answer = kinds(&answer, &bucket, &id);
            let after = names(&format!("CASE WHEN owner_id = '{id}' THEN ' of the person' ELSE '' END")).await;
            if (json!(status), &answer, &after) != (case["status"].clone(), &case["answer"], &case["after"]) {
                wrong.push(format!(
                    "{set:4} {}\n     Supabase : {} {} {}\n     here     : {status} {answer} {after}",
                    case["name"], case["status"], case["answer"], case["after"]
                ));
            }
        }
        for command in set.chars() {
            let sql = format!("DROP POLICY \"{bucket} {command}\" ON storage.objects");
            context.sql(&sql, &[]).await.expect("it goes");
        }
        asks.ask("POST", "/bucket/{bucket}/empty", &server, Vec::new(), "").await;
        asks.ask("DELETE", "/bucket/{bucket}", &server, Vec::new(), "").await;
    }
    assert!(wrong.is_empty(), "{} of 432 differ :\n{}", wrong.len(), wrong.join("\n"));
}
