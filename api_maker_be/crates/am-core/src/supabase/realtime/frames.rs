//! The messages of Phoenix channels, as Supabase Realtime and its clients speak them : the JSON object of the
//! serializer 1.0.0, the JSON array of 2.0.0 (`[join_ref, ref, topic, event, payload]`), and the binary frames 2.0.0
//! has for the broadcasts of users : kind 3 from a client, kind 4 to one.
//!
//! Kind 3 : `3`, the lengths of the join ref, the ref, the topic, the event and the meta (one byte each), the
//! encoding of the payload (`1` JSON, `0` bytes), then those texts and the payload. Kind 4 : `4`, the lengths of the
//! topic, the event and the meta, the encoding, then the topic, the event, the meta and the payload.

use serde_json::{Map, Value};

/// The kind of a broadcast a client sends in a binary frame.
const USER_PUSH: u8 = 3;
/// The kind of a broadcast a client is sent in a binary frame.
const USER_BROADCAST: u8 = 4;
/// The encoding of a payload which is JSON.
const JSON: u8 = 1;

/// The serializer a socket asked for, by the `vsn` of its URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vsn {
    /// `1.0.0`, and no `vsn` : JSON objects.
    V1,
    /// `2.0.0` : JSON arrays, and binary broadcasts.
    V2,
}

impl Vsn {
    /// The serializer of a query string (`vsn=2.0.0`).
    #[must_use]
    pub fn of_query(query: &str) -> Self {
        let asked = query.split('&').find_map(|pair| pair.strip_prefix("vsn="));
        if asked.is_some_and(|vsn| vsn.starts_with('2')) { Self::V2 } else { Self::V1 }
    }
}

/// A message of a client.
#[derive(Debug, Clone, PartialEq)]
pub struct Push {
    /// The ref of the join of its channel.
    pub join_ref: Option<String>,
    /// Its own ref : what the reply names.
    pub reference: Option<String>,
    /// The topic (`realtime:room:1`).
    pub topic: String,
    /// The event (`phx_join`, `broadcast`…).
    pub event: String,
    /// What it holds.
    pub payload: Value,
}

/// A broadcast a client sent in a binary frame : its payload kept as it came.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserPush {
    /// The ref of the join of its channel.
    pub join_ref: Option<String>,
    /// Its own ref.
    pub reference: Option<String>,
    /// The topic.
    pub topic: String,
    /// The event of the broadcast (`cursor`).
    pub event: String,
    /// The meta, as JSON text (empty : none).
    pub meta: Vec<u8>,
    /// Whether the payload is JSON (else bytes).
    pub json: bool,
    /// The payload.
    pub payload: Vec<u8>,
}

/// Reads a text message of a client : an array of five or more (2.0.0) or an object (1.0.0). `None` for anything else.
#[must_use]
pub fn read_text(text: &str) -> Option<Push> {
    let value: Value = serde_json::from_str(text).ok()?;
    let text_of = |value: Option<&Value>| match value {
        Some(Value::String(text)) => Some(text.clone()),
        Some(Value::Number(number)) => Some(number.to_string()),
        _ => None,
    };
    match value {
        Value::Array(parts) if parts.len() >= 5 => Some(Push {
            join_ref: text_of(parts.first()),
            reference: text_of(parts.get(1)),
            topic: parts.get(2)?.as_str()?.to_owned(),
            event: parts.get(3)?.as_str()?.to_owned(),
            payload: parts.get(4).cloned().unwrap_or(Value::Null),
        }),
        Value::Object(fields) => Some(Push {
            join_ref: text_of(fields.get("join_ref")),
            reference: text_of(fields.get("ref")),
            topic: fields.get("topic")?.as_str()?.to_owned(),
            event: fields.get("event")?.as_str()?.to_owned(),
            payload: fields.get("payload").cloned().unwrap_or_else(|| Value::Object(Map::new())),
        }),
        _ => None,
    }
}

/// Reads a binary message of a client : a broadcast (kind 3). `None` for any other kind, or bytes which are not one.
#[must_use]
pub fn read_binary(bytes: &[u8]) -> Option<UserPush> {
    let (&kind, rest) = bytes.split_first()?;
    if kind != USER_PUSH {
        return None;
    }
    let (head, mut rest) = rest.split_at_checked(6)?;
    let [join_ref, reference, topic, event, meta, encoding] = [head[0], head[1], head[2], head[3], head[4], head[5]];
    let mut take = |length: u8| -> Option<Vec<u8>> {
        let (taken, after) = rest.split_at_checked(usize::from(length))?;
        rest = after;
        Some(taken.to_vec())
    };
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).ok();
    let join_ref = text(take(join_ref)?)?;
    let reference = text(take(reference)?)?;
    let topic = text(take(topic)?)?;
    let event = text(take(event)?)?;
    let meta = take(meta)?;
    Some(UserPush {
        join_ref: Some(join_ref).filter(|found| !found.is_empty()),
        reference: Some(reference).filter(|found| !found.is_empty()),
        topic,
        event,
        meta,
        json: encoding == JSON,
        payload: rest.to_vec(),
    })
}

/// A text message to a client. `payload` is JSON text.
#[must_use]
pub fn text(
    vsn: Vsn,
    join_ref: Option<&str>,
    reference: Option<&str>,
    topic: &str,
    event: &str,
    payload: &str,
) -> String {
    let quoted = |text: Option<&str>| text.map_or_else(|| "null".to_owned(), quote);
    match vsn {
        Vsn::V2 => format!("[{},{},{},{},{payload}]", quoted(join_ref), quoted(reference), quote(topic), quote(event)),
        // Phoenix's serializer 1.0.0 writes the fields of its message in the order of their names, without the
        // join ref.
        Vsn::V1 => format!(
            "{{\"event\":{},\"payload\":{payload},\"ref\":{},\"topic\":{}}}",
            quote(event),
            quoted(reference),
            quote(topic)
        ),
    }
}

