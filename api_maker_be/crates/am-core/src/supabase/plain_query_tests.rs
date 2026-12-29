//! SQL of one's own on the database of a project (`executeQuery`, « Execute plain query ») : run as the role of the
//! caller with the claims of its token when the instance asks for row level security, its values bound. The tests need a
//! database with Supabase's roles (`AM_TEST_SUPABASE_DB`).

use std::sync::Arc;

use bson::oid::ObjectId;
use bson::{Bson, Document, doc};

use crate::error::Thrown;

/// Runs a plain query on an instance of the tests, as a caller with these claims.
async fn run(
    url: &str,
    row_level_security: bool,
    claims: Option<Document>,
    query: Bson,
) -> Result<Vec<Document>, Thrown> {
    let (app, _root) = crate::testing::app_on_store_with("plain_caller", &[]).await.expect("an application");
    let user = Arc::new(doc! { "_id": ObjectId::new(), "apiPath": "admin", "userType": "ADMIN", "active": true });
    let instance = doc! {
        "_id": ObjectId::new(), "user": user.get_object_id("_id").expect("id"), "active": true, "name": "supabase",
        "type": "POSTGRE_SQL_DB", "connectionStringForTesting": url,
        "rowLevelSecurity": { "enabled": row_level_security, "claimsFrom": "authSupabase" },
    };
    let (mut am, engine) = crate::sites::instances::reach(&app, &user, Arc::new(instance), "postgres", "")
        .await
        .expect("the instance is reached");
    if let Some(claims) = claims {
        am.common.auth.insert("authSupabase", claims);
    }
    let found = engine.plain(&app, &am, "postgres", &query).await?;
    Ok(found.as_array().expect("rows").iter().filter_map(|row| row.as_document().cloned()).collect())
}

fn message(outcome: Result<Vec<Document>, Thrown>) -> String {
    match outcome {
        Err(Thrown::Exception(exception)) => exception.message,
        other => panic!("refused : {other:?}"),
    }
}

#[tokio::test]
async fn a_plain_query_runs_as_its_caller() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let who = || Bson::from("select current_user::text as who, auth.uid()::text as uid");
    let user = "11111111-1111-4111-8111-111111111111";
    let signed_in = doc! { "role": "authenticated", "sub": user };
    let rows = run(&url, true, Some(signed_in.clone()), who()).await.expect("ran");
    assert_eq!(rows, [doc! { "who": "authenticated", "uid": user }]);
    // The secret key ; a call without claims of the project (the admin panel, API Maker itself) ; an instance which
    // does not ask for it.
    let rows = run(&url, true, Some(doc! { "role": "service_role" }), who()).await.expect("ran");
    assert_eq!(rows[0].get_str("who").ok(), Some("service_role"));
    for (asks, claims) in [(true, None), (false, Some(signed_in.clone()))] {
        let rows = run(&url, asks, claims, who()).await.expect("ran");
        assert_eq!(rows[0].get_str("who").ok(), Some("postgres"));
    }

    // The policies decide the rows of a grouped query too, and the rights of the role what it may read.
    let table = format!("plain_orders_{}", std::process::id());
    let make = format!(
        "DO $$ BEGIN CREATE TABLE public.{table} (id int, owner uuid, amount numeric); \
         INSERT INTO public.{table} VALUES (1, '{user}', 10), (2, '{user}', 5), (3, gen_random_uuid(), 100); \
         ALTER TABLE public.{table} ENABLE ROW LEVEL SECURITY; REVOKE ALL ON public.{table} FROM anon; \
         CREATE POLICY own ON public.{table} FOR SELECT TO authenticated USING (owner = auth.uid()); END $$"
    );
    run(&url, false, None, Bson::from(make)).await.expect("made");
    let sum = Bson::from(format!("select count(*)::int as n, sum(amount)::int as total from public.{table}"));
    let own = run(&url, true, Some(signed_in.clone()), sum.clone()).await.expect("ran");
    let all = run(&url, true, Some(doc! { "role": "service_role" }), sum.clone()).await.expect("ran");
    let closed = message(run(&url, true, Some(doc! { "role": "anon" }), sum).await);
    run(&url, false, None, Bson::from(format!("DROP TABLE public.{table}"))).await.expect("dropped");
    assert_eq!(own, [doc! { "n": 2, "total": 15 }], "the rows of the caller");
    assert_eq!(all, [doc! { "n": 3, "total": 115 }], "every row");
    assert_eq!(closed, format!("permission denied for table {table}"));
}

#[tokio::test]
async fn the_values_of_a_plain_query_are_bound() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let hostile = "x'; drop table users; --";
    let query = || {
        Bson::from(doc! {
            "text": "select $1::int + $2::int as n, $3::text as said, $4::jsonb->>'a' as a, $5::int[] @> array[2] as has, $6::text is null as none",
            "values": [40, 2, hostile, { "a": "b" }, [1, 2], Bson::Null],
        })
    };
    let wanted = doc! { "n": 42, "said": hostile, "a": "b", "has": true, "none": true };
    for claims in [None, Some(doc! { "role": "authenticated" })] {
        assert_eq!(run(&url, true, claims, query()).await.expect("ran").as_slice(), std::slice::from_ref(&wanted));
    }
    let one = run(&url, true, None, Bson::from(doc! { "text": "select 1 as one" })).await.expect("ran");
    assert_eq!(one, [doc! { "one": 1 }], "no values");
    let refused = |query: Document| run(&url, true, None, Bson::from(query));
    assert_eq!(message(refused(doc! { "text": "select 1", "values": "x" }).await), "Query values must be an array");
    assert_eq!(
        message(refused(doc! { "sql": "select 1" }).await),
        "A query must have either text or a name. Supplying neither is unsupported."
    );
}
