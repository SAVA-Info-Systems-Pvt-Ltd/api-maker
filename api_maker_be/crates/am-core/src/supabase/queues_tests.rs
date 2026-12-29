//! Supabase Queues : the names, the statements, the script which exposes them ; and (with a scratch Supabase
//! database, `AM_TEST_SUPABASE_DB`) the page's actions and supabase-js's calls of `pgmq_public` as each role.

use serde_json::{Map, Value, json};

use super::*;
use crate::supabase::{Asked, Context};

#[test]
fn a_queue_is_named_as_pgmq_and_the_dashboard_take_it() {
    for good in ["jobs", "task_events", "q1", &"a".repeat(47)] {
        assert!(name_ok(good), "{good}");
    }
    for bad in ["", "Jobs", "my-queue", "a b", "jobs;drop", "é", &"a".repeat(48), "x\"y"] {
        assert!(!name_ok(bad), "{bad}");
    }
    assert_eq!(table_of("jobs", false), "pgmq.\"q_jobs\"");
    assert_eq!(table_of("jobs", true), "pgmq.\"a_jobs\"");
    assert!(matches!(checked(" jobs "), Ok("jobs")));
    assert!(matches!(checked("x;y"), Err(Refused::Asked(_))));
}

#[test]
fn a_queue_is_made_with_the_rights_it_is_asked_for() {
    assert_eq!(creation("jobs", false, false, false), ["SELECT pgmq.create('jobs')"]);
    assert_eq!(creation("fast", true, false, false), ["SELECT pgmq.create_unlogged('fast')"]);
    let guarded = creation("jobs", false, true, false);
    assert_eq!(guarded.len(), 3);
    assert_eq!(guarded[1], "ALTER TABLE pgmq.\"q_jobs\" ENABLE ROW LEVEL SECURITY");
    assert_eq!(guarded[2], "ALTER TABLE pgmq.\"a_jobs\" ENABLE ROW LEVEL SECURITY");
    let shared = creation("jobs", false, true, true);
    assert!(
        shared.contains(&"GRANT SELECT, INSERT, UPDATE, DELETE ON TABLE pgmq.\"q_jobs\" TO authenticated".to_owned())
    );
    assert!(shared.contains(&"GRANT SELECT, INSERT ON TABLE pgmq.\"a_jobs\" TO authenticated".to_owned()));
    assert_eq!(shared.iter().filter(|statement| statement.starts_with("CREATE POLICY")).count(), 2);
    // Without row level security, the grants are enough : no policy is made.
    let open = creation("jobs", false, false, true);
    assert!(!open.iter().any(|statement| statement.starts_with("CREATE POLICY")));
}

