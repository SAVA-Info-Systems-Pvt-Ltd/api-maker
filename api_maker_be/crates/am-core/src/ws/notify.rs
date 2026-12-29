//! The clients of web socket events told that an API was called (`RedisUtils.triggerWSEvent`).
//!
//! An API with an event in WebSocket Events tells the clients which registered for it, once it answered : the
//! shapes of the conditions they wait with are read from what this process keeps of Redis ([`super::Shapes`]), the
//! conditions are filled with the values of each row of the answer, and every client whose condition is one of
//! those is published the rows (all of them, with what it selected) on its own channel, where the process which
//! holds its connection hears it.
//!
//! Redis is asked once for the clients of all the conditions of an answer, and the messages go out together, a
//! few hundred at a time : an event with a hundred thousand clients is a few hundred round trips, not as many as
//! it has clients. The store may write those batches side by side ([`Store::written`] : the telling ends once all
//! of them are written).

use std::collections::hash_map::Entry;

use bson::{Bson, Document};
use futures_util::future::BoxFuture;

use am_value::js::value::{is_empty, to_text};

use super::keys::{self, CLIENTS, CONDITIONS, Event};
use crate::instance::heard::Heard;

/// The most messages handed to the store at once, and the most bytes of them : what is told to the clients of a
/// long answer is never all in memory.
pub(crate) const MOST_AT_ONCE: usize = 256;
#[allow(missing_docs, reason = "see MOST_AT_ONCE")]
const MOST_BYTES_AT_ONCE: usize = 1024 * 1024;

/// What the clients are found in and told on : Redis, and what this process keeps of it.
pub trait Store: Send + Sync {
    /// The shapes of the conditions under a prefix of their keys, as `(key, value)` (`cacheDBWS.keysPattern`).
    fn shapes(&self, prefix: &str) -> Vec<(String, String)>;
    /// The clients which wait under prefixes of their keys (the key of a client without its client and its
    /// registration), for each prefix in its order : the key of each client and what it registered. A client is
    /// under a prefix when its key is the prefix, `:`, its client and its registration : the clients of a
    /// condition whose hash only begins the same are not.
    fn clients<'a>(&'a self, prefixes: &'a [String]) -> BoxFuture<'a, Vec<Vec<(String, String)>>>;
    /// What the client which registered this is told of the rows of the answer ([`crate::instance::heard`]) : all of them, for the
    /// event of anything but an API of a table.
    fn heard<'a>(&'a self, _registered: &'a Document, _rows: &'a [Bson]) -> BoxFuture<'a, Heard> {
        Box::pin(async { Heard::All })
    }
    /// Publishes messages on channels, in their order : `(channel, message)`. It may give them to another task and
    /// return before they are written ([`Store::written`]).
    fn publish<'a>(&'a self, messages: Vec<(String, String)>) -> BoxFuture<'a, ()>;
    /// Waits until every message published was written : a telling ends after its clients were told.
    fn written<'a>(&'a self) -> BoxFuture<'a, ()> {
        Box::pin(async {})
    }
}

