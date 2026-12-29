//! Realtime over HTTP : broadcasts from a server (`POST /realtime/v1/api/broadcast`, `POST
//! /realtime/v1/api/broadcast/<topic>/events/<event>`) and `GET /realtime/v1/api/ping`, answered as Realtime answers them.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{Map, Value, json};

use super::super::keys::Caller;
use super::super::{Asked, Context, Reply};
use super::cluster::Remote;
use super::kept::{self, Payload};
use super::{Out, authorize, frames};

/// The part of the address before the names of what is asked.
pub const PATH: &str = "/realtime/v1/api";

/// The headers of the request the policies see (`request.headers`).
fn headers_of(asked: &Asked) -> String {
    let kept = asked.headers.iter().filter(|(name, _)| !["authorization", "apikey", "cookie"].contains(&name.as_str()));
    Value::Object(kept.map(|(name, value)| (name.clone(), Value::String(value.clone()))).collect()).to_string()
}

fn text(status: u16, kind: &str, body: &'static str) -> Reply {
    let headers = vec![("content-type".to_owned(), format!("{kind}; charset=utf-8"))];
    Reply { status, headers, body: bytes::Bytes::from_static(body.as_bytes()) }
}

/// `202` with no body : the broadcast is on its way.
fn accepted() -> Reply {
    Reply {
        status: 202,
        headers: vec![
            ("cache-control".to_owned(), "max-age=0, private, must-revalidate".to_owned()),
            ("access-control-allow-origin".to_owned(), "*".to_owned()),
        ],
        body: bytes::Bytes::new(),
    }
}

/// Answers a request of `/realtime/v1/api/…`.
pub async fn handle(context: &Arc<Context>, asked: &Asked, now: i64) -> Reply {
    let rest = asked.path.strip_prefix(PATH).unwrap_or_default().trim_end_matches('/');
    let parts: Vec<String> = rest.split('/').skip(1).map(am_supabase::rest::parse::decode).collect();
    match (asked.method.as_str(), parts.iter().map(String::as_str).collect::<Vec<_>>().as_slice()) {
        ("GET", ["ping"]) => Reply::json(200, &json!({ "message": "Success" })),
        ("POST", ["broadcast"]) => many(context, asked, now).await,
        ("POST", ["broadcast", topic, "events", event]) => one(context, asked, topic, event, now).await,
        // (No browser asks so : a preflight is answered by the gateway.)
        ("OPTIONS", _) => {
            let said = [
                ("access-control-allow-origin", "*"),
                ("access-control-allow-methods", "POST"),
                ("access-control-allow-headers", ""),
                ("access-control-max-age", "600"),
            ];
            let headers = said.map(|(name, value)| (name.to_owned(), value.to_owned())).to_vec();
            Reply { status: 200, headers, body: bytes::Bytes::new() }
        }
        _ => not_found(),
    }
}

/// The answer of Realtime for an address which is not there.
pub fn not_found() -> Reply {
    text(404, "text/html", "Not Found")
}

/// Who asks : a key of the project, or a token of a user.
fn caller(context: &Context, asked: &Asked, now: i64) -> Result<Caller, Reply> {
    let refused = || Reply::json(401, &json!({ "message": "Unauthorized" }));
    if Caller::without_key(&context.project, asked).is_some() {
        return Err(refused());
    }
    let caller = context.keys.caller_realtime(asked.header("apikey"), asked.header("authorization"), now);
    // (Without a key, or with a wrong one, a request does not get past the gateway of supabase.com.)
    caller.map_err(|error| if error.code.is_empty() { Reply::of_gateway(&error) } else { refused() })
}

/// What is wrong with a message, by the name of the field. Empty : nothing.
fn faults_of(message: &Map<String, Value>) -> Map<String, Value> {
    let mut faults = Map::new();
    for (name, is_map) in [("event", false), ("payload", true), ("topic", false)] {
        let fault = match message.get(name) {
            None | Some(Value::Null) => Some("can't be blank"),
            Some(Value::Object(_)) if is_map => None,
            Some(Value::String(text)) if !is_map => text.trim().is_empty().then_some("can't be blank"),
            Some(_) => Some("is invalid"),
        };
        if let Some(fault) = fault {
            faults.insert(name.to_owned(), json!([fault]));
        }
    }
    if private_of(message.get("private")).is_none() {
        faults.insert("private".to_owned(), json!(["is invalid"]));
    }
    faults
}

