//! The pages which read what the project has, against a database with Supabase's schemas (`AM_TEST_SUPABASE_DB`) :
//! else the live test does nothing.

use bson::doc;
use serde_json::json;

use super::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_page_reads_what_the_project_has() {
    let Ok(url) = std::env::var("AM_TEST_SUPABASE_DB") else { return };
    let tag = uuid::Uuid::new_v4().simple().to_string()[..10].to_owned();
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(own.join("edge_functions").join("hello")).unwrap();
    std::fs::write(own.join("edge_functions").join("hello").join("index.ts"), "Deno.serve(() => new Response('hi'))\n")
        .unwrap();
    std::fs::create_dir_all(own.join("reports")).unwrap();
    std::fs::write(own.join("reports").join("import.json"), r#"{"project":"p","objects":[]}"#).unwrap();
    std::fs::create_dir_all(own.join("webhooks")).unwrap();
    std::fs::write(
        own.join("webhooks").join("on_task.json"),
        json!({ "name": "on_task", "table": "public.tasks", "events": ["INSERT"], "url": "http://127.0.0.1:1/x", "method": "POST",
                "headers": { "Authorization": "Bearer a-very-secret-service-key" }, "params": {}, "timeoutMs": 1000 }).to_string(),
    )
    .unwrap();
    std::fs::write(
        own.join("config.toml"),
        format!("[project]\nname = \"pages\"\n\n[db]\nurl = \"{url}\"\n\n[functions.hello]\nverify_jwt = false\n\n[storage.image_transformation]\nenabled = true\n"),
    )
    .unwrap();
    let context = crate::supabase::Context::of_folder(&own, &|_| None).unwrap();
    context.webhooks.reload(&context.folder);
    let (app, _root) = crate::testing::app().await;
    let email = format!("page-{tag}@example.com");
    let table = format!("am_page_{tag}");
    context
        .sql(
            "WITH made AS (INSERT INTO auth.users (instance_id, id, aud, role, email, raw_app_meta_data, created_at, updated_at) \
             VALUES ('00000000-0000-0000-0000-000000000000', gen_random_uuid(), 'authenticated', 'authenticated', $1, \
             '{\"provider\":\"email\",\"providers\":[\"email\"]}', now(), now()) RETURNING id) SELECT count(*) FROM made",
            &[Some(email.clone())],
        )
        .await
        .unwrap();
    for statement in [
        format!("CREATE TABLE public.{table} (id serial PRIMARY KEY, owner uuid)"),
        format!("ALTER TABLE public.{table} ENABLE ROW LEVEL SECURITY"),
        format!("CREATE POLICY \"own rows\" ON public.{table} FOR SELECT TO authenticated USING (owner = auth.uid())"),
        format!("INSERT INTO storage.buckets (id, name, public) VALUES ('{table}', '{table}', true)"),
    ] {
        context.sql(&statement, &[]).await.unwrap();
    }

    let auth = auth_page(&context, &doc! { "search": format!("page-{tag}") }).await.unwrap();
    assert_eq!(auth["total"], json!(1));
    assert_eq!(auth["users"][0]["email"], json!(email));
    assert_eq!(auth["users"][0]["providers"], json!(["email"]));
    assert_eq!(auth["signIn"]["email"], json!(true));
    let id = auth["users"][0]["id"].as_str().unwrap().to_owned();
    let storage = storage_page(&app, &context).await.unwrap();
    let bucket =
        storage["buckets"].as_array().unwrap().iter().find(|bucket| bucket["id"] == json!(table)).cloned().unwrap();
    assert_eq!((bucket["public"].clone(), bucket["files"].clone()), (json!(true), json!(0)));
    assert_eq!(storage["transforms"], json!(true));
    assert!(storage["s3"]["secretAccessKey"].as_str().unwrap().contains('…'), "masked");
    let functions = functions_page(&app, &context).await;
    assert_eq!(functions["functions"][0]["name"], json!("hello"));
    assert_eq!(functions["functions"][0]["verifyJwt"], json!(false));
    assert_eq!(functions["functions"][0]["entry"], json!("edge_functions/hello/index.ts"));
    assert_eq!(
        (&functions["functions"][0]["running"], &functions["functions"][0]["problem"]),
        (&json!(false), &Value::Null)
    );
    assert_eq!(functions["lines"], json!([]));
    assert!(functions["runtime"]["version"].is_string() || functions["runtime"]["problem"].is_string(), "{functions}");
    let policies = policies_page(&context).await.unwrap();
    let found =
        policies["tables"].as_array().unwrap().iter().find(|found| found["table"] == json!(table)).cloned().unwrap();
    assert_eq!(found["rls"], json!(true));
    let policy =
        policies["policies"].as_array().unwrap().iter().find(|found| found["table"] == json!(table)).cloned().unwrap();
    assert_eq!((policy["name"].clone(), policy["command"].clone()), (json!("own rows"), json!("SELECT")));
    let realtime = realtime_page(&app, &context).await.unwrap();
    assert!(realtime["tables"].is_array() && realtime["channels"].is_array());
    let webhooks = webhooks_page(&context);
    assert_eq!(webhooks["webhooks"][0]["event"], json!("supabase/webhooks/on_task"));
    assert!(!webhooks.to_string().contains("a-very-secret-service-key"), "headers masked");
    assert_eq!(import_report(&context)["found"], json!(true));
    assert_eq!(shadow_page(&app, &context)["total"], json!(0));

    assert_eq!(delete_user(&context, &doc! { "id": id.clone() }).await.unwrap()["deleted"], json!(id));
    assert!(delete_user(&context, &doc! { "id": id }).await.is_err(), "gone");
    context.sql(&format!("DROP TABLE public.{table}"), &[]).await.unwrap();
    // Storage refuses a delete which does not say it is its own.
    let delete = format!(
        "DO $$ BEGIN PERFORM set_config('storage.allow_delete_query', 'true', true); \
         DELETE FROM storage.buckets WHERE id = '{table}'; END $$"
    );
    context.sql(&delete, &[]).await.unwrap();
}

#[test]
fn realtime_page_names_the_events_as_the_engine_sends_them() {
    let tables = with_event_names(json!([
        { "schema": "public", "table": "tasks" },
        { "schema": "billing", "table": "a.b" },
    ]));
    assert_eq!(tables[0]["event"], json!("supabase/realtime/public/tasks"));
    assert_eq!(tables[1]["event"], json!("supabase/realtime/billing/a_b"));
    assert_eq!(with_event_names(json!([])), json!([]));
}