/// The answer of the API, as the clients are told of it.
#[derive(Debug, Clone)]
pub enum Answered<'a> {
    /// The envelope of the answer : its `data` are the rows.
    Envelope(&'a Document),
    /// An answer which was kept, as its text.
    Kept(&'a str),
}

/// Tells the clients of an event that its API was called. Gives how many clients were found.
pub async fn trigger(store: &dyn Store, user: &str, event: &Event, answered: Answered<'_>) -> usize {
    // Every key which begins as the key of the event, as the Node.js backend looks them up.
    let condition_prefix = keys::key(CONDITIONS, user, event, "", "", "", "");
    let shapes: Vec<String> = store.shapes(&condition_prefix).into_iter().map(|(_, value)| value).collect();

    let mut rows: Option<(Vec<Bson>, bool)> = None;
    // The keys of the clients of the conditions filled with the values of each row, in the order they were met.
    let mut prefixes: Vec<String> = Vec::new();
    // The hashes of the conditions found : every row of a long answer is looked up once.
    let mut known_conditions: crate::FastSet<String> = crate::FastSet::default();
    for shape in &shapes {
        let Ok(Bson::Document(registered)) = am_value::json::parse(shape) else { continue };
        let condition = registered.get_document("condition").ok();
        let kind = condition
            .and_then(|condition| condition.get("conditionType"))
            .filter(|kind| am_value::js::value::is_truthy(kind))
            .map(to_text);
        if kind.as_deref().is_some_and(|kind| kind != "RESPONSE") {
            continue;
        }
        let (objects, is_list) = rows.get_or_insert_with(|| rows_of(&answered));
        let criteria = condition.and_then(|condition| condition.get("criteria")).cloned().unwrap_or(Bson::Undefined);
        // A client without a condition is told of an empty list too.
        if is_empty(&criteria) && *is_list && objects.is_empty() {
            objects.push(Bson::Document(Document::new()));
        }
        for row in objects.iter_mut() {
            let filled = keys::condition_of_row(&criteria, row);
            let with_data = keys::hash(&filled);
            if known_conditions.contains(&with_data) {
                continue;
            }
            let without = keys::hash(&keys::without_values(&filled));
            prefixes.push(keys::key(CLIENTS, user, event, &without, &with_data, "", ""));
            known_conditions.insert(with_data);
        }
    }

    if prefixes.is_empty() {
        return 0;
    }
    let mut listeners = 0;
    // What waits to be published, and how many bytes it is.
    let mut waiting: Vec<(String, String)> = Vec::new();
    let mut waiting_bytes = 0;
    // What the clients which registered the same way are told after the id of their registration : the rows are
    // picked and written once for all of them, however many they are. `None` for clients which are not told.
    let mut told: crate::FastMap<String, Option<String>> = crate::FastMap::default();
    for found in store.clients(&prefixes).await {
        listeners += found.len();
        for (key, value) in found {
            let after_id = match told.entry(value) {
                Entry::Occupied(known) => known.into_mut(),
                Entry::Vacant(new) => {
                    let (objects, is_list) = rows.get_or_insert_with(|| rows_of(&answered));
                    let registered = registered_as(new.key());
                    let after_id = match store.heard(&registered, objects).await {
                        Heard::All => after_event_id(&registered, objects, *is_list),
                        Heard::Rows(mut rows) => is_met(&registered, &mut rows)
                            .then(|| after_event_id(&registered, &rows, *is_list))
                            .flatten(),
                        Heard::Happened => {
                            is_met(&registered, &mut []).then(|| after_event_id(&registered, &[], false)).flatten()
                        }
                        Heard::Nothing => None,
                    };
                    new.insert(after_id)
                }
            };
            let Some(after_id) = after_id.as_deref() else { continue };
            // The registration is the last part of the key.
            let event_id =
                am_value::json::to_string(&Bson::String(key.rsplit(':').next().unwrap_or_default().to_owned()));
            let message = notification(&event_id, after_id);
            waiting_bytes += message.len();
            waiting.push((key, message));
            if waiting.len() >= MOST_AT_ONCE || waiting_bytes >= MOST_BYTES_AT_ONCE {
                store.publish(std::mem::take(&mut waiting)).await;
                waiting_bytes = 0;
            }
        }
    }
    if !waiting.is_empty() {
        store.publish(waiting).await;
    }
    store.written().await;
    listeners
}

/// The message a client is told : the id of its registration (as JSON), then what follows it.
fn notification(event_id: &str, after_id: &str) -> String {
    const START: &str = r#"{"type":"NOTIFICATION","response":{"eventId":"#;
    let mut message = String::with_capacity(START.len() + event_id.len() + after_id.len());
    message.push_str(START);
    message.push_str(event_id);
    message.push_str(after_id);
    message
}

/// What a client which registered with `value` is told after the id of its registration : nothing more, or the
/// rows (all of them, or the one of an answer which is no list) with what it selected. `None` for a client whose
/// condition is of another kind than `RESPONSE` : it is not told.
fn after_event_id(registered: &Document, objects: &[Bson], is_list: bool) -> Option<String> {
    let kind = registered
        .get_document("condition")
        .ok()
        .and_then(|condition| condition.get("conditionType"))
        .filter(|kind| am_value::js::value::is_truthy(kind))
        .map(to_text);
    if kind.as_deref().is_some_and(|kind| kind != "RESPONSE") {
        return None;
    }
    if registered.get("getEventData").is_some_and(am_value::js::value::is_truthy) {
        let selected = selected(objects, registered.get("select"));
        let data = if is_list { Bson::Array(selected) } else { selected.into_iter().next().unwrap_or(Bson::Undefined) };
        if !matches!(data, Bson::Undefined) {
            return Some(format!(r#","eventData":{}}}}}"#, keys::js_json(&data)));
        }
    }
    Some("}}".to_owned())
}

/// What a client registered, as it is kept.
fn registered_as(value: &str) -> Document {
    match am_value::json::parse(value) {
        Ok(Bson::Document(registered)) => registered,
        _ => Document::new(),
    }
}

/// Whether one of the rows a client is told of meets the condition it waits with. The client was found by the rows of the
/// answer : one it is not told of may have met it, and then nothing of the answer is for this client.
fn is_met(registered: &Document, rows: &mut [Bson]) -> bool {
    let criteria = registered.get_document("condition").ok().and_then(|condition| condition.get("criteria"));
    let Some(criteria) = criteria.filter(|criteria| !is_empty(criteria)) else { return true };
    let wanted = keys::hash(criteria);
    rows.iter_mut().any(|row| keys::hash(&keys::condition_of_row(criteria, row)) == wanted)
}

/// The rows of an answer, and whether it is a list of them (`getResponseObjectsIfNotAvailable`).
fn rows_of(answered: &Answered<'_>) -> (Vec<Bson>, bool) {
    let data = match answered {
        Answered::Envelope(envelope) => envelope.get("data").cloned().unwrap_or(Bson::Undefined),
        Answered::Kept(text) => match am_value::json::parse(text) {
            Ok(Bson::Document(parsed)) => match parsed.get("data") {
                Some(data) if am_value::js::value::is_truthy(data) => data.clone(),
                _ => return (Vec::new(), matches!(parsed.get("data"), Some(Bson::Array(_)))),
            },
            _ => return (Vec::new(), false),
        },
    };
    match data {
        Bson::Undefined => (Vec::new(), false),
        Bson::Array(items) => (items, true),
        other => (vec![other], false),
    }
}

/// The rows with what a client selected (`select` : an object of fields, or a text `name,-_id`) : the fields of
/// value `0` left out when the first field is `-1`, else the fields not `0` picked.
fn selected(rows: &[Bson], select: Option<&Bson>) -> Vec<Bson> {
    let fields: Vec<(String, Bson)> = match select {
        Some(Bson::String(text)) => select_of_text(text),
        Some(Bson::Document(object)) => am_value::js::object::in_js_order(object.clone()).into_iter().collect(),
        _ => Vec::new(),
    };
    if fields.is_empty() {
        return rows.to_vec();
    }
    let number = |value: &Bson| am_value::js::value::as_number(value);
    let excluding = fields.first().and_then(|(_, value)| number(value)) == Some(-1.0);
    rows.iter()
        .map(|row| {
            if excluding {
                let left_out: Vec<&str> = fields
                    .iter()
                    .filter(|(_, value)| number(value) == Some(0.0))
                    .map(|(key, _)| key.as_str())
                    .collect();
                omitted(row, &left_out)
            } else {
                let picked: Vec<&str> = fields
                    .iter()
                    .filter(|(_, value)| number(value) != Some(0.0))
                    .map(|(key, _)| key.as_str())
                    .collect();
                pick(row, &picked)
            }
        })
        .collect()
}

/// `makeSelectObjFromString` : `name,-_id` is `{ name: 1, _id: 0 }` (`/^ *-/` leaves a field out), its keys in the
/// order JavaScript lists them.
fn select_of_text(text: &str) -> Vec<(String, Bson)> {
    let mut fields = Document::new();
    for field in am_value::js::value::trim(text).split(',') {
        let spaced = field.trim_start_matches(' ');
        let excluded = spaced.starts_with('-');
        let name = if excluded { spaced[1..].trim_start_matches(' ') } else { field };
        fields.insert(am_value::js::value::trim(name), Bson::Int32(i32::from(!excluded)));
    }
    am_value::js::object::in_js_order(fields).into_iter().collect()
}

/// lodash `_.pick(row, paths)` : the values of the paths, in their order, nested as the paths are.
fn pick(row: &Bson, paths: &[&str]) -> Bson {
    let mut out = Document::new();
    let Bson::Document(source) = row else { return Bson::Document(out) };
    for path in paths {
        let parts: Vec<&str> = path.split('.').collect();
        let Some(value) = value_at(source, &parts) else { continue };
        set_at(&mut out, &parts, value.clone());
    }
    Bson::Document(out)
}

/// lodash `_.omit(row, paths)` : the row without the paths.
fn omitted(row: &Bson, paths: &[&str]) -> Bson {
    let Bson::Document(source) = row else { return Bson::Document(Document::new()) };
    let mut out = source.clone();
    for path in paths {
        let parts: Vec<&str> = path.split('.').collect();
        remove_at(&mut out, &parts);
    }
    Bson::Document(out)
}

fn value_at<'a>(object: &'a Document, parts: &[&str]) -> Option<&'a Bson> {
    let (first, rest) = parts.split_first()?;
    let value = object.get(*first)?;
    if rest.is_empty() {
        return Some(value);
    }
    match value {
        Bson::Document(inner) => value_at(inner, rest),
        _ => None,
    }
}

fn set_at(object: &mut Document, parts: &[&str], value: Bson) {
    let Some((first, rest)) = parts.split_first() else { return };
    if rest.is_empty() {
        object.insert(*first, value);
        return;
    }
    if !matches!(object.get(*first), Some(Bson::Document(_))) {
        object.insert(*first, Document::new());
    }
    if let Some(Bson::Document(inner)) = object.get_mut(*first) {
        set_at(inner, rest, value);
    }
}

fn remove_at(object: &mut Document, parts: &[&str]) {
    let Some((first, rest)) = parts.split_first() else { return };
    if rest.is_empty() {
        object.remove(*first);
        return;
    }
    if let Some(Bson::Document(inner)) = object.get_mut(*first) {
        remove_at(inner, rest);
    }
}

#[cfg(test)]
mod tests {
    use bson::doc;
    use parking_lot::Mutex;

    use super::*;

    /// [`super::after_event_id`] of what a client registered, as its text.
    fn after_event_id(value: &str, objects: &[Bson], is_list: bool) -> Option<String> {
        super::after_event_id(&registered_as(value), objects, is_list)
    }

    const USER: &str = "608ea15e890e0c4d20101a4d";

    /// Redis as lists : the clients and the shapes in the order they registered, what was asked and published noted.
    #[derive(Default)]
    struct Fake {
        shapes: Vec<(String, String)>,
        clients: Vec<(String, String)>,
        asked: Mutex<Vec<Vec<String>>>,
        published: Mutex<Vec<Vec<(String, String)>>>,
        /// What the clients of an API user are told of an answer : all of it when nothing is said.
        hears: Vec<(&'static str, Heard)>,
    }

    impl Fake {
        /// A client registers, as the server keeps a registration : its key, and the shape of its condition.
        fn register(&mut self, guid: &str, event_id: &str, mut on_event: Document) -> String {
            on_event.insert("eventId", event_id);
            if !on_event.contains_key("condition") {
                on_event.insert("condition", doc! { "criteria": {} });
            }
            let entry = super::super::server::entry_of(USER, guid, &on_event).expect("an event with a key");
            self.clients.push((entry.key.clone(), entry.value));
            // The shape of the last client which registered with it is the one which is kept.
            let (key, shape) = entry.shape.expect("a shape");
            match self.shapes.iter_mut().find(|(known, _)| *known == key) {
                Some(kept) => kept.1 = shape,
                None => self.shapes.push((key, shape)),
            }
            entry.key
        }

        fn published(&self) -> Vec<(String, String)> {
            self.published.lock().iter().flatten().cloned().collect()
        }
    }

    impl Store for Fake {
        fn shapes(&self, prefix: &str) -> Vec<(String, String)> {
            self.shapes.iter().filter(|(key, _)| key.starts_with(prefix)).cloned().collect()
        }

        fn clients<'a>(&'a self, prefixes: &'a [String]) -> BoxFuture<'a, Vec<Vec<(String, String)>>> {
            self.asked.lock().push(prefixes.to_vec());
            let under = |key: &str, prefix: &str| {
                key.strip_prefix(prefix)
                    .and_then(|rest| rest.strip_prefix(':'))
                    .is_some_and(|rest| rest.split(':').count() == 2)
            };
            Box::pin(async move {
                prefixes
                    .iter()
                    .map(|prefix| self.clients.iter().filter(|(key, _)| under(key, prefix)).cloned().collect())
                    .collect()
            })
        }

        fn heard<'a>(&'a self, registered: &'a Document, _rows: &'a [Bson]) -> BoxFuture<'a, Heard> {
            let name = registered.get_document(keys::WHO).and_then(|who| who.get_str("apiUser")).unwrap_or_default();
            let heard = self.hears.iter().find(|(known, _)| *known == name).map(|(_, heard)| heard.clone());
            Box::pin(async move { heard.unwrap_or(Heard::All) })
        }

        fn publish<'a>(&'a self, messages: Vec<(String, String)>) -> BoxFuture<'a, ()> {
            Box::pin(async move { self.published.lock().push(messages) })
        }
    }

    fn orders() -> Event {
        Event { kind: "CUSTOM_WS_EVENTS".to_owned(), api_name: "orders".to_owned(), ..Event::default() }
    }

    fn on_orders(more: Document) -> Document {
        let mut on_event = doc! { "eventType": "CUSTOM_WS_EVENTS", "apiName": "orders" };
        on_event.extend(more);
        on_event
    }

    async fn told(fake: &Fake, event: &Event, data: Bson) -> usize {
        trigger(fake, USER, event, Answered::Envelope(&doc! { "success": true, "data": data })).await
    }

    #[tokio::test]
    async fn an_event_nobody_registered_for_asks_redis_nothing() {
        let fake = Fake::default();
        assert_eq!(told(&fake, &orders(), Bson::Document(doc! { "a": 1 })).await, 0);
        assert!(fake.asked.lock().is_empty(), "no client is looked for without a shape");
        assert!(fake.published().is_empty());
    }

    #[tokio::test]
    async fn a_client_without_a_condition_is_told_of_every_answer() {
        let mut fake = Fake::default();
        let key = fake.register("g1", "e1", on_orders(doc! { "getEventData": true }));
        let quiet = fake.register("g2", "e2", on_orders(doc! {}));
        assert_eq!(told(&fake, &orders(), Bson::Document(doc! { "b": 2, "a": 1 })).await, 2);
        assert_eq!(
            fake.published(),
            [
                (
                    key.clone(),
                    r#"{"type":"NOTIFICATION","response":{"eventId":"e1","eventData":{"b":2,"a":1}}}"#.to_owned()
                ),
                // Who did not ask for the data is told that it happened.
                (quiet.clone(), r#"{"type":"NOTIFICATION","response":{"eventId":"e2"}}"#.to_owned()),
            ]
        );
        // One question for the clients, and what is told is the same as a value written whole.
        assert_eq!(fake.asked.lock().len(), 1);
        let whole = keys::js_json(&Bson::Document(
            doc! { "type": "NOTIFICATION", "response": { "eventId": "e1", "eventData": { "b": 2, "a": 1 } } },
        ));
        assert_eq!(fake.published()[0].1, whole);
    }

    #[tokio::test]
    async fn a_condition_picks_the_clients_whose_values_the_rows_have() {
        let mut fake = Fake::default();
        let of_42 = fake.register("g1", "e1", on_orders(doc! { "condition": { "conditionType": "RESPONSE", "criteria": { "recipientId": "42" } }, "getEventData": true }));
        let of_7 = fake.register(
            "g2",
            "e2",
            on_orders(doc! { "condition": { "criteria": { "recipientId": "7" } }, "getEventData": true }),
        );
        // One row : the client of its value, and nobody else.
        assert_eq!(told(&fake, &orders(), Bson::Document(doc! { "recipientId": "42", "total": 9 })).await, 1);
        assert_eq!(
            fake.published(),
            [(
                of_42.clone(),
                r#"{"type":"NOTIFICATION","response":{"eventId":"e1","eventData":{"recipientId":"42","total":9}}}"#
                    .to_owned()
            )]
        );
        // A value nobody waits for : nobody.
        fake.published.lock().clear();
        assert_eq!(told(&fake, &orders(), Bson::Document(doc! { "recipientId": "1" })).await, 0);
        assert!(fake.published().is_empty());
        // A row without the field of the condition : nobody.
        assert_eq!(told(&fake, &orders(), Bson::Document(doc! { "other": "42" })).await, 0);
        // A list : every client whose value is in it gets the list, in the order of the rows.
        let rows = Bson::Array(vec![
            Bson::Document(doc! { "recipientId": "7" }),
            Bson::Document(doc! { "recipientId": "42" }),
        ]);
        assert_eq!(told(&fake, &orders(), rows).await, 2);
        let list = r#"[{"recipientId":"7"},{"recipientId":"42"}]"#;
        assert_eq!(
            fake.published(),
            [
                (of_7, format!(r#"{{"type":"NOTIFICATION","response":{{"eventId":"e2","eventData":{list}}}}}"#)),
                (of_42, format!(r#"{{"type":"NOTIFICATION","response":{{"eventId":"e1","eventData":{list}}}}}"#)),
            ]
        );
    }

    #[tokio::test]
    async fn a_client_gets_the_fields_it_selected() {
        let mut fake = Fake::default();
        fake.register("g1", "e1", on_orders(doc! { "getEventData": true, "select": { "total": 1 } }));
        fake.register("g2", "e2", on_orders(doc! { "getEventData": true, "select": "name,-_id" }));
        fake.register("g3", "e3", on_orders(doc! { "getEventData": false, "select": { "total": 1 } }));
        let rows = Bson::Array(vec![
            Bson::Document(doc! { "_id": 1, "name": "A", "total": 5 }),
            Bson::Document(doc! { "_id": 2, "name": "B", "total": 6 }),
        ]);
        assert_eq!(told(&fake, &orders(), rows).await, 3);
        let messages: Vec<String> = fake.published().into_iter().map(|(_, message)| message).collect();
        assert_eq!(
            messages,
            [
                r#"{"type":"NOTIFICATION","response":{"eventId":"e1","eventData":[{"total":5},{"total":6}]}}"#,
                r#"{"type":"NOTIFICATION","response":{"eventId":"e2","eventData":[{"name":"A"},{"name":"B"}]}}"#,
                r#"{"type":"NOTIFICATION","response":{"eventId":"e3"}}"#,
            ]
        );
    }

    #[tokio::test]
    async fn an_empty_list_is_told_to_the_clients_without_a_condition() {
        let mut fake = Fake::default();
        let all = fake.register("g1", "e1", on_orders(doc! { "getEventData": true }));
        fake.register(
            "g2",
            "e2",
            on_orders(doc! { "condition": { "criteria": { "status": "paid" } }, "getEventData": true }),
        );
        assert_eq!(told(&fake, &orders(), Bson::Array(Vec::new())).await, 1);
        assert_eq!(
            fake.published(),
            [(all, r#"{"type":"NOTIFICATION","response":{"eventId":"e1","eventData":[{}]}}"#.to_owned())]
        );
    }

    #[tokio::test]
    async fn a_kept_answer_is_told_as_the_rows_it_holds() {
        let mut fake = Fake::default();
        let key = fake.register("g1", "e1", on_orders(doc! { "getEventData": true }));
        let kept = r#"{"success":true,"statusCode":200,"data":[{"a":1}]}"#;
        assert_eq!(trigger(&fake, USER, &orders(), Answered::Kept(kept)).await, 1);
        assert_eq!(
            fake.published(),
            [(key, r#"{"type":"NOTIFICATION","response":{"eventId":"e1","eventData":[{"a":1}]}}"#.to_owned())]
        );
    }

    #[tokio::test]
    async fn a_condition_of_another_kind_is_not_looked_at() {
        let mut fake = Fake::default();
        fake.register(
            "g1",
            "e1",
            on_orders(doc! { "condition": { "conditionType": "REQUEST", "criteria": {} }, "getEventData": true }),
        );
        assert_eq!(told(&fake, &orders(), Bson::Document(doc! { "a": 1 })).await, 0);
        assert!(fake.published().is_empty());
        // Among clients of the same shape, the one of another kind is found and not told.
        let told_one = fake.register("g2", "e2", on_orders(doc! { "getEventData": true }));
        assert_eq!(told(&fake, &orders(), Bson::Document(doc! { "a": 1 })).await, 2, "both are found");
        assert_eq!(
            fake.published(),
            [(told_one, r#"{"type":"NOTIFICATION","response":{"eventId":"e2","eventData":{"a":1}}}"#.to_owned())]
        );
    }

    #[tokio::test]
    async fn the_clients_of_another_event_are_not_told() {
        let mut fake = Fake::default();
        let longer = Event { api_name: "orders-archive".to_owned(), ..orders() };
        fake.register(
            "g1",
            "e1",
            doc! { "eventType": "CUSTOM_WS_EVENTS", "apiName": "orders-archive", "getEventData": true },
        );
        // The shape of the longer name begins like the one which is asked for : its clients do not.
        assert_eq!(told(&fake, &orders(), Bson::Document(doc! { "a": 1 })).await, 0);
        assert!(fake.published().is_empty());
        assert_eq!(told(&fake, &longer, Bson::Document(doc! { "a": 1 })).await, 1);
        // Another kind of event with the same name is another event.
        let custom_api = Event { kind: "CUSTOM_APIS".to_owned(), ..longer };
        assert_eq!(told(&fake, &custom_api, Bson::Document(doc! { "a": 1 })).await, 0);
    }

    #[tokio::test]
    async fn a_client_is_told_what_its_own_call_would_be_answered() {
        let on = |name: &str, more: Document| {
            let mut on_event = doc! {
                "eventType": "INSTANCES", "instance": "pg", "database": "shop", "collection": "orders", "apiName": "SCHEMA_GET_ALL",
                "getEventData": true, keys::WHO: { "apiUser": name },
            };
            on_event.extend(more);
            on_event
        };
        let row = |id: i32, status: &str| Bson::from(doc! { "id": id, "status": status });
        let hears = vec![
            ("two", Heard::Rows(vec![row(2, "paid")])),
            ("happened", Heard::Happened),
            ("nothing", Heard::Nothing),
        ];
        let mut fake = Fake { hears, ..Fake::default() };
        let paid = || doc! { "condition": { "criteria": { "status": "paid" } } };
        let open = || doc! { "condition": { "criteria": { "status": "open" } } };
        for (id, name, more) in [
            ("e1", "everything", doc! {}),
            ("e2", "two", doc! {}),
            ("e3", "two", doc! { "getEventData": false }),
            ("e4", "two", doc! { "select": { "id": 1 } }),
            ("e5", "happened", doc! {}),
            ("e6", "nothing", doc! {}),
            // The row which meets the condition is one of its own, or one it is not told of.
            ("e7", "two", paid()),
            ("e8", "two", open()),
            ("e9", "happened", open()),
            ("e10", "everything", open()),
        ] {
            fake.register(&format!("g{id}"), id, on(name, more));
        }
        let event = Event {
            kind: "INSTANCES".to_owned(),
            api_name: "SCHEMA_GET_ALL".to_owned(),
            instance: "pg".to_owned(),
            database: "shop".to_owned(),
            table: "orders".to_owned(),
        };
        let all = Bson::Array(vec![row(1, "open"), row(2, "paid")]);
        told(&fake, &event, all.clone()).await;
        let mut heard: Vec<(String, Option<Bson>)> = fake
            .published()
            .iter()
            .map(|(_, message)| {
                let message = am_value::json::parse(message).expect("JSON");
                let response = message.as_document().and_then(|message| message.get_document("response").ok());
                let response = response.expect("a response");
                (response.get_str("eventId").expect("an id").to_owned(), response.get("eventData").cloned())
            })
            .collect();
        heard.sort_by_key(|(id, _)| id.trim_start_matches('e').parse::<u8>().expect("a number"));
        let own = Bson::Array(vec![row(2, "paid")]);
        let wanted = [
            ("e1", Some(all.clone())),
            ("e2", Some(own.clone())),
            ("e3", None),
            ("e4", Some(Bson::Array(vec![Bson::from(doc! { "id": 2 })]))),
            ("e5", None),
            ("e7", Some(own)),
            ("e10", Some(all)),
        ];
        assert_eq!(heard, wanted.map(|(id, data)| (id.to_owned(), data)));
    }

    #[tokio::test]
    async fn the_clients_are_asked_for_by_the_exact_keys_of_their_conditions() {
        let mut fake = Fake::default();
        fake.register("g1", "e1", on_orders(doc! { "condition": { "criteria": { "status": "paid" } } }));
        told(
            &fake,
            &orders(),
            Bson::Array(vec![
                Bson::Document(doc! { "status": "paid" }),
                Bson::Document(doc! { "status": "open" }),
                Bson::Document(doc! { "status": "paid" }),
            ]),
        )
        .await;
        let asked = fake.asked.lock().clone();
        // The two values of the rows, each once, in the order they were met.
        let prefix_of = |status: &str| {
            let filled = Bson::Document(doc! { "status": status });
            keys::key(
                CLIENTS,
                USER,
                &orders(),
                &keys::hash(&keys::without_values(&filled)),
                &keys::hash(&filled),
                "",
                "",
            )
        };
        assert_eq!(asked, [vec![prefix_of("paid"), prefix_of("open")]]);
    }

    #[tokio::test]
    async fn many_clients_are_told_a_few_hundred_at_a_time() {
        let mut fake = Fake::default();
        for at in 0..600 {
            fake.register(&format!("g{at}"), &format!("e{at}"), on_orders(doc! { "getEventData": at % 2 == 0 }));
        }
        assert_eq!(told(&fake, &orders(), Bson::Document(doc! { "a": 1 })).await, 600);
        let sizes: Vec<usize> = fake.published.lock().iter().map(Vec::len).collect();
        assert_eq!(sizes, [MOST_AT_ONCE, MOST_AT_ONCE, 600 - 2 * MOST_AT_ONCE]);
        // Each of them once, in the order they registered, with its own registration.
        let published = fake.published();
        assert_eq!(published.len(), 600);
        for (at, (channel, message)) in published.iter().enumerate() {
            assert!(channel.ends_with(&format!(":g{at}:e{at}")), "{channel}");
            let data = if at % 2 == 0 { r#","eventData":{"a":1}"# } else { "" };
            assert_eq!(*message, format!(r#"{{"type":"NOTIFICATION","response":{{"eventId":"e{at}"{data}}}}}"#));
        }
    }

    #[tokio::test]
    async fn long_messages_are_handed_over_before_they_add_up() {
        let mut fake = Fake::default();
        for at in 0..10 {
            fake.register(&format!("g{at}"), &format!("e{at}"), on_orders(doc! { "getEventData": true }));
        }
        let long = "x".repeat(300 * 1024);
        assert_eq!(told(&fake, &orders(), Bson::Document(doc! { "text": long })).await, 10);
        let batches = fake.published.lock().clone();
        assert!(batches.len() >= 3, "{} batches", batches.len());
        for batch in &batches {
            let bytes: usize = batch.iter().map(|(_, message)| message.len()).sum();
            assert!(bytes < MOST_BYTES_AT_ONCE + 400 * 1024, "{bytes} bytes at once");
        }
        assert_eq!(batches.iter().map(Vec::len).sum::<usize>(), 10);
    }

    #[test]
    fn the_rows_of_an_answer() {
        let rows = |data: Bson| rows_of(&Answered::Envelope(&doc! { "data": data }));
        assert_eq!(
            rows(Bson::Array(vec![Bson::Int32(1), Bson::Int32(2)])),
            (vec![Bson::Int32(1), Bson::Int32(2)], true)
        );
        assert_eq!(rows(Bson::Array(Vec::new())), (Vec::new(), true));
        assert_eq!(rows(Bson::Document(doc! { "a": 1 })), (vec![Bson::Document(doc! { "a": 1 })], false));
        assert_eq!(rows(Bson::Null), (vec![Bson::Null], false));
        assert_eq!(rows(Bson::Undefined), (Vec::new(), false));
        assert_eq!(rows_of(&Answered::Envelope(&Document::new())), (Vec::new(), false));
        // An answer which was kept is read again.
        assert_eq!(rows_of(&Answered::Kept(r#"{"data":[{"a":1}]}"#)), (vec![Bson::Document(doc! { "a": 1 })], true));
        assert_eq!(rows_of(&Answered::Kept(r#"{"data":{"a":1}}"#)), (vec![Bson::Document(doc! { "a": 1 })], false));
        // Data JavaScript takes for false is no row ; an empty list is still a list.
        assert_eq!(rows_of(&Answered::Kept(r#"{"data":0}"#)), (Vec::new(), false));
        assert_eq!(rows_of(&Answered::Kept(r#"{"data":null}"#)), (Vec::new(), false));
        assert_eq!(rows_of(&Answered::Kept(r#"{"success":true}"#)), (Vec::new(), false));
        assert_eq!(rows_of(&Answered::Kept(r#"{"data":[]}"#)), (Vec::new(), true));
        // What is no object has no rows.
        assert_eq!(rows_of(&Answered::Kept("<xml/>")), (Vec::new(), false));
        assert_eq!(rows_of(&Answered::Kept("[1,2]")), (Vec::new(), false));
    }

    #[test]
    fn what_a_client_is_told_after_its_registration() {
        let rows = vec![Bson::Document(doc! { "a": 1, "b": 2 })];
        assert_eq!(
            after_event_id(r#"{"condition":{},"select":{},"getEventData":false}"#, &rows, false).as_deref(),
            Some("}}")
        );
        assert_eq!(
            after_event_id(r#"{"condition":{},"select":{},"getEventData":true}"#, &rows, false).as_deref(),
            Some(r#","eventData":{"a":1,"b":2}}}"#)
        );
        assert_eq!(
            after_event_id(r#"{"condition":{},"select":{"b":1},"getEventData":true}"#, &rows, true).as_deref(),
            Some(r#","eventData":[{"b":2}]}}"#)
        );
        // No row of an answer which is no list : nothing to send.
        assert_eq!(after_event_id(r#"{"getEventData":true}"#, &[], false).as_deref(), Some("}}"));
        assert_eq!(after_event_id(r#"{"getEventData":true}"#, &[], true).as_deref(), Some(r#","eventData":[]}}"#));
        // A registration which can not be read is one without wishes.
        assert_eq!(after_event_id("no json", &rows, false).as_deref(), Some("}}"));
        assert_eq!(after_event_id("[1]", &rows, false).as_deref(), Some("}}"));
        // Another kind of condition : not told.
        assert_eq!(
            after_event_id(r#"{"condition":{"conditionType":"REQUEST"},"getEventData":true}"#, &rows, false),
            None
        );
        assert_eq!(
            after_event_id(r#"{"condition":{"conditionType":"RESPONSE"},"getEventData":false}"#, &rows, false)
                .as_deref(),
            Some("}}")
        );
        assert_eq!(
            after_event_id(r#"{"condition":{"conditionType":""},"getEventData":false}"#, &rows, false).as_deref(),
            Some("}}")
        );
    }

    #[test]
    fn a_select_picks_or_leaves_out() {
        let row = Bson::Document(doc! { "_id": 1, "name": "A", "status": "paid", "x": 9 });
        let excluding = doc! { "name": -1, "status": 0, "x": 0 };
        assert_eq!(
            selected(std::slice::from_ref(&row), Some(&Bson::Document(excluding))),
            vec![Bson::Document(doc! { "_id": 1, "name": "A" })]
        );
        let text = Bson::String("name,-_id".to_owned());
        assert_eq!(selected(std::slice::from_ref(&row), Some(&text)), vec![Bson::Document(doc! { "name": "A" })]);
        let nested = Bson::Document(doc! { "a": { "b": 1, "c": 2 }, "d": 3 });
        let path = Bson::Document(doc! { "a.b": 1 });
        assert_eq!(
            selected(std::slice::from_ref(&nested), Some(&path)),
            vec![Bson::Document(doc! { "a": { "b": 1 } })]
        );
    }

    #[test]
    fn no_select_is_every_field() {
        let rows = vec![Bson::Document(doc! { "a": 1 }), Bson::Int32(5)];
        for nothing in [
            None,
            Some(Bson::Document(Document::new())),
            Some(Bson::Null),
            Some(Bson::Int32(1)),
            Some(Bson::Array(Vec::new())),
        ] {
            assert_eq!(selected(&rows, nothing.as_ref()), rows, "{nothing:?}");
        }
        // A field picked with `0` only is left out of what is picked : nothing is.
        assert_eq!(
            selected(&rows, Some(&Bson::Document(doc! { "a": 0 }))),
            vec![Bson::Document(Document::new()), Bson::Document(Document::new())]
        );
        // What is no object has no fields.
        assert_eq!(
            selected(&[Bson::Int32(5)], Some(&Bson::Document(doc! { "a": -1, "b": 0 }))),
            vec![Bson::Document(Document::new())]
        );
    }

    #[test]
    fn a_select_written_as_a_text() {
        let fields = |text: &str| {
            select_of_text(text)
                .into_iter()
                .map(|(name, value)| (name, value.as_i32().unwrap_or(-9)))
                .collect::<Vec<_>>()
        };
        assert_eq!(fields("name,-_id"), [("name".to_owned(), 1), ("_id".to_owned(), 0)]);
        assert_eq!(fields(" name , - _id "), [("name".to_owned(), 1), ("_id".to_owned(), 0)]);
        // The names which are positions come first, as JavaScript lists the keys of an object.
        assert_eq!(fields("b,2,a"), [("2".to_owned(), 1), ("b".to_owned(), 1), ("a".to_owned(), 1)]);
        // A name written twice keeps its last word.
        assert_eq!(fields("a,-a"), [("a".to_owned(), 0)]);
    }

    #[test]
    fn paths_are_picked_and_left_out_as_lodash_does() {
        let row = Bson::Document(doc! { "a": { "b": { "c": 1, "d": 2 }, "e": 3 }, "f": [1, 2], "g": Bson::Null });
        assert_eq!(
            pick(&row, &["a.b.c", "f", "missing", "a.x.y", "g"]),
            Bson::Document(doc! { "a": { "b": { "c": 1 } }, "f": [1, 2], "g": Bson::Null })
        );
        // A path through what is no object finds nothing.
        assert_eq!(pick(&row, &["f.0", "a.e.z"]), Bson::Document(Document::new()));
        assert_eq!(pick(&Bson::String("text".to_owned()), &["a"]), Bson::Document(Document::new()));
        assert_eq!(
            omitted(&row, &["a.b.c", "f", "missing", "a.x.y"]),
            Bson::Document(doc! { "a": { "b": { "d": 2 }, "e": 3 }, "g": Bson::Null })
        );
        assert_eq!(omitted(&Bson::Int32(1), &["a"]), Bson::Document(Document::new()));

        let mut made = Document::new();
        set_at(&mut made, &["a", "b"], Bson::Int32(1));
        set_at(&mut made, &["a", "c"], Bson::Int32(2));
        // A value which is no object gives way to the path.
        set_at(&mut made, &["x"], Bson::Int32(3));
        set_at(&mut made, &["x", "y"], Bson::Int32(4));
        set_at(&mut made, &[], Bson::Int32(5));
        assert_eq!(made, doc! { "a": { "b": 1, "c": 2 }, "x": { "y": 4 } });
        remove_at(&mut made, &["a", "b"]);
        remove_at(&mut made, &["x", "y", "z"]);
        remove_at(&mut made, &[]);
        assert_eq!(made, doc! { "a": { "c": 2 }, "x": { "y": 4 } });
        assert_eq!(value_at(&made, &["x", "y"]), Some(&Bson::Int32(4)));
        assert_eq!(value_at(&made, &["x", "y", "z"]), None);
        assert_eq!(value_at(&made, &[]), None);
    }

    #[test]
    fn a_notification_is_its_id_then_what_follows() {
        let event_id = am_value::json::to_string(&Bson::String("e\"1".to_owned()));
        for after_id in ["}}", r#","eventData":[{"a":1}]}}"#] {
            let message = notification(&event_id, after_id);
            assert_eq!(message, format!(r#"{{"type":"NOTIFICATION","response":{{"eventId":{event_id}{after_id}"#));
            assert_eq!(message.capacity(), message.len(), "written once, at its length");
            assert!(matches!(am_value::json::parse(&message), Ok(Bson::Document(_))), "{message}");
        }
    }
}
