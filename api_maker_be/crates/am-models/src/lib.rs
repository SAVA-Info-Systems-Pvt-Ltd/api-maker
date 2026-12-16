//! API Maker's own collections : what mongoose does with their documents.
//!
//! The Node.js backend keeps its settings (instances, schemas, hooks, custom APIs, users…) in MongoDB through
//! mongoose models. What a document looks like once it is stored is decided there : the values are cast to the
//! kinds of the schema, texts are trimmed, defaults are filled in, sub documents get ids, the keys are put in an
//! order, and what does not fit is refused in mongoose's words. This crate does the same from the schemas of
//! those models (`am-core/assets/models.json`), so that a document saved here is, byte for byte, the document
//! the Node.js backend would have saved, and the admin panel gets the same answers.
//!
//! `tests/node_vectors.rs` holds every function to what the mongoose of the Node.js backend did with the same
//! input (`tests/data/vectors.json`, recorded from the Node.js edition).

pub mod cast;
pub mod document;
pub mod error;
pub mod filter;
pub mod inspect;
pub mod schema;
pub mod update;

pub use document::{Context, create, json_of, replacement};
pub use error::{CastError, Error, Problem, ValidationError};
pub use filter::{Refused, filter};
pub use schema::{Model, Schema, model};
pub use update::update;

#[cfg(test)]
mod tests {
    use bson::oid::ObjectId;
    use bson::{Bson, bson, doc};

    use super::*;

    const USER: &str = "507f1f77bcf86cd799439011";

    /// Runs `work` with a clock which stands still and ids which count up.
    fn with_context<T>(work: impl FnOnce(&mut Context<'_>) -> T) -> T {
        let mut count = 0_u8;
        let mut new_id = || {
            count += 1;
            ObjectId::from_bytes([count; 12])
        };
        let mut context = Context {
            now: bson::DateTime::from_millis(1_700_000_000_000),
            started: bson::DateTime::from_millis(1_600_000_000_000),
            new_id: &mut new_id,
        };
        work(&mut context)
    }

    fn hooks() -> std::sync::Arc<Model> {
        model("am_instance_api_hooks").expect("the model of the hooks of table APIs")
    }

    #[test]
    fn a_new_document_is_in_the_order_of_the_schema_with_its_defaults() {
        let given = bson!({
            "active": "yes", "user": USER, "apiId": " GET_ALL ", "collectionName": "customers",
            "databaseName": "inventory", "instanceName": "mongo", "guid": "g1", "unknown": 1,
            "preHooks": [{ "hookCode": " code " }]
        });
        let stored = with_context(|context| create(&hooks(), &given, context)).expect("a valid document");
        let keys: Vec<&str> = stored.keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            [
                "guid",
                "instanceName",
                "databaseName",
                "collectionName",
                "apiId",
                "preHooks",
                "user",
                "active",
                "_id",
                "postHooks",
                "createdAt",
                "updatedAt",
                "__v"
            ]
        );
        assert_eq!(stored.get("apiId"), Some(&bson!("GET_ALL")), "trimmed");
        assert_eq!(stored.get("active"), Some(&bson!(true)), "cast");
        assert_eq!(stored.get("user"), Some(&Bson::ObjectId(ObjectId::parse_str(USER).expect("an id"))));
        assert_eq!(stored.get("__v"), Some(&bson!(0)));
        assert_eq!(stored.get("createdAt"), stored.get("updatedAt"));
        let hook = stored.get_array("preHooks").expect("the hooks")[0].as_document().expect("a hook");
        let hook_keys: Vec<&str> = hook.keys().map(String::as_str).collect();
        assert_eq!(hook_keys, ["hookCode", "isActive", "runOnNativeProcess", "_id"], "defaults, then its own id");
        assert_eq!(hook.get("hookCode"), Some(&bson!("code")));
    }

    #[test]
    fn a_mock_of_a_test_case_keeps_how_many_calls_it_answers() {
        let test_cases = model("am_test_cases").expect("the model of the test cases");
        let given = bson!({
            "guid": "g1", "name": "orders", "testCaseCode": "x", "user": USER,
            "mocks": [{ "method": "SCHEMA_POST_COUNT", "conditionArr": [], "mockReturnType": "error", "mockReturnValue": "down", "times": "2", "other": 1 }]
        });
        let stored = with_context(|context| create(&test_cases, &given, context)).expect("a valid document");
        let mock = stored.get_array("mocks").expect("the mocks")[0].as_document().expect("a mock");
        let keys: Vec<&str> = mock.keys().map(String::as_str).collect();
        assert_eq!(keys, ["method", "conditionArr", "mockReturnType", "mockReturnValue", "times", "_id"]);
        assert_eq!(mock.get("times"), Some(&bson!(2)), "cast to a number");
        assert_eq!(mock.get_str("mockReturnType").ok(), Some("error"));
    }

