//! `/graphql/v1` : GraphQL, as Supabase answers it.
//!
//! Supabase's gateway hands a request of GraphQL to PostgREST as a call of the function `graphql` (`/rpc/graphql`) in
//! the schema `graphql_public` : it adds `Content-Profile: graphql_public` unless the request names a profile itself.
//! The function is pg_graphql's : it runs the query as the caller's role, with the claims of its token, so the
//! policies of the tables decide what it reads and writes, as for `/rest/v1`. Here the same call goes to `/rest/v1`
//! ([`super::rest`]) : the keys, the errors and the answers are PostgREST's.
//!
//! - **The extension** : a migration turns it on (`create extension if not exists pg_graphql;`), as on Supabase, where
//!   it is off in a new project. Without it, the image of Supabase's PostgreSQL has a function in its place which
//!   answers `{"errors":[{"message":"pg_graphql extension is not enabled."}]}`, and so does this endpoint.
//! - **The schema** : `graphql_public` is exposed (`[api] schemas`), as it is by default. When it is not, the answer
//!   is PostgREST's `PGRST106`, as Supabase's.
//! - **GET** : the gateway sets `Content-Profile` only, so PostgREST looks for the function in the first schema, as
//!   Supabase does : POST is the way.

use super::{Asked, Context, Reply};

/// Where GraphQL answers.
pub const PATH: &str = "/graphql/v1";
/// The schema of pg_graphql's function, as the gateway names it.
pub const SCHEMA: &str = "graphql_public";

/// Whether a path is GraphQL's.
#[must_use]
pub fn is_path(path: &str) -> bool {
    path == PATH || path.starts_with(&format!("{PATH}/"))
}

/// The request of PostgREST the gateway makes of a request of GraphQL : `/rpc/graphql` (with what follows `/graphql/v1`),
/// and `Content-Profile: graphql_public` unless the request names a profile.
#[must_use]
pub fn as_rpc(asked: &Asked) -> Asked {
    let mut rpc = asked.clone();
    let rest = asked.path.strip_prefix(PATH).unwrap_or_default();
    rpc.path = format!("/rest/v1/rpc/graphql{rest}");
    if rpc.header("content-profile").is_none() {
        rpc.headers.push(("content-profile".to_owned(), SCHEMA.to_owned()));
    }
    rpc
}

/// Answers a request of `/graphql/v1`.
pub async fn handle(context: &Context, asked: &Asked, now: i64) -> Reply {
    if asked.path.strip_prefix(PATH) == Some("/") {
        return Reply::of_error(&super::ApiError::new(404, "PGRST125", "Invalid path specified in request URL"));
    }
    super::rest::handle(context, &as_rpc(asked), now).await
}

