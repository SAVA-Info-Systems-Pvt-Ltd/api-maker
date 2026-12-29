//! The keys of Redis the clients of web socket events are kept under (`RedisUtils.getRedisKeyWS`), and the hashes
//! of their conditions, as the Node.js backend makes them : a client registered by a process of either backend is
//! found by a process of the other.
//!
//! A client which registers for an event with a condition (`{ status: 'paid' }`) is kept under two keys :
//! `AM:important:ws:con:<account>:<event>:<hash of the condition without its values>`, which says that some
//! client waits with a condition of that shape, and
//! `AM:important:ws:cli:<account>:<event>:<that hash>:<hash of the condition with its values>:<client>:<event id>`,
//! which is the client itself and the channel it is told on.

use bson::{Bson, Document};

use am_value::js::value::{is_empty, to_text};

use crate::code::hash_code;

/// The prefix of the keys of the clients (`keyPrefixWSClients`).
pub const CLIENTS: &str = "AM:important:ws:cli";

/// What a registration for the event of an API of a table says of who its client is ([`crate::instance::heard::who`]) : what the
/// client is told of an answer goes by it. Written by the server of the sockets, whatever the client sent.
pub const WHO: &str = "who";
/// The prefix of the keys of the shapes of their conditions (`keyPrefixWSCondition`).
pub const CONDITIONS: &str = "AM:important:ws:con";

/// What a client registers for, as far as the keys are concerned (`IWSRegisterOnEvent`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Event {
    /// `INSTANCES`, `CUSTOM_APIS`, `SYSTEM_APIS`, `CUSTOM_WS_EVENTS`, `LOCAL_CLIENT_SYNC_EVENTS`,
    /// `BROWSER_CLIENT_SYNC_EVENTS`.
    pub kind: String,
    /// The API : the id of an API of a table or of a system API, the name of a custom API or of an event.
    pub api_name: String,
    /// The instance, the database and the table of an API of a table.
    pub instance: String,
    #[allow(missing_docs, reason = "see instance")]
    pub database: String,
    #[allow(missing_docs, reason = "see instance")]
    pub table: String,
}

impl Event {
    /// The event of a registration as the client sent it (`onEvent`) : the table is `collection`, else `table`.
    #[must_use]
    pub fn of(on_event: &Document) -> Self {
        let text = |name: &str| {
            on_event
                .get(name)
                .filter(|value| !matches!(value, Bson::Null | Bson::Undefined))
                .map(to_text)
                .unwrap_or_default()
        };
        let collection = text("collection");
        Self {
            kind: text("eventType"),
            api_name: text("apiName"),
            instance: text("instance"),
            database: text("database"),
            table: if collection.is_empty() { text("table") } else { collection },
        }
    }
}

/// `getRedisKeyWS` : the parts of the key of an event which are there, joined by `:`. `without` and `with_values`
/// are the hashes of the condition, `client` and `event_id` the client and its registration.
#[must_use]
pub fn key(
    prefix: &str,
    user: &str,
    event: &Event,
    without: &str,
    with_values: &str,
    client: &str,
    event_id: &str,
) -> String {
    let mut parts: Vec<&str> = vec![prefix, user];
    let tail = [without, with_values, client, event_id];
    match event.kind.as_str() {
        "INSTANCES" => {
            parts.extend(["instance-api", &event.instance, &event.database, &event.table, &event.api_name]);
            parts.extend(tail);
        }
        "CUSTOM_APIS" => {
            parts.extend(["custom-api", &event.api_name]);
            parts.extend(tail);
        }
        "SYSTEM_APIS" => {
            parts.extend(["system-api", &event.api_name]);
            parts.extend(tail);
        }
        "CUSTOM_WS_EVENTS" => {
            parts.extend(["custom-ws-event", &event.api_name]);
            parts.extend(tail);
        }
        // The local clients of an account and the tabs of its panel are many : each has the key of its client.
        "LOCAL_CLIENT_SYNC_EVENTS" => {
            parts.push("ws-local-client-sync");
            parts.push(client);
        }
        "BROWSER_CLIENT_SYNC_EVENTS" => {
            parts.push("ws-browser-client-sync");
            parts.push(client);
        }
        // An event of no kind has no key.
        _ => return String::new(),
    }
    parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(":")
}

