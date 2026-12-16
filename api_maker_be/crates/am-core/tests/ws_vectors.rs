//! The keys, the hashes and the messages of web socket events against what the Node.js backend computes
//! (`tests/data/ws/vectors.json`, recorded from the Node.js edition). One case is not as it was recorded : a local
//! client has the key of its client (`…:ws-local-client-sync:<guid>`), an account has several of them now.

#![expect(clippy::expect_used, reason = "a test states what it expects")]

use am_core::ws::keys::{self, CLIENTS, CONDITIONS, Event};
use am_core::ws::notify::{self, Answered, Store};
use bson::{Bson, Document, doc};
use futures_util::future::BoxFuture;

fn vectors() -> Document {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/ws/vectors.json"))
        .expect("the vectors");
    match am_value::json::parse(&text).expect("JSON") {
        Bson::Document(vectors) => vectors,
        _ => panic!("an object"),
    }
}

/// The marks of what JSON can not carry : `{"$oid": …}`, `{"$date": …}`.
fn revive(value: &Bson) -> Bson {
    match value {
        Bson::Document(object) => {
            if let Ok(hex) = object.get_str("$oid") {
                return Bson::ObjectId(bson::oid::ObjectId::parse_str(hex).expect("an id"));
            }
            if let Ok(text) = object.get_str("$date") {
                let date = chrono::DateTime::parse_from_rfc3339(text).expect("a date");
                return Bson::DateTime(bson::DateTime::from_millis(date.timestamp_millis()));
            }
            Bson::Document(object.iter().map(|(key, value)| (key.clone(), revive(value))).collect())
        }
        Bson::Array(items) => Bson::Array(items.iter().map(revive).collect()),
        other => other.clone(),
    }
}

fn text(value: Option<&Bson>) -> String {
    match value {
        Some(Bson::String(text)) => text.clone(),
        _ => String::new(),
    }
}

#[test]
fn conditions_are_sorted_and_hashed_as_the_node_backend_does() {
    let vectors = vectors();
    for case in vectors.get_array("sorted").expect("sorted") {
        let case = case.as_document().expect("a case");
        let input = revive(case.get("input").expect("an input"));
        assert_eq!(keys::js_json(&keys::sorted(&input)), case.get_str("sortedJson").expect("json"), "{case:?}");
        assert_eq!(
            keys::js_json(&keys::without_values(&input)),
            case.get_str("withoutValuesJson").expect("json"),
            "{case:?}"
        );
        let without = keys::without_values(&input);
        let without = if am_value::js::value::is_truthy(&without) { without } else { Bson::Document(Document::new()) };
        assert_eq!(keys::hash(&without), case.get_str("hashWithoutValues").expect("hash"), "{case:?}");
        assert_eq!(keys::hash(&input), case.get_str("hashWithValues").expect("hash"), "{case:?}");
    }
    for case in vectors.get_array("conditions").expect("conditions") {
        let case = case.as_document().expect("a case");
        let criteria = revive(case.get("criteria").expect("criteria"));
        let mut row = revive(case.get("row").expect("row"));
        let filled = keys::condition_of_row(&criteria, &mut row);
        assert_eq!(keys::js_json(&filled), case.get_str("outputJson").expect("json"), "{case:?}");
        assert_eq!(keys::hash(&filled), case.get_str("hash").expect("hash"), "{case:?}");
    }
}

#[test]
fn keys_are_the_ones_of_the_node_backend() {
    let vectors = vectors();
    for case in vectors.get_array("keys").expect("keys") {
        let case = case.as_document().expect("a case");
        let event = Event::of(case.get_document("event").expect("an event"));
        let parts = [
            text(case.get("without")),
            text(case.get("withValues")),
            text(case.get("guid")),
            text(case.get("eventId")),
        ];
        let user = "608ea15e890e0c4d20101a4d";
        assert_eq!(
            keys::key(CLIENTS, user, &event, &parts[0], &parts[1], &parts[2], &parts[3]),
            case.get_str("clients").expect("a key"),
            "{case:?}"
        );
        assert_eq!(
            keys::key(CONDITIONS, user, &event, &parts[0], &parts[1], &parts[2], &parts[3]),
            case.get_str("conditions").expect("a key"),
            "{case:?}"
        );
    }
}

/// Redis as a map : the clients and the shapes in the order they were registered, the publishes noted.
#[derive(Default)]
struct Fake {
    shapes: Vec<(String, String)>,
    clients: Vec<(String, String)>,
    published: parking_lot::Mutex<Vec<(String, String)>>,
}

/// Whether a client is under a prefix of its key : its key is the prefix, its client and its registration.
fn is_under(key: &str, prefix: &str) -> bool {
    key.strip_prefix(prefix).and_then(|rest| rest.strip_prefix(':')).is_some_and(|rest| rest.split(':').count() == 2)
}

impl Store for Fake {
    fn shapes(&self, prefix: &str) -> Vec<(String, String)> {
        self.shapes.iter().filter(|(key, _)| key.starts_with(prefix)).cloned().collect()
    }

    fn clients<'a>(&'a self, prefixes: &'a [String]) -> BoxFuture<'a, Vec<Vec<(String, String)>>> {
        Box::pin(async move {
            prefixes
                .iter()
                .map(|prefix| self.clients.iter().filter(|(key, _)| is_under(key, prefix)).cloned().collect())
                .collect()
        })
    }