    #[test]
    fn what_is_missing_is_told_last_path_first() {
        let error = with_context(|context| create(&hooks(), &bson!({ "guid": "g1", "active": "maybe" }), context))
            .expect_err("not valid");
        assert_eq!(
            error.message(),
            "am_instance_api_hooks validation failed: active: Cast to Boolean failed for value \"maybe\" (type string) at \
             path \"active\" because of \"CastError\", user: Path `user` is required., apiId: Path `apiId` is required., \
             collectionName: Path `collectionName` is required., databaseName: Path `databaseName` is required., \
             instanceName: Path `instanceName` is required."
        );
        let Error::Validation(errors) = error else { panic!("a validation error") };
        assert_eq!(
            errors.answer()[1],
            bson!({ "type": "required", "field": "user", "message": "Path `user` is required." })
        );
    }

    #[test]
    fn an_update_keeps_the_order_given_and_the_time_of_creation() {
        let given =
            doc! { "name": "  renamed ", "createdAt": "2020-01-01", "unknown": true, "active": 0, "preHooks": [{}] };
        let sent = with_context(|context| update(&hooks(), &given, context)).expect("an update");
        assert_eq!(
            Bson::Document(sent),
            bson!({
                "$setOnInsert": { "createdAt": bson::DateTime::from_millis(1_700_000_000_000) },
                "$set": {
                    "name": "renamed",
                    "active": false,
                    "preHooks": [{ "isActive": true, "runOnNativeProcess": false, "_id": ObjectId::from_bytes([1; 12]) }],
                    "updatedAt": bson::DateTime::from_millis(1_700_000_000_000)
                }
            })
        );
        let error = with_context(|context| update(&hooks(), &doc! { "name": [1], "active": "x" }, context))
            .expect_err("two values which do not fit");
        assert_eq!(error.name(), "CastError");
        assert!(error.message().contains("at path \"active\""), "the last key is told : {}", error.message());
    }

    #[test]
    fn a_replacement_is_a_new_document_without_an_id() {
        let given = doc! { "guid": "g1", "active": "nonsense", "__v": "4" };
        let replacement = with_context(|context| super::replacement(&hooks(), &given, context));
        let keys: Vec<&str> = replacement.keys().map(String::as_str).collect();
        // The lists of sub documents are filled in late : they come after everything which was set.
        assert_eq!(keys, ["guid", "active", "createdAt", "updatedAt", "__v", "preHooks", "postHooks"]);
        assert_eq!(replacement.get("active"), Some(&bson!(true)), "what does not fit is left out : the default stays");
        assert_eq!(replacement.get("__v"), Some(&bson!(4)));
    }

    #[test]
    fn a_filter_is_cast_for_the_paths_the_schema_knows() {
        let given = doc! { "user": USER, "name": " hook ", "_id": { "$in": [USER] }, "other": " as it is ", "$or": [{ "active": "1" }] };
        let cast = with_context(|context| filter(&hooks(), &given, context)).expect("a filter");
        let id = ObjectId::parse_str(USER).expect("an id");
        assert_eq!(
            Bson::Document(cast),
            bson!({ "user": id, "name": "hook", "_id": { "$in": [id] }, "other": " as it is ", "$or": [{ "active": true }] })
        );
        let refused = with_context(|context| filter(&hooks(), &doc! { "_id": "nope" }, context)).expect_err("no id");
        let Refused::Error(error) = refused else { panic!("an error of mongoose") };
        assert_eq!(
            error.message(),
            "Cast to ObjectId failed for value \"nope\" (type string) at path \"_id\" for model \"am_instance_api_hooks\""
        );
        let refused = with_context(|context| filter(&hooks(), &doc! { "$where": "true" }, context)).expect_err("code");
        assert!(matches!(refused, Refused::NotModelled(_)));
    }

    #[test]
    fn the_json_of_a_user_tells_its_id_twice() {
        let users = model("am_users").expect("the model of the users");
        let id = ObjectId::from_bytes([7; 12]);
        let json = json_of(&users, &doc! { "name": "a", "_id": id, "__v": 0 });
        assert_eq!(Bson::Document(json), bson!({ "name": "a", "_id": id, "__v": 0, "id": id }));
        let json = json_of(&hooks(), &doc! { "name": "a", "_id": id });
        assert_eq!(Bson::Document(json), bson!({ "name": "a", "_id": id }));
    }
}