/// `SortObjectByKeys.main(value)` : the keys sorted, deeply, the lists sorted.
#[must_use]
pub fn sorted(value: &Bson) -> Bson {
    crate::sorting::sorted(value, None)
}

/// `GetObjectWithoutValues.main(value)` : the shape of a condition, every value an empty text.
#[must_use]
pub fn without_values(value: &Bson) -> Bson {
    crate::sorting::sorted(value, Some(&Bson::String(String::new())))
}

/// `hc(JSON.stringify(value))` : the hash of a value written as JavaScript writes it.
#[must_use]
pub fn hash(value: &Bson) -> String {
    hash_code(&js_json(value))
}

/// `JSON.stringify(value)` : the keys of each object in the order JavaScript lists them (the ones which are positions
/// first), what JSON has no form for left out of objects.
#[must_use]
pub fn js_json(value: &Bson) -> String {
    am_value::json::to_string(&in_js_order(value))
}

fn in_js_order(value: &Bson) -> Bson {
    match value {
        Bson::Document(object) => {
            let ordered = am_value::js::object::in_js_order(object.clone());
            Bson::Document(
                ordered
                    .into_iter()
                    .filter(|(_, value)| !matches!(value, Bson::Undefined))
                    .map(|(key, value)| (key, in_js_order(&value)))
                    .collect(),
            )
        }
        Bson::Array(items) => Bson::Array(items.iter().map(in_js_order).collect()),
        other => other.clone(),
    }
}

/// `GetConditionObjectFromSchemaAndSource.main(criteria, row)` : the condition with the values of a row, the keys
/// the row does not have left out. A list of the row is sorted where it is : the answer the clients are sent has
/// it sorted too, as in the Node.js backend.
pub fn condition_of_row(criteria: &Bson, row: &mut Bson) -> Bson {
    if is_empty(criteria) {
        return Bson::Document(Document::new());
    }
    if matches!(row, Bson::Null) {
        return Bson::Document(Document::new());
    }
    let Bson::Document(criteria) = criteria else { return Bson::Document(Document::new()) };
    let mut out = criteria.clone();
    for key in criteria.keys() {
        match row {
            Bson::Document(row) => match row.get_mut(key) {
                None | Some(Bson::Undefined) => {
                    out.remove(key);
                }
                Some(Bson::Array(items)) => {
                    js_sort(items);
                    out.insert(key.clone(), Bson::Array(items.clone()));
                }
                Some(value) => {
                    out.insert(key.clone(), value.clone());
                }
            },
            // `sourceData[key]` of what is no object : nothing, written as nothing.
            _ => {
                out.insert(key.clone(), Bson::Undefined);
            }
        }
    }
    Bson::Document(out)
}