/// Whether a message is for the private channel of its topic. `None` : what is said is no flag.
fn private_of(value: Option<&Value>) -> Option<bool> {
    match value {
        None | Some(Value::Null) => Some(false),
        Some(Value::Bool(private)) => Some(*private),
        Some(Value::String(text)) if text == "true" || text == "1" => Some(true),
        Some(Value::String(text)) if text == "false" || text == "0" => Some(false),
        Some(_) => None,
    }
}

/// The messages of a request (`{ "messages": [{ topic, event, payload, private }] }`), or what is wrong with them.
fn messages_of(body: &Value) -> Result<Vec<&Map<String, Value>>, Value> {
    let messages = match body.get("messages") {
        None | Some(Value::Null) => return Err(json!(["can't be blank"])),
        Some(Value::Array(messages)) if messages.is_empty() => return Err(json!(["can't be blank"])),
        Some(Value::Array(messages)) => messages,
        Some(_) => return Err(json!(["is invalid"])),
    };
    let messages: Option<Vec<&Map<String, Value>>> = messages.iter().map(Value::as_object).collect();
    let messages = messages.ok_or_else(|| json!(["is invalid"]))?;
    let faults: Vec<Map<String, Value>> = messages.iter().map(|message| faults_of(message)).collect();
    if faults.iter().all(Map::is_empty) { Ok(messages) } else { Err(json!(faults)) }
}

/// Broadcasts to the clients of topics. A message for a private topic its sender may not write to is left out, without a word.
async fn many(context: &Arc<Context>, asked: &Asked, now: i64) -> Reply {
    let Ok(body) = serde_json::from_slice::<Value>(if asked.body.is_empty() { b"{}" } else { &asked.body }) else {
        return text(400, "text/html", "Bad Request");
    };
    let caller = match caller(context, asked, now) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let messages = match messages_of(&body) {
        Ok(messages) => messages,
        Err(faults) => return Reply::json(422, &json!({ "errors": { "messages": faults } })),
    };
    let headers = headers_of(asked);
    let mut allowed: HashMap<&str, bool> = HashMap::new();
    for message in messages {
        let said = |name: &str| message.get(name).and_then(Value::as_str).unwrap_or_default();
        let (topic, event) = (said("topic"), said("event"));
        let private = private_of(message.get("private")).unwrap_or(false);
        if private {
            let known = allowed.get(topic).copied();
            let may = match known {
                Some(known) => known,
                None => authorize(context, &caller.claims, topic, &headers, &[], &["broadcast"])
                    .await
                    .inspect_err(|error| tracing::warn!(%error, topic, "realtime : the policies of a broadcast could not be asked"))
                    .is_ok_and(|(_, write)| write.first() == Some(&true)),
            };
            allowed.insert(topic, may);
            if !may {
                continue;
            }
        }
        let payload = message.get("payload").map_or_else(|| json!({}), frames::sorted);
        let mut fields = Map::from_iter([("event".to_owned(), Value::from(event))]);
        if let Some(id) = message.get("id").and_then(Value::as_str) {
            fields.insert("meta".to_owned(), json!({ "id": id }));
        }
        fields.insert("payload".to_owned(), payload);
        fields.insert("type".to_owned(), Value::from("broadcast"));
        let (fields, full) = (Value::Object(fields).to_string(), format!("realtime:{topic}"));
        context.realtime.to_topic(&full, private, None, |member| {
            Some(Out::Text(frames::text(member.vsn, None, None, &full, "broadcast", &fields)))
        });
        context.realtime.publish(Remote::Rest { topic: full, private, fields });
    }
    accepted()
}

/// What the query of one broadcast asks : whether it is private, and how it is kept (`persist=true`, `persist[ttl]=60` : the last
/// one counts).
fn options_of(query: &str) -> (bool, Option<Value>) {
    let (mut private, mut persist) = (false, None);
    for pair in query.split('&') {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        let value = am_supabase::rest::parse::decode(value);
        match am_supabase::rest::parse::decode(name).as_str() {
            "private" => private = value == "true",
            "persist" => persist = Some(Value::from(value)),
            "persist[ttl]" => persist = Some(json!({ "ttl": value })),
            _ => {}
        }
    }
    (private, persist)
}