/// Where pg_graphql is : `installed` (its version), `available` (in the database's extensions, not turned on), or
/// neither, and whether its schema is exposed. For the panel.
///
/// # Errors
///
/// A database which does not answer.
pub async fn state(context: &Context) -> Result<serde_json::Value, super::SqlError> {
    let found = context
        .sql_json(
            "SELECT json_build_object('installed', (SELECT extversion FROM pg_extension WHERE extname = 'pg_graphql'), \
             'available', (SELECT default_version FROM pg_available_extensions WHERE name = 'pg_graphql'), \
             'function', EXISTS (SELECT 1 FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace \
               WHERE n.nspname = 'graphql_public' AND p.proname = 'graphql'))::text",
            &[],
        )
        .await?
        .unwrap_or_default();
    let mut state = found;
    state["exposed"] = serde_json::Value::Bool(context.schemas().iter().any(|schema| schema == SCHEMA));
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(method: &str, path: &str, headers: &[(&str, &str)]) -> Asked {
        Asked {
            method: method.to_owned(),
            path: path.to_owned(),
            query: String::new(),
            headers: headers.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect(),
            body: bytes::Bytes::from_static(br#"{"query":"{ __typename }"}"#),
            remote: std::net::IpAddr::from([127, 0, 0, 1]),
        }
    }

    #[test]
    fn graphql_is_its_own_path() {
        assert!(is_path("/graphql/v1"));
        assert!(is_path("/graphql/v1/"));
        assert!(!is_path("/graphql/v10"));
        assert!(!is_path("/graphql"));
        assert!(super::super::is_endpoint("/graphql/v1"), "the engine answers it");
        for path in
            ["/rest/v1", "/rest/v1/", "/rest/v1/orders", "/auth/v1/token", "/storage/v1/object/a", "/graphql/v1/"]
        {
            assert!(super::super::is_endpoint(path), "{path}");
        }
        for path in
            ["", "/", "/rest", "/rest/v", "/rest/v10", "/rest/v1x/orders", "/api/rest/v1/orders", "rest/v1", "/Rest/v1"]
        {
            assert!(!super::super::is_endpoint(path), "{path}");
        }
    }

    #[test]
    fn a_request_becomes_the_call_the_gateway_makes() {
        let rpc = as_rpc(&asked("POST", "/graphql/v1", &[("apikey", "key"), ("content-type", "application/json")]));
        assert_eq!(rpc.path, "/rest/v1/rpc/graphql");
        assert_eq!(rpc.header("content-profile"), Some("graphql_public"));
        assert_eq!(rpc.header("apikey"), Some("key"), "the key goes on");
        assert_eq!(rpc.body, bytes::Bytes::from_static(br#"{"query":"{ __typename }"}"#), "the body as it is");
        // A profile the request names stays : the gateway adds one only when there is none.
        let named = as_rpc(&asked("POST", "/graphql/v1", &[("content-profile", "public")]));
        assert_eq!(named.headers_named("content-profile").collect::<Vec<_>>(), ["public"]);
        // What follows the path follows the function, as the gateway strips the path.
        assert_eq!(as_rpc(&asked("POST", "/graphql/v1/", &[])).path, "/rest/v1/rpc/graphql/");
        let get = as_rpc(&asked("GET", "/graphql/v1", &[]));
        assert_eq!((get.method.as_str(), get.header("accept-profile")), ("GET", None));
    }

    /// A query of `/graphql/v1`, as an app sends it with a key.
    /// pg_graphql reads the catalog : a table another test makes or drops at that moment fails the query (`relation
    /// "<oid>" does not exist`, `Error while loading schema`). The tests share one database : the query is asked again.
    async fn query(context: &Context, key: &str, text: &str) -> (u16, serde_json::Value) {
        let mut answer = (0, serde_json::Value::Null);
        for _ in 0..5 {
            let mut request = asked(
                "POST",
                PATH,
                &[("apikey", key), ("authorization", &format!("Bearer {key}")), ("content-type", "application/json")],
            );
            request.body = bytes::Bytes::from(serde_json::json!({ "query": text }).to_string());
            let reply = handle(context, &request, chrono::Utc::now().timestamp()).await;
            answer = (reply.status, serde_json::from_slice(&reply.body).unwrap_or(serde_json::Value::Null));
            let said = answer.1.to_string();
            if !said.contains("\\\" does not exist") && !said.contains("Error while loading schema") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        }
        answer
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn graphql_reads_what_the_policies_let_the_caller_read() {
        let Some(url) = crate::supabase::test_services::supabase_database() else { return };
        let folder = tempfile::tempdir().unwrap();
        let own = folder.path().join("api_maker");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(own.join("config.toml"), format!("[db]\nurl = \"{url}\"\n")).unwrap();
        let context = Context::of_folder(&own, &|_| None).unwrap();
        let (anon, service) = (context.keys.anon_key.clone(), context.keys.service_role_key.clone());
        // No key : anybody's request on a developer's machine, and the refusal of the gateway where the project is reached from
        // the Internet.
        let mut keyless = asked("POST", PATH, &[("content-type", "application/json")]);
        keyless.body = bytes::Bytes::from_static(br#"{"query":"{ __typename }"}"#);
        let reply = handle(&context, &keyless, chrono::Utc::now().timestamp()).await;
        assert_eq!(reply.status, 200, "{}", String::from_utf8_lossy(&reply.body));
        let settings = format!("[api]\nexternal_url = \"https://gq.example.com\"\n\n[db]\nurl = \"{url}\"\n");
        std::fs::write(own.join("config.toml"), settings).unwrap();
        let far = Context::of_folder(&own, &|_| None).unwrap();
        assert_eq!(handle(&far, &keyless, chrono::Utc::now().timestamp()).await.status, 401);

        let table = format!("gq_{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        context.turn_on_extension("pg_graphql").await.unwrap();
        for statement in [
            format!("CREATE TABLE public.{table} (id serial PRIMARY KEY, title text NOT NULL, shown boolean NOT NULL)"),
            format!("ALTER TABLE public.{table} ENABLE ROW LEVEL SECURITY"),
            format!("CREATE POLICY \"shown rows\" ON public.{table} FOR SELECT TO anon USING (shown)"),
            format!("GRANT SELECT ON public.{table} TO anon"),
            format!("INSERT INTO public.{table} (title, shown) VALUES ('one', true), ('two', false), ('three', true)"),
        ] {
            context.sql(&statement, &[]).await.unwrap();
        }
        let text =
            format!("{{ {table}Collection(orderBy: [{{ id: AscNullsLast }}]) {{ edges {{ node {{ title }} }} }} }}");
        let titles = |answer: &serde_json::Value| -> Vec<String> {
            answer["data"][format!("{table}Collection")]["edges"]
                .as_array()
                .map(|edges| {
                    edges.iter().filter_map(|edge| edge["node"]["title"].as_str().map(str::to_owned)).collect()
                })
                .unwrap_or_default()
        };
        let (status, seen) = query(&context, &anon, &text).await;
        assert_eq!(status, 200, "{seen}");
        assert_eq!(titles(&seen), ["one", "three"], "the policy decides : {seen}");
        let (status, all) = query(&context, &service, &text).await;
        assert_eq!(status, 200, "{all}");
        assert_eq!(titles(&all), ["one", "two", "three"], "the service role is above the policies : {all}");
        // A mutation the anon role may not make : pg_graphql's error, in a 200, as Supabase answers.
        let (status, refused) =
            query(&context, &anon, &format!("mutation {{ insertInto{table}Collection(objects: [{{ title: \"x\", shown: true }}]) {{ affectedCount }} }}"))
                .await;
        assert_eq!(status, 200, "{refused}");
        assert!(refused["errors"].is_array(), "{refused}");
        // The table stays : a table dropped while another query of pg_graphql reads the catalog fails that query
        // (`relation "<oid>" does not exist`), and the tests run side by side on one database.
    }
}