#[test]
fn the_script_which_exposes_the_queues_makes_what_supabase_js_calls() {
    for function in FUNCTIONS {
        assert!(EXPOSE.contains(&format!("create or replace function pgmq_public.{function}(")), "{function}");
    }
    // The names of the arguments are the ones supabase-js sends.
    for argument in [
        "queue_name text",
        "message jsonb",
        "messages jsonb[]",
        "sleep_seconds integer",
        "message_id bigint",
        "n integer",
    ] {
        assert!(EXPOSE.contains(argument), "{argument}");
    }
    assert!(EXPOSE.contains("grant usage on schema pgmq_public to postgres, anon, authenticated, service_role;"));
    assert!(EXPOSE.contains("grant all privileges on all tables in schema pgmq to postgres, service_role;"));
    // Every function runs with an empty search path : no object of another schema stands in for pgmq's.
    assert_eq!(EXPOSE.matches("set search_path = ''").count(), FUNCTIONS.len());
    assert!(EXPOSE.contains(r#"'Reads up to "n" messages"#));
    // It runs as a migration runs : one statement after the other, the bodies of the functions and the DO block whole.
    let statements = am_supabase::import::sql::split(EXPOSE);
    assert_eq!(statements.len(), 21, "{statements:#?}");
    // With its lock first : one statement more, the lock alone.
    let locked = am_supabase::import::sql::split(&format!("{DDL_LOCK};\n{EXPOSE}"));
    assert_eq!(locked.len(), 22);
    assert_eq!(locked[0].text, DDL_LOCK);
    assert!(statements.iter().all(|statement| !statement.text.trim().is_empty()));
    let block = statements.iter().find(|statement| statement.text.starts_with("do $$")).expect("the DO block");
    assert!(block.text.trim_end().ends_with("end $$"), "{}", block.text);
    assert_eq!(
        statements.iter().filter(|statement| statement.text.starts_with("create or replace function")).count(),
        6
    );
    let error = Refused::from(crate::supabase::SqlError::Unreachable("down".to_owned()));
    assert_eq!(error, Refused::Database("down".to_owned()));
}

// ─────────────────────────────────────────────────────────────── on a scratch Supabase database

/// A project of a scratch database : its folder (with config.toml) and its context.
fn project(url: &str) -> (tempfile::TempDir, Context) {
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(
        own.join("config.toml"),
        format!("# The project of the queues\n[project]\nname = \"queues\"\n\n[api]\n# what is exposed\nschemas = [\"public\", \"graphql_public\"]\n\n[db]\nurl = \"{url}\"\n"),
    )
    .unwrap();
    (folder, Context::of_folder(&own, &|_| None).unwrap())
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// The token of a signed-in user.
fn user_token(context: &Context) -> String {
    let mut claims = Map::new();
    claims.insert("role".to_owned(), json!("authenticated"));
    claims.insert("aud".to_owned(), json!("authenticated"));
    claims.insert("sub".to_owned(), json!(uuid::Uuid::new_v4().to_string()));
    claims.insert("iat".to_owned(), json!(now()));
    claims.insert("exp".to_owned(), json!(now() + 3600));
    am_crypto::jws::sign_hs256(&claims, context.keys.jwt_secret.as_bytes())
}

/// A call of supabase-js : `supabase.schema('pgmq_public').rpc(function, arguments)`, with a key and a token.
async fn rpc(context: &Context, key: &str, token: &str, function: &str, arguments: &Value) -> (u16, Value) {
    let asked = Asked {
        method: "POST".to_owned(),
        path: format!("/rest/v1/rpc/{function}"),
        query: String::new(),
        headers: vec![
            ("apikey".to_owned(), key.to_owned()),
            ("authorization".to_owned(), format!("Bearer {token}")),
            ("content-type".to_owned(), "application/json".to_owned()),
            ("content-profile".to_owned(), SCHEMA.to_owned()),
        ],
        body: bytes::Bytes::from(arguments.to_string()),
        remote: std::net::IpAddr::from([127, 0, 0, 1]),
    };
    let reply = crate::supabase::rest::handle(context, &asked, now()).await;
    (reply.status, serde_json::from_slice(&reply.body).unwrap_or(Value::Null))
}

fn queue_name() -> String {
    format!("jobs_{}", &uuid::Uuid::new_v4().simple().to_string()[..8])
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_page_turns_queues_on_exposes_them_and_works_their_messages() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let (_folder, context) = project(&url);
    let before = state(&context).await.unwrap();
    assert!(before["available"].is_string(), "the image of Supabase has pgmq : {before}");
    turn_on(&context).await.unwrap();
    expose(&context).await.unwrap();
    let after = state(&context).await.unwrap();
    assert!(after["installed"].is_string(), "{after}");
    assert_eq!((after["functions"].as_bool(), after["exposed"].as_bool()), (Some(true), Some(true)), "{after}");
    // The schema is exposed now, and written into config.toml with the others : the comments stay.
    assert_eq!(context.schemas().as_ref(), &["public", "graphql_public", "pgmq_public"]);
    let written = std::fs::read_to_string(context.folder.join("config.toml")).unwrap();
    assert!(
        written.contains("# what is exposed\nschemas = [\"public\", \"graphql_public\", \"pgmq_public\"]\n"),
        "{written}"
    );
    assert!(written.starts_with("# The project of the queues\n"), "{written}");
    // Exposed twice : nothing changes.
    expose(&context).await.unwrap();
    assert_eq!(context.schemas().len(), 3);

    let name = queue_name();
    create(&context, &name, false, true, false).await.unwrap();
    assert!(
        matches!(create(&context, &name, false, true, false).await, Err(Refused::Asked(said)) if said.contains("already"))
    );
    assert!(matches!(create(&context, "Bad-Name", false, false, false).await, Err(Refused::Asked(_))));
    let listed = state(&context).await.unwrap();
    let queue =
        listed["queues"].as_array().unwrap().iter().find(|queue| queue["name"] == json!(name)).cloned().unwrap();
    assert_eq!(
        (queue["rls"].as_bool(), queue["unlogged"].as_bool(), queue["length"].as_i64()),
        (Some(true), Some(false), Some(0))
    );

    let first = send(&context, &name, &json!({ "task": 1 }), 0).await.unwrap();
    let second = send(&context, &name, &json!({ "task": 2 }), 0).await.unwrap();
    assert!(second > first);
    assert!(matches!(send(&context, &name, &json!({}), -1).await, Err(Refused::Asked(_))));
    let page = messages(&context, &name, false).await.unwrap();
    assert_eq!(page["total"], json!(2));
    assert_eq!(page["messages"][0]["message"], json!({ "task": 2 }), "the newest first");
    assert!(settle(&context, &name, first, true).await.unwrap(), "archived");
    assert_eq!(messages(&context, &name, true).await.unwrap()["messages"][0]["message"], json!({ "task": 1 }));
    assert!(settle(&context, &name, second, false).await.unwrap(), "deleted");
    assert!(!settle(&context, &name, second, false).await.unwrap(), "gone already");
    send(&context, &name, &json!({ "task": 3 }), 30).await.unwrap();
    assert_eq!(purge(&context, &name).await.unwrap(), 1);
    drop_queue(&context, &name).await.unwrap();
    let gone = state(&context).await.unwrap();
    assert!(!gone["queues"].as_array().unwrap().iter().any(|queue| queue["name"] == json!(name)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn changes_at_once_wait_for_each_other() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let projects: Vec<(tempfile::TempDir, Context)> = (0..4).map(|_| project(&url)).collect();
    turn_on(&projects[0].1).await.unwrap();
    // Exposes, makes and drops of queues at the same moment, from four processes.
    let names: Vec<String> = (0..4).map(|_| queue_name()).collect();
    let exposes = projects.iter().map(|(_, context)| expose(context));
    let makes = projects.iter().zip(&names).map(|((_, context), name)| create(context, name, false, true, true));
    let (exposed, made) =
        futures_util::future::join(futures_util::future::join_all(exposes), futures_util::future::join_all(makes))
            .await;
    for done in exposed.into_iter().chain(made) {
        done.unwrap();
    }
    let drops = projects.iter().zip(&names).map(|((_, context), name)| drop_queue(context, name));
    let exposes = projects.iter().map(|(_, context)| expose(context));
    let (dropped, exposed) =
        futures_util::future::join(futures_util::future::join_all(drops), futures_util::future::join_all(exposes))
            .await;
    for done in dropped.into_iter().chain(exposed) {
        done.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn supabase_js_reaches_the_queues_as_each_role_may() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let (_folder, context) = project(&url);
    turn_on(&context).await.unwrap();
    expose(&context).await.unwrap();
    let (anon, service) = (context.keys.anon_key.clone(), context.keys.service_role_key.clone());
    let user = user_token(&context);

    // A queue for signed-in users, behind row level security.
    let shared = queue_name();
    create(&context, &shared, false, true, true).await.unwrap();
    let (status, ids) =
        rpc(&context, &anon, &user, "send", &json!({ "queue_name": shared, "message": { "hello": "world" } })).await;
    assert_eq!(status, 200, "{ids}");
    let id = ids[0].as_i64().expect("the id of the message");
    let (status, ids) = rpc(
        &context,
        &anon,
        &user,
        "send_batch",
        &json!({ "queue_name": shared, "messages": [{ "n": 1 }, { "n": 2 }] }),
    )
    .await;
    assert_eq!((status, ids.as_array().map(Vec::len)), (200, Some(2)), "{ids}");
    let (status, read) =
        rpc(&context, &anon, &user, "read", &json!({ "queue_name": shared, "sleep_seconds": 30, "n": 1 })).await;
    assert_eq!(status, 200, "{read}");
    assert_eq!(read[0]["msg_id"], json!(id));
    assert_eq!(read[0]["message"], json!({ "hello": "world" }));
    assert_eq!(read[0]["read_ct"], json!(1));
    // Read once, invisible for 30 seconds : the next read gives the next message.
    let (_, next) =
        rpc(&context, &anon, &user, "read", &json!({ "queue_name": shared, "sleep_seconds": 30, "n": 1 })).await;
    assert_eq!(next[0]["message"], json!({ "n": 1 }));
    let (status, archived) =
        rpc(&context, &anon, &user, "archive", &json!({ "queue_name": shared, "message_id": id })).await;
    assert_eq!((status, archived), (200, json!(true)));
    let (status, popped) = rpc(&context, &anon, &user, "pop", &json!({ "queue_name": shared })).await;
    assert_eq!(status, 200, "{popped}");
    assert_eq!(popped[0]["message"], json!({ "n": 2 }), "the one which was not read");
    let (status, deleted) =
        rpc(&context, &anon, &user, "delete", &json!({ "queue_name": shared, "message_id": id + 1 })).await;
    assert_eq!((status, deleted), (200, json!(true)));

    // Anyone else : no grant on the queue's table, as on Supabase.
    let (status, refused) = rpc(&context, &anon, &anon, "send", &json!({ "queue_name": shared, "message": {} })).await;
    assert_eq!(status, 401, "{refused}");
    assert_eq!(refused["code"], json!("42501"), "{refused}");

    // A queue for the service role alone : a signed-in user is refused, the secret key works.
    let private = queue_name();
    create(&context, &private, false, true, false).await.unwrap();
    let (status, refused) = rpc(&context, &anon, &user, "send", &json!({ "queue_name": private, "message": {} })).await;
    assert_eq!(status, 403, "{refused}");
    let (status, ids) = rpc(
        &context,
        &service,
        &service,
        "send",
        &json!({ "queue_name": private, "message": { "x": 1 }, "sleep_seconds": 0 }),
    )
    .await;
    assert_eq!(status, 200, "{ids}");

    // Not exposed : the schema is not one of the API's, as PostgREST answers.
    let (_other, unexposed) = project(&url);
    let asked = Asked {
        method: "POST".to_owned(),
        path: "/rest/v1/rpc/send".to_owned(),
        query: String::new(),
        headers: vec![
            ("apikey".to_owned(), unexposed.keys.service_role_key.clone()),
            ("content-type".to_owned(), "application/json".to_owned()),
            ("content-profile".to_owned(), SCHEMA.to_owned()),
        ],
        body: bytes::Bytes::from(json!({ "queue_name": private, "message": {} }).to_string()),
        remote: std::net::IpAddr::from([127, 0, 0, 1]),
    };
    let reply = crate::supabase::rest::handle(&unexposed, &asked, now()).await;
    let body: Value = serde_json::from_slice(&reply.body).unwrap();
    assert_eq!((reply.status, body["code"].as_str()), (406, Some("PGRST106")), "{body}");
    drop_queue(&context, &shared).await.unwrap();
    drop_queue(&context, &private).await.unwrap();
}