    fn publish<'a>(&'a self, messages: Vec<(String, String)>) -> BoxFuture<'a, ()> {
        Box::pin(async move { self.published.lock().extend(messages) })
    }
}

#[tokio::test]
async fn an_api_hit_publishes_what_the_node_backend_publishes() {
    let vectors = vectors();
    let user = "608ea15e890e0c4d20101a4d";
    for case in vectors.get_array("cases").expect("cases") {
        let case = case.as_document().expect("a case");
        let name = case.get_str("name").expect("a name");
        let mut fake = Fake::default();
        for registration in case.get_array("registrations").expect("registrations") {
            let registration = registration.as_document().expect("a registration");
            // What the server keeps of a registration : the events sorted by their keys, then registered.
            let Bson::Document(mut on_event) = keys::sorted(&revive(registration.get("onEvent").expect("an event")))
            else {
                panic!("an object")
            };
            if !on_event.contains_key("condition")
                || !am_value::js::value::is_truthy(on_event.get("condition").expect("a condition"))
            {
                on_event.insert("condition", Document::new());
            }
            if !on_event.contains_key("select")
                || !am_value::js::value::is_truthy(on_event.get("select").expect("a select"))
            {
                on_event.insert("select", Document::new());
            }
            let mut condition = on_event.get_document("condition").expect("a condition").clone();
            if !condition.get("criteria").is_some_and(am_value::js::value::is_truthy) {
                condition.insert("criteria", Document::new());
            }
            on_event.insert("condition", condition.clone());
            let criteria = condition.get("criteria").cloned().unwrap_or(Bson::Null);
            let without = keys::without_values(&criteria);
            let without =
                if am_value::js::value::is_truthy(&without) { without } else { Bson::Document(Document::new()) };
            let (without, with_values) = (keys::hash(&without), keys::hash(&criteria));
            let event = Event::of(&on_event);
            let guid = registration.get_str("guid").expect("a client");
            let event_id = registration.get_str("eventId").expect("an id");
            let key = keys::key(CLIENTS, user, &event, &without, &with_values, guid, event_id);
            let condition_key = keys::key(CONDITIONS, user, &event, &without, "", "", "");
            assert_eq!(key, registration.get_str("key").expect("a key"), "{name}");
            assert_eq!(condition_key, registration.get_str("conditionKey").expect("a key"), "{name}");
            let value = doc! {
                "condition": condition.clone(),
                "select": on_event.get("select").cloned().unwrap_or(Bson::Null),
                "getEventData": on_event.get("getEventData").cloned().unwrap_or(Bson::Boolean(false)),
            };
            fake.clients.push((key, keys::js_json(&Bson::Document(value))));
            fake.shapes.push((condition_key, keys::js_json(&Bson::Document(doc! { "condition": condition }))));
        }
        let hit = case.get_document("hit").expect("a hit");
        let field = |name: &str| text(hit.get(name));
        let kind = match field("apiCategory").as_str() {
            "INSTANCES" => "INSTANCES",
            "CUSTOM_APIS" => "CUSTOM_APIS",
            "SYSTEM_APIS" => "SYSTEM_APIS",
            "WEB_SOCKET_EVENT" => "CUSTOM_WS_EVENTS",
            other => panic!("{other}"),
        };
        let api_name = if kind == "CUSTOM_APIS" { field("apiName") } else { field("apiId") };
        let event = Event {
            kind: kind.to_owned(),
            api_name,
            instance: field("instance"),
            database: field("database"),
            table: field("collection"),
        };
        let envelope = doc! { "success": true, "data": revive(hit.get("data").unwrap_or(&Bson::Undefined)) };
        let kept = field("kept");
        let answered = if hit.contains_key("kept") { Answered::Kept(&kept) } else { Answered::Envelope(&envelope) };
        let listeners = notify::trigger(&fake, user, &event, answered).await;
        let expected: Vec<(String, String)> = case
            .get_array("published")
            .expect("published")
            .iter()
            .map(|item| {
                let item = item.as_document().expect("an item");
                (
                    item.get_str("channel").expect("a channel").to_owned(),
                    item.get_str("message").expect("a message").to_owned(),
                )
            })
            .collect();
        assert_eq!(*fake.published.lock(), expected, "{name}");
        let count = case.get("listeners").and_then(am_value::js::value::as_number).unwrap_or(0.0);
        #[expect(clippy::cast_precision_loss, reason = "a small count")]
        let listeners = listeners as f64;
        assert!((count - listeners).abs() < f64::EPSILON, "{name} : {listeners} clients, Node.js {count}");
    }
}

#[test]
fn query_strings_are_read_as_qs_reads_them() {
    let text =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/ws/qs.json")).expect("the vectors");
    let Ok(Bson::Array(cases)) = am_value::json::parse(&text) else { panic!("a list") };
    let mut different = Vec::new();
    for case in cases {
        let case = case.as_document().expect("a case");
        let query = case.get_str("query").expect("a query");
        let parsed = keys::js_json(&Bson::Document(am_core::ws::qs::parse(query)));
        if parsed != case.get_str("json").expect("JSON") {
            different.push(format!("{query} : {parsed} , qs : {}", case.get_str("json").expect("JSON")));
        }
    }
    assert!(different.is_empty(), "{}", different.join("\n"));
}
