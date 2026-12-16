//! Which requests of an account are written to its logs (`LogUtils.shouldSaveLog`).
//!
//! An account says it in its default log profile : every API of a kind (`apisRegex`), or the instances,
//! databases, tables and APIs it lists (`queryParams`), each with whether the answer is written too. An answer
//! which failed is always written with its request.

use am_value::js::value::is_truthy;
use bson::Document;

use crate::consts::ApiCategory;

/// What a profile is asked about : the API of a request, and how the request ended.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Asked<'a> {
    /// The kind of API.
    pub category: ApiCategory,
    /// The instance, the database and the table of an API of a table, as the API names them.
    pub instance: &'a str,
    #[allow(missing_docs, reason = "see instance")]
    pub database: &'a str,
    #[allow(missing_docs, reason = "see instance")]
    pub table: &'a str,
    /// `instance:database:table:API_ID` for an API of a table.
    pub unique_id: &'a str,
    /// The name of a custom API, the name the admin panel shows for any other.
    pub name: &'a str,
    /// The id of the API : `HASH_DATA`.
    pub id: &'a str,
    /// The event a call of the emit API is for.
    pub event: Option<&'a str>,
    /// The request was answered without an error.
    pub success: bool,
}

/// Whether the request is logged. `Some(true)` : with its answer.
pub(crate) fn saves(profile: &Document, asked: &Asked<'_>) -> Option<bool> {
    let all =
        |name: &str| profile.get_document("apisRegex").ok().and_then(|every| every.get(name)).is_some_and(is_truthy);
    let listed = |list: &str, name: &str| {
        let names = profile.get_document("queryParams").ok().and_then(|lists| lists.get_array(list).ok());
        names.is_some_and(|names| names.iter().any(|listed| listed.as_str() == Some(name)))
    };
    // What the profile says about the answers of one API : written when the API says so.
    let with_answer = |settings: &str, name: &str| {
        let of_api = profile.get_document(settings).ok().and_then(|settings| settings.get_document(name).ok());
        of_api.and_then(|of_api| of_api.get("saveResponseInLog")).is_some_and(is_truthy)
    };
    let failed = !asked.success;
    match asked.category {
        ApiCategory::Instances => {
            let database = format!("{}:{}", asked.instance, asked.database);
            let table = format!("{database}:{}", asked.table);
            let of_instance = listed("instanceNames", asked.instance);
            let of_database = of_instance && listed("databaseNames", &database);
            let of_table = of_database && listed("collectionNames", &table);
            if all("allInstances")
                || (of_instance && all("allDatabases"))
                || (of_database && all("allCollections"))
                || (of_table && all("allInstanceApis"))
            {
                Some(failed)
            } else if of_table && listed("supportedApiNames", asked.unique_id) {
                Some(failed || with_answer("supportedApiLog", asked.unique_id))
            } else {
                None
            }
        }
        ApiCategory::CustomApis => {
            if all("allCustomApis") {
                Some(failed)
            } else if listed("customApiNames", asked.name) {
                Some(failed || with_answer("functionsLog", asked.name))
            } else {
                None
            }
        }
        ApiCategory::SystemApis => {
            let (logged, answer) = match asked.event {
                Some(_) if all("allEvents") => (true, false),
                Some(event) if listed("eventNames", event) => (true, with_answer("eventLog", event)),
                Some(_) => (false, false),
                None if all("allSystemApis") => (true, false),
                None if listed("systemApiNames", asked.id) => (true, with_answer("systemApisLog", asked.id)),
                None => (false, false),
            };
            logged.then_some(failed || answer)
        }
        // What a client of a web socket event was told is written when the event says so, whatever every event
        // is logged with. `name` is the id of the event : `Custom APIs:getOrders`.
        ApiCategory::WebSocketEvent => {
            if all("allWebSocketEvents") {
                Some(false)
            } else if listed("webSocketEventNames", asked.name) {
                Some(with_answer("webSocketEventsLog", asked.name))
            } else {
                None
            }
        }
        // The answer of a run is written when the scheduler says so, whatever every scheduler is logged with.
        ApiCategory::Schedulers => {
            if all("allSchedulers") {
                Some(false)
            } else if listed("schedulerNames", asked.name) {
                Some(with_answer("schedulersLog", asked.name))
            } else {
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use bson::{Bson, doc};

    use super::*;

    fn list(names: &[&str]) -> Bson {
        Bson::Array(names.iter().map(|name| Bson::String((*name).to_owned())).collect())
    }

    fn table(success: bool) -> Asked<'static> {
        Asked {
            category: ApiCategory::Instances,
            instance: "mongodb",
            database: "inventory",
            table: "orders",
            unique_id: "mongodb:inventory:orders:SCHEMA_GET_ALL",
            name: "Get all - schema",
            id: "SCHEMA_GET_ALL",
            event: None,
            success,
        }
    }

    #[test]
    fn a_profile_without_anything_logs_nothing() {
        assert_eq!(saves(&doc! {}, &table(true)), None);
        assert_eq!(saves(&doc! { "apisRegex": {}, "queryParams": {} }, &table(false)), None);
    }

    #[test]
    fn every_api_of_a_kind_is_logged_and_what_failed_with_its_answer() {
        let profile = doc! { "apisRegex": { "allInstances": true, "allCustomApis": true, "allSystemApis": true } };
        assert_eq!(saves(&profile, &table(true)), Some(false));
        assert_eq!(saves(&profile, &table(false)), Some(true));
        let custom = Asked { category: ApiCategory::CustomApis, name: "hello", ..table(true) };
        assert_eq!(saves(&profile, &custom), Some(false));
        let system = Asked { category: ApiCategory::SystemApis, id: "HASH_DATA", ..table(false) };
        assert_eq!(saves(&profile, &system), Some(true));
        // An event is no system API for a profile.
        let event = Asked { category: ApiCategory::SystemApis, id: "EMIT_EVENT", event: Some("saved"), ..table(true) };
        assert_eq!(saves(&profile, &event), None);
        assert_eq!(saves(&doc! { "apisRegex": { "allEvents": true } }, &event), Some(false));
    }

    #[test]
    fn tables_are_logged_as_far_as_the_lists_of_the_profile_reach() {
        let lists = |every: &str, more: Document| {
            let mut query_params = doc! { "instanceNames": list(&["mongodb"]) };
            query_params.extend(more);
            doc! { "apisRegex": { every: true }, "queryParams": query_params }
        };
        // The instance with all its databases.
        assert_eq!(saves(&lists("allDatabases", doc! {}), &table(true)), Some(false));
        let other = Asked { instance: "mysql_8", ..table(true) };
        assert_eq!(saves(&lists("allDatabases", doc! {}), &other), None);
        // A database with all its tables : the database is named with its instance.
        let database = doc! { "databaseNames": list(&["mongodb:inventory"]) };
        assert_eq!(saves(&lists("allCollections", database.clone()), &table(true)), Some(false));
        assert_eq!(saves(&lists("allCollections", doc! { "databaseNames": list(&["inventory"]) }), &table(true)), None);
        // A table with all its APIs.
        let mut of_table = database;
        of_table.insert("collectionNames", list(&["mongodb:inventory:orders"]));
        assert_eq!(saves(&lists("allInstanceApis", of_table.clone()), &table(true)), Some(false));
        assert_eq!(saves(&lists("nothing", of_table.clone()), &table(true)), None);
        // Single APIs, each with whether its answers are written.
        of_table.insert("supportedApiNames", list(&["mongodb:inventory:orders:SCHEMA_GET_ALL"]));
        let mut profile = lists("nothing", of_table);
        assert_eq!(saves(&profile, &table(true)), Some(false));
        assert_eq!(saves(&profile, &table(false)), Some(true));
        assert_eq!(
            saves(&profile, &Asked { unique_id: "mongodb:inventory:orders:SCHEMA_POST_QUERY", ..table(true) }),
            None
        );
        profile.insert(
            "supportedApiLog",
            doc! { "mongodb:inventory:orders:SCHEMA_GET_ALL": { "saveResponseInLog": true } },
        );
        assert_eq!(saves(&profile, &table(true)), Some(true));
    }

    #[test]
    fn custom_and_system_apis_are_logged_by_their_names() {
        let profile = doc! {
            "queryParams": { "customApiNames": list(&["hello"]), "systemApiNames": list(&["HASH_DATA"]), "eventNames": list(&["saved"]) },
            "functionsLog": { "hello": { "saveResponseInLog": true } },
            "systemApisLog": { "HASH_DATA": { "saveResponseInLog": false } },
            "eventLog": { "saved": { "saveResponseInLog": true } },
        };
        let custom = |name: &'static str| Asked { category: ApiCategory::CustomApis, name, ..table(true) };
        assert_eq!(saves(&profile, &custom("hello")), Some(true));
        assert_eq!(saves(&profile, &custom("other")), None);
        let system =
            |id: &'static str, success: bool| Asked { category: ApiCategory::SystemApis, id, ..table(success) };
        assert_eq!(saves(&profile, &system("HASH_DATA", true)), Some(false));
        assert_eq!(saves(&profile, &system("HASH_DATA", false)), Some(true));
        assert_eq!(saves(&profile, &system("ENCRYPT_DATA", false)), None);
        let event = |name: &'static str| Asked { event: Some(name), ..system("EMIT_EVENT", true) };
        assert_eq!(saves(&profile, &event("saved")), Some(true));
        assert_eq!(saves(&profile, &event("other")), None);
    }
}
