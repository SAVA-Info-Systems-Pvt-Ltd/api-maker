//! The page GraphQL of the Supabase section : whether pg_graphql is on, the address of `/graphql/v1`, and a query run
//! from the panel as the anon key or the secret key would run it ([`crate::supabase::graphql`]).

use bson::Document;
use serde_json::{Value, json};

use crate::app::App;
use crate::error::Thrown;
use crate::supabase::{Asked, Context, graphql};

/// A query the page starts with : it answers on any database.
pub const EXAMPLE: &str = "query {\n  __typename\n}\n";

fn database_error(error: impl std::fmt::Display) -> Thrown {
    Thrown::bad_request(format!("The project's database did not answer : {error}"))
}

/// The page GraphQL : the state of pg_graphql, the address.
///
/// # Errors
///
/// A database which does not answer.
pub async fn page(app: &App, context: &Context) -> Result<Value, Thrown> {
    let mut state = graphql::state(context).await.map_err(database_error)?;
    state["url"] = json!(format!("http://127.0.0.1:{}{}", app.settings.am.port, graphql::PATH));
    state["schema"] = json!(graphql::SCHEMA);
    state["example"] = json!(EXAMPLE);
    Ok(state)
}

/// Turns pg_graphql on : the page then.
///
/// # Errors
///
/// A database without pg_graphql, or which refused it.
pub async fn turn_on(app: &App, context: &Context) -> Result<Value, Thrown> {
    context
        .turn_on_extension("pg_graphql")
        .await
        .map_err(|error| Thrown::bad_request(format!("pg_graphql could not be turned on : {error}")))?;
    page(app, context).await
}

/// The request a run of the page makes : `POST /graphql/v1` with the key of `role` (`anon`, else `service_role`).
///
/// # Errors
///
/// No query, variables which are no JSON object.
pub fn request_of(context: &Context, body: &Document) -> Result<Asked, Thrown> {
    let query = body.get_str("query").map(str::trim).unwrap_or_default();
    if query.is_empty() {
        return Err(Thrown::bad_request("Write a query."));
    }
    let variables = match body.get_str("variables").map(str::trim).unwrap_or_default() {
        "" => Value::Null,
        text => match serde_json::from_str::<Value>(text) {
            Ok(found @ (Value::Object(_) | Value::Null)) => found,
            Ok(_) => return Err(Thrown::bad_request("The variables are a JSON object.")),
            Err(error) => return Err(Thrown::bad_request(format!("The variables are no JSON : {error}"))),
        },
    };
    let mut payload = json!({ "query": query, "variables": variables });
    if let Ok(name) = body.get_str("operationName").map(str::trim)
        && !name.is_empty()
    {
        payload["operationName"] = json!(name);
    }
    let key = if body.get_str("role").is_ok_and(|role| role == "service_role") {
        context.keys.service_role_key.clone()
    } else {
        context.keys.anon_key.clone()
    };
    Ok(Asked {
        method: "POST".to_owned(),
        path: graphql::PATH.to_owned(),
        query: String::new(),
        headers: vec![
            ("apikey".to_owned(), key.clone()),
            ("authorization".to_owned(), format!("Bearer {key}")),
            ("content-type".to_owned(), "application/json".to_owned()),
        ],
        body: bytes::Bytes::from(payload.to_string()),
        remote: std::net::IpAddr::from([127, 0, 0, 1]),
    })
}