/// `Array.prototype.sort` without a function : by what the items print as, in UTF-16 order, `undefined` last.
fn js_sort(items: &mut [Bson]) {
    items.sort_by(|left, right| match (left, right) {
        (Bson::Undefined, Bson::Undefined) => std::cmp::Ordering::Equal,
        (Bson::Undefined, _) => std::cmp::Ordering::Greater,
        (_, Bson::Undefined) => std::cmp::Ordering::Less,
        _ => to_text(left).encode_utf16().cmp(to_text(right).encode_utf16()),
    });
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;

    #[test]
    fn the_keys_are_the_ones_of_the_node_backend() {
        let event = Event { kind: "CUSTOM_APIS".to_owned(), api_name: "getOrders".to_owned(), ..Event::default() };
        assert_eq!(key(CLIENTS, "u", &event, "1", "2", "g", "e"), "AM:important:ws:cli:u:custom-api:getOrders:1:2:g:e");
        assert_eq!(key(CONDITIONS, "u", &event, "1", "", "", ""), "AM:important:ws:con:u:custom-api:getOrders:1");
        let table = Event::of(
            &doc! { "eventType": "INSTANCES", "instance": "crm", "database": "d", "table": "t", "apiName": "GEN_PUT" },
        );
        assert_eq!(key(CLIENTS, "u", &table, "", "", "", ""), "AM:important:ws:cli:u:instance-api:crm:d:t:GEN_PUT");
    }

    fn event(kind: &str, api_name: &str) -> Event {
        Event { kind: kind.to_owned(), api_name: api_name.to_owned(), ..Event::default() }
    }

    #[test]
    fn every_kind_of_event_has_its_own_keys() {
        assert_eq!(
            key(CLIENTS, "u", &event("SYSTEM_APIS", "ENCRYPT_DATA"), "1", "2", "g", "e"),
            "AM:important:ws:cli:u:system-api:ENCRYPT_DATA:1:2:g:e"
        );
        assert_eq!(
            key(CLIENTS, "u", &event("CUSTOM_WS_EVENTS", "orders"), "1", "2", "g", "e"),
            "AM:important:ws:cli:u:custom-ws-event:orders:1:2:g:e"
        );
        assert_eq!(
            key(CONDITIONS, "u", &event("CUSTOM_WS_EVENTS", "orders"), "1", "", "", ""),
            "AM:important:ws:con:u:custom-ws-event:orders:1"
        );
        // A local client has the key of its client, whatever it registered with : an account has several.
        assert_eq!(
            key(CLIENTS, "u", &event("LOCAL_CLIENT_SYNC_EVENTS", "x"), "1", "2", "g", "e"),
            "AM:important:ws:cli:u:ws-local-client-sync:g"
        );
        assert_eq!(
            key(CLIENTS, "u", &event("LOCAL_CLIENT_SYNC_EVENTS", ""), "", "", "", ""),
            "AM:important:ws:cli:u:ws-local-client-sync"
        );
        // A tab of the panel has the key of its client.
        assert_eq!(
            key(CLIENTS, "u", &event("BROWSER_CLIENT_SYNC_EVENTS", ""), "1", "2", "g", "e"),
            "AM:important:ws:cli:u:ws-browser-client-sync:g"
        );
        assert_eq!(
            key(CLIENTS, "u", &event("BROWSER_CLIENT_SYNC_EVENTS", ""), "", "", "", ""),
            "AM:important:ws:cli:u:ws-browser-client-sync"
        );
        // An event of no kind, or of a kind which is not known, has none.
        for kind in ["", "OTHER_APIS", "instances", "NOTIFICATION"] {
            assert_eq!(key(CLIENTS, "u", &event(kind, "x"), "1", "2", "g", "e"), "", "{kind}");
        }
        // The parts which are not there leave no empty place.
        assert_eq!(key(CLIENTS, "u", &event("CUSTOM_APIS", "a"), "", "", "", ""), "AM:important:ws:cli:u:custom-api:a");
    }

    #[test]
    fn an_event_is_read_from_what_a_client_sent() {
        let sent = doc! { "eventType": "INSTANCES", "apiName": "GEN_PUT", "instance": "crm", "database": "d", "collection": "c", "table": "t" };
        let read = Event::of(&sent);
        assert_eq!(
            read,
            Event {
                kind: "INSTANCES".to_owned(),
                api_name: "GEN_PUT".to_owned(),
                instance: "crm".to_owned(),
                database: "d".to_owned(),
                table: "c".to_owned()
            }
        );
        // Without a collection the table is the table.
        assert_eq!(Event::of(&doc! { "eventType": "INSTANCES", "table": "t" }).table, "t");
        assert_eq!(Event::of(&doc! { "eventType": "INSTANCES", "collection": "", "table": "t" }).table, "t");
        // What is not there, or is nothing, is an empty text ; a number is its text.
        let odd = Event::of(&doc! { "eventType": Bson::Null, "apiName": Bson::Undefined, "database": 5 });
        assert_eq!(odd, Event { database: "5".to_owned(), ..Event::default() });
        assert_eq!(Event::of(&Document::new()), Event::default());
    }

    #[test]
    fn a_value_is_written_as_javascript_writes_it() {
        // The keys which are positions come first, by their value ; what JSON has no form for is left out.
        let value = Bson::Document(
            doc! { "b": 1, "10": "x", "2": true, "gone": Bson::Undefined, "a": { "z": Bson::Undefined, "y": [1, Bson::Null] } },
        );
        assert_eq!(js_json(&value), r#"{"2":true,"10":"x","b":1,"a":{"y":[1,null]}}"#);
        assert_eq!(js_json(&Bson::Document(Document::new())), "{}");
        assert_eq!(js_json(&Bson::String("a\"b".to_owned())), r#""a\"b""#);
    }

    #[test]
    fn a_condition_is_sorted_and_loses_its_values_for_its_shape() {
        let criteria = Bson::Document(doc! { "status": "paid", "amount": 5, "tags": ["b", "a"] });
        assert_eq!(js_json(&sorted(&criteria)), r#"{"amount":5,"status":"paid","tags":["a","b"]}"#);
        assert_eq!(js_json(&without_values(&criteria)), r#"{"amount":"","status":"","tags":""}"#);
        // The same condition written in another order has the same hashes.
        let other = Bson::Document(doc! { "tags": ["a", "b"], "amount": 5, "status": "paid" });
        assert_eq!(hash(&sorted(&criteria)), hash(&sorted(&other)));
        assert_eq!(hash(&without_values(&criteria)), hash(&without_values(&other)));
        // Other values are another condition of the same shape.
        let unpaid = Bson::Document(doc! { "status": "open", "amount": 5, "tags": ["b", "a"] });
        assert_ne!(hash(&sorted(&criteria)), hash(&sorted(&unpaid)));
        assert_eq!(hash(&without_values(&criteria)), hash(&without_values(&unpaid)));
        // A hash is the text of a number.
        assert!(
            hash(&criteria).trim_start_matches('-').bytes().all(|byte| byte.is_ascii_digit()),
            "{}",
            hash(&criteria)
        );
    }

    #[test]
    fn a_condition_takes_the_values_of_a_row() {
        let criteria = Bson::Document(doc! { "status": "", "tags": "", "missing": "" });
        let mut row = Bson::Document(doc! { "_id": 1, "status": "paid", "tags": ["b", Bson::Undefined, "a", "B"] });
        let filled = condition_of_row(&criteria, &mut row);
        // The keys the row does not have are left out ; a list of the row is sorted as JavaScript sorts it.
        assert_eq!(js_json(&filled), r#"{"status":"paid","tags":["B","a","b",null]}"#);
        // The list of the row itself is sorted where it is : the clients are sent it sorted too.
        assert_eq!(js_json(&row), r#"{"_id":1,"status":"paid","tags":["B","a","b",null]}"#);
        // No criteria, or no row : the condition of every client which has none.
        let empty = Bson::Document(Document::new());
        assert_eq!(condition_of_row(&empty, &mut row.clone()), empty);
        assert_eq!(condition_of_row(&Bson::Null, &mut row.clone()), empty);
        assert_eq!(condition_of_row(&criteria, &mut Bson::Null), empty);
        // Criteria which are no object are no criteria.
        assert_eq!(condition_of_row(&Bson::String("status".to_owned()), &mut row.clone()), empty);
        // A row which is no object has nothing under any key.
        assert_eq!(js_json(&condition_of_row(&criteria, &mut Bson::Int32(5))), "{}");
        // A value which is nothing in the row is a key the row does not have.
        let mut partly = Bson::Document(doc! { "status": Bson::Undefined, "tags": Bson::Null });
        assert_eq!(js_json(&condition_of_row(&criteria, &mut partly)), r#"{"tags":null}"#);
    }

    #[test]
    fn a_list_is_sorted_by_what_its_items_print_as() {
        let mut items = vec![
            Bson::Undefined,
            Bson::Int32(10),
            Bson::Int32(9),
            Bson::String("é".to_owned()),
            Bson::Undefined,
            Bson::String("Z".to_owned()),
            Bson::Boolean(true),
        ];
        js_sort(&mut items);
        assert_eq!(
            items,
            vec![
                Bson::Int32(10),
                Bson::Int32(9),
                Bson::String("Z".to_owned()),
                Bson::Boolean(true),
                Bson::String("é".to_owned()),
                Bson::Undefined,
                Bson::Undefined
            ]
        );
    }
}