/// A broadcast of a user to a client, in a binary frame (kind 4). `None` when a text is longer than its byte of
/// length says : such a broadcast goes as JSON.
#[must_use]
pub fn user_broadcast(topic: &str, event: &str, meta: &[u8], json: bool, payload: &[u8]) -> Option<Vec<u8>> {
    let topic_length = u8::try_from(topic.len()).ok()?;
    let event_length = u8::try_from(event.len()).ok()?;
    let meta_length = u8::try_from(meta.len()).ok()?;
    let mut frame = Vec::with_capacity(5 + topic.len() + event.len() + meta.len() + payload.len());
    frame.extend_from_slice(&[USER_BROADCAST, topic_length, event_length, meta_length, if json { JSON } else { 0 }]);
    frame.extend_from_slice(topic.as_bytes());
    frame.extend_from_slice(event.as_bytes());
    frame.extend_from_slice(meta);
    frame.extend_from_slice(payload);
    Some(frame)
}

/// A text as a JSON string.
#[must_use]
pub fn quote(text: &str) -> String {
    Value::String(text.to_owned()).to_string()
}

/// A value with the fields of every object in the order of their names, as Realtime writes what it decoded (its maps
/// keep no order).
#[must_use]
pub fn sorted(value: &Value) -> Value {
    match value {
        Value::Object(fields) => {
            let mut names: Vec<&String> = fields.keys().collect();
            names.sort();
            Value::Object(names.into_iter().map(|name| (name.clone(), sorted(&fields[name]))).collect())
        }
        Value::Array(items) => Value::Array(items.iter().map(sorted).collect()),
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A broadcast as supabase-js 2.120 sent it (recorded) : `cursor` on `realtime:room:rocket-lobby`.
    const SENT: &str = "0302021a060001323732387265616c74696d653a726f6f6d3a726f636b65742d6c6f626279637572736f727b2278223a31302c2279223a32307d";
    /// What Realtime sent the other client (recorded).
    const HEARD: &str =
        "041a0600017265616c74696d653a726f6f6d3a726f636b65742d6c6f626279637572736f727b2278223a31302c2279223a32307d";

    #[test]
    fn reads_a_broadcast_of_supabase_js() {
        let push = read_binary(&hex::decode(SENT).unwrap()).unwrap();
        assert_eq!(push.join_ref.as_deref(), Some("27"));
        assert_eq!(push.reference.as_deref(), Some("28"));
        assert_eq!(push.topic, "realtime:room:rocket-lobby");
        assert_eq!(push.event, "cursor");
        assert!(push.meta.is_empty());
        assert!(push.json);
        assert_eq!(push.payload, br#"{"x":10,"y":20}"#);
    }

    #[test]
    fn writes_a_broadcast_as_realtime_does() {
        let frame = user_broadcast("realtime:room:rocket-lobby", "cursor", b"", true, br#"{"x":10,"y":20}"#).unwrap();
        assert_eq!(hex::encode(frame), HEARD);
    }

    #[test]
    fn refuses_what_is_not_a_broadcast() {
        assert!(read_binary(&[]).is_none());
        assert!(read_binary(&[4, 0, 0, 0, 0, 1]).is_none());
        // Lengths which say more than there is.
        assert!(read_binary(&[3, 2, 2, 26, 6, 0, 1, b'2']).is_none());
        // A topic longer than a byte says goes as JSON.
        assert!(user_broadcast(&"t".repeat(300), "e", b"", true, b"{}").is_none());
    }

    #[test]
    fn reads_both_serializers() {
        let two = read_text(r#"["6","6","realtime:x","phx_join",{"config":{}}]"#).unwrap();
        assert_eq!(
            (two.join_ref.as_deref(), two.reference.as_deref(), two.event.as_str()),
            (Some("6"), Some("6"), "phx_join")
        );
        let one = read_text(r#"{"topic":"phoenix","event":"heartbeat","payload":{},"ref":7}"#).unwrap();
        assert_eq!((one.join_ref, one.reference.as_deref(), one.topic.as_str()), (None, Some("7"), "phoenix"));
        assert!(read_text("[1,2]").is_none());
        assert!(read_text("not json").is_none());
    }

    #[test]
    fn writes_both_serializers() {
        assert_eq!(
            text(Vsn::V2, Some("6"), None, "realtime:x", "system", "{}"),
            r#"["6",null,"realtime:x","system",{}]"#
        );
        assert_eq!(
            text(Vsn::V1, Some("6"), Some("7"), "phoenix", "phx_reply", r#"{"status":"ok","response":{}}"#),
            r#"{"event":"phx_reply","payload":{"status":"ok","response":{}},"ref":"7","topic":"phoenix"}"#
        );
        assert_eq!(Vsn::of_query("apikey=k&vsn=2.0.0"), Vsn::V2);
        assert_eq!(Vsn::of_query("apikey=k"), Vsn::V1);
    }

    #[test]
    fn sorts_fields_as_realtime_writes_them() {
        let value: Value =
            serde_json::from_str(r#"{"type":"broadcast","payload":{"b":1,"a":[{"z":1,"y":2}]},"event":"e"}"#).unwrap();
        assert_eq!(
            sorted(&value).to_string(),
            r#"{"event":"e","payload":{"a":[{"y":2,"z":1}],"b":1},"type":"broadcast"}"#
        );
    }
}