/// Runs a query of the page : the status and the body `/graphql/v1` answered.
///
/// # Errors
///
/// No query, variables which are no JSON object.
pub async fn run(context: &Context, body: &Document) -> Result<Value, Thrown> {
    let asked = request_of(context, body)?;
    let reply = graphql::handle(context, &asked, chrono::Utc::now().timestamp()).await;
    let answer = serde_json::from_slice::<Value>(&reply.body)
        .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&reply.body).into_owned()));
    Ok(json!({ "status": reply.status, "body": answer }))
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;

    /// A project whose database is never reached : the checks come before.
    fn offline() -> (tempfile::TempDir, Context) {
        let folder = tempfile::tempdir().unwrap();
        let own = folder.path().join("api_maker");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(own.join("config.toml"), "[db]\nurl = \"postgresql://nobody@127.0.0.1:1/none\"\n").unwrap();
        let context = Context::of_folder(&own, &|_| None).unwrap();
        (folder, context)
    }

    fn said(thrown: &Thrown) -> String {
        format!("{thrown:?}")
    }

    #[test]
    fn a_run_of_the_page_is_the_request_an_app_sends() {
        let (_folder, context) = offline();
        assert!(said(&request_of(&context, &doc! {}).unwrap_err()).contains("Write a query."));
        assert!(said(&request_of(&context, &doc! { "query": "  " }).unwrap_err()).contains("Write a query."));
        let error = request_of(&context, &doc! { "query": "{ a }", "variables": "{ nope" }).unwrap_err();
        assert!(said(&error).contains("The variables are no JSON"), "{error:?}");
        let error = request_of(&context, &doc! { "query": "{ a }", "variables": "[1]" }).unwrap_err();
        assert!(said(&error).contains("The variables are a JSON object."), "{error:?}");

        let asked = request_of(&context, &doc! { "query": " { tasks } ", "variables": "{\"id\": 1}" }).unwrap();
        assert_eq!((asked.method.as_str(), asked.path.as_str()), ("POST", "/graphql/v1"));
        assert_eq!(asked.header("apikey"), Some(context.keys.anon_key.as_str()), "the anon key by default");
        assert_eq!(asked.header("authorization"), Some(format!("Bearer {}", context.keys.anon_key).as_str()));
        let body: Value = serde_json::from_slice(&asked.body).unwrap();
        assert_eq!(body, json!({ "query": "{ tasks }", "variables": { "id": 1 } }));

        let asked = request_of(
            &context,
            &doc! { "query": "query Q { a }", "role": "service_role", "operationName": "Q", "variables": "" },
        )
        .unwrap();
        assert_eq!(asked.header("apikey"), Some(context.keys.service_role_key.as_str()));
        let body: Value = serde_json::from_slice(&asked.body).unwrap();
        assert_eq!(body, json!({ "query": "query Q { a }", "variables": null, "operationName": "Q" }));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_page_turns_pg_graphql_on_and_runs_a_query() {
        let Some(url) = crate::supabase::test_services::supabase_database() else { return };
        let folder = tempfile::tempdir().unwrap();
        let own = folder.path().join("api_maker");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(own.join("config.toml"), format!("[db]\nurl = \"{url}\"\n")).unwrap();
        let context = Context::of_folder(&own, &|_| None).unwrap();
        let (app, _root) = crate::testing::app().await;
        let state = turn_on(&app, &context).await.unwrap();
        assert!(state["installed"].is_string(), "{state}");
        assert_eq!((state["function"].as_bool(), state["exposed"].as_bool()), (Some(true), Some(true)), "{state}");
        assert!(state["url"].as_str().unwrap().ends_with("/graphql/v1"), "{state}");
        // pg_graphql reads the catalog : a table another test makes or drops at that moment fails the query
        // (`relation "<oid>" does not exist`, `Error while loading schema`). The tests share one database : the
        // query, which can not fail else, is asked again then.
        let mut ran = Value::Null;
        for _ in 0..5 {
            ran = run(&context, &doc! { "query": EXAMPLE }).await.unwrap();
            if ran["body"]["errors"].is_null() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        }
        assert_eq!(ran, json!({ "status": 200, "body": { "data": { "__typename": "Query" } } }));
        // A query pg_graphql refuses : its errors, as GraphQL answers them (a 200).
        let refused = run(&context, &doc! { "query": "{ nothingHere }", "role": "service_role" }).await.unwrap();
        assert_eq!(refused["status"], json!(200));
        assert!(refused["body"]["errors"][0]["message"].as_str().is_some(), "{refused}");
    }
}
