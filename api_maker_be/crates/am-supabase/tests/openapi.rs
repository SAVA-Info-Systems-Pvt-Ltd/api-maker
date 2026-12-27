//! The OpenAPI document of `/rest/v1/` against the one PostgREST 16.7 gave for the same schema, to a visitor and to the
//! server (27 Dec 2026) : `data/described.sql` is in `am-core/src/supabase/testdata/postgrest`, where the same is asked of
//! a database. `data/described_{tables,functions}_*.json` are the answers of the two statements as each role.

use am_supabase::rest::openapi::{Place, document};
use am_supabase::rest::schema::SchemaCache;
use serde_json::Value;

#[allow(clippy::expect_used, reason = "a test : the catalog is its own data")]
fn cache() -> SchemaCache {
    let schemas = ["described", "described_plain", "public"].map(str::to_owned);
    SchemaCache::from_catalog(include_str!("data/described_catalog.json"), &schemas).expect("the catalog")
}

/// Where two documents differ, a line for each place. (PostgREST gives its tables in no order.)
fn differ(wanted: &Value, made: &Value, at: &str, out: &mut Vec<String>) {
    match (wanted, made) {
        (Value::Object(wanted), Value::Object(made)) => {
            for (name, value) in wanted {
                match made.get(name) {
                    Some(made) => differ(value, made, &format!("{at}.{name}"), out),
                    None => out.push(format!("{at}.{name} : {value} is not there")),
                }
            }
            out.extend(
                made.iter()
                    .filter(|(name, _)| !wanted.contains_key(*name))
                    .map(|(name, value)| format!("{at}.{name} : {value} is too much")),
            );
        }
        (Value::Array(wanted), Value::Array(made)) if wanted.len() == made.len() => {
            for (index, (wanted, made)) in wanted.iter().zip(made).enumerate() {
                differ(wanted, made, &format!("{at}[{index}]"), out);
            }
        }
        _ if wanted == made => {}
        _ => out.push(format!("{at} : {wanted}, made {made}")),
    }
}

#[test]
#[allow(clippy::expect_used, reason = "a test : its answers are its own data")]
fn the_document_is_the_one_postgrest_gave() {
    let cache = cache();
    let place = Place::of_url("http://127.0.0.1:55778").expect("an address");
    for (who, tables, functions, wanted) in [
        (
            "a visitor",
            include_str!("data/described_tables_anon.json"),
            include_str!("data/described_functions_anon.json"),
            include_str!("data/described_openapi_anon.json"),
        ),
        (
            "the server",
            include_str!("data/described_tables_service_role.json"),
            include_str!("data/described_functions_service_role.json"),
            include_str!("data/described_openapi_service_role.json"),
        ),
    ] {
        let made = document(&cache, "described", tables, functions, &place, false).expect("the document");
        let wanted: Value = serde_json::from_str(wanted).expect("the document of PostgREST");
        let mut wrong = Vec::new();
        differ(&wanted, &made, "", &mut wrong);
        assert!(wrong.is_empty(), "{who} : {} places differ\n{}", wrong.len(), wrong.join("\n"));
    }
}

#[test]
#[allow(clippy::expect_used, reason = "a test : its answers are its own data")]
fn the_document_says_that_a_token_goes_with_a_request_when_it_is_asked_to() {
    let place = Place::of_url("https://api.example.com/rest/v1").expect("an address");
    let nothing = r#"{"comment":null,"tables":[]}"#;
    let made = document(&cache(), "described", nothing, "[]", &place, true).expect("the document");
    assert_eq!(made["securityDefinitions"]["JWT"]["name"], "Authorization");
    assert_eq!(made["security"], serde_json::json!([{ "JWT": [] }]));
    assert_eq!((&made["host"], &made["basePath"]), (&Value::from("api.example.com:443"), &Value::from("/rest/v1")));
    assert_eq!(made["schemes"], serde_json::json!(["https"]));
    // A schema without a comment, and without tables.
    assert_eq!(made["info"]["title"], "PostgREST API");
    assert!(made.get("definitions").is_none());
    assert!(document(&cache(), "described", "nothing", "[]", &place, false).is_err());
}