/// Broadcasts one message, its topic and its event named by the address : any JSON, or bytes (`application/octet-stream`).
async fn one(context: &Arc<Context>, asked: &Asked, topic: &str, event: &str, now: i64) -> Reply {
    let kind = asked.header("content-type").unwrap_or_default();
    let is_json = match kind.split(';').next().unwrap_or_default().trim().to_ascii_lowercase().as_str() {
        "application/json" => true,
        "application/octet-stream" => false,
        _ => {
            let said = "Unsupported Media Type. Use application/json or application/octet-stream";
            return Reply::json(415, &json!({ "error": said }));
        }
    };
    let payload = if is_json {
        let sent: &[u8] = if asked.body.is_empty() { b"{}" } else { &asked.body };
        match serde_json::from_slice::<Value>(sent) {
            Ok(value) => Payload::Json(frames::sorted(&value).to_string()),
            Err(_) => return text(400, "text/html", "Bad Request"),
        }
    } else {
        Payload::Bytes(asked.body.to_vec())
    };
    let caller = match caller(context, asked, now) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let (private, persist) = options_of(&asked.query);
    let Ok(seconds) = kept::seconds(persist.as_ref()) else {
        return Reply::json(422, &json!({ "message": kept::no_such_time() }));
    };
    let mut faults = Map::new();
    for (name, value) in [("event", event), ("topic", topic)] {
        if value.trim().is_empty() {
            faults.insert(name.to_owned(), json!(["can't be blank"]));
        }
    }
    if seconds.is_some() && !private {
        faults.insert("persist".to_owned(), json!(["can only be used on private channels"]));
    }
    if !faults.is_empty() {
        return Reply::json(422, &json!({ "errors": faults }));
    }
    let mut keeps = false;
    if private {
        let write: &[&str] = if seconds.is_some() { &["broadcast", "persistence"] } else { &["broadcast"] };
        match authorize(context, &caller.claims, topic, &headers_of(asked), &[], write).await {
            Ok((_, write)) if write.first() == Some(&true) => keeps = write.get(1) == Some(&true),
            Ok(_) => return Reply::json(403, &json!({ "message": "Unauthorized" })),
            Err(error) => {
                tracing::warn!(%error, topic, "realtime : the policies of a broadcast could not be asked");
                return Reply::json(403, &json!({ "message": "Unauthorized" }));
            }
        }
    }
    let bytes = match &payload {
        Payload::Json(json) => json.as_bytes(),
        Payload::Bytes(bytes) => bytes,
    };
    context.realtime.say(&format!("realtime:{topic}"), private, None, event, is_json, bytes);
    if let Some(seconds) = seconds.filter(|_| keeps) {
        let (context, topic, event) = (Arc::clone(context), topic.to_owned(), event.to_owned());
        tokio::spawn(async move { context.realtime.keep(&context, &topic, &event, &payload, seconds).await });
    }
    accepted()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_wrong_with_messages_is_said_as_realtime_says_it() {
        let faults = |body: Value| messages_of(&body).map(|messages| messages.len()).unwrap_err();
        assert_eq!(faults(json!({})), json!(["can't be blank"]));
        assert_eq!(faults(json!([])), json!(["can't be blank"]));
        assert_eq!(faults(json!({ "messages": [] })), json!(["can't be blank"]));
        assert_eq!(faults(json!({ "messages": "x" })), json!(["is invalid"]));
        assert_eq!(faults(json!({ "messages": ["x"] })), json!(["is invalid"]));
        let good = json!({ "topic": "t", "event": "e", "payload": {} });
        assert_eq!(
            faults(json!({ "messages": [good, { "topic": " ", "payload": "x", "private": "x" }] })),
            json!([{}, { "event": ["can't be blank"], "payload": ["is invalid"], "topic": ["can't be blank"], "private": ["is invalid"] }])
        );
        let body = json!({ "messages": [good] });
        assert_eq!(messages_of(&body).unwrap().len(), 1);
    }

    #[test]
    fn the_last_word_on_how_a_message_is_kept_counts() {
        assert_eq!(options_of(""), (false, None));
        assert_eq!(options_of("private=true&persist=true"), (true, Some(json!("true"))));
        assert_eq!(options_of("private=1&persist=true&persist%5Bttl%5D=60"), (false, Some(json!({ "ttl": "60" }))));
        assert_eq!(options_of("persist[ttl]=60&persist=false"), (false, Some(json!("false"))));
    }
}
