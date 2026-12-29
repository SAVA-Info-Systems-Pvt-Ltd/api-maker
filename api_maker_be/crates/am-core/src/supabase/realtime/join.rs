//! What a client asks for when it joins a channel (`phx_join`), read as Realtime reads it.

use std::time::Duration;

use serde_json::{Map, Value};

use super::Refusal;
use super::frames::{quote, sorted};

/// The longest a join waits for its changes of the database, and how long when the client does not say it.
const LONGEST_WAIT: Duration = Duration::from_secs(20);
const WAIT: Duration = Duration::from_secs(15);
/// The longest key of presence, in bytes.
const LONGEST_KEY: usize = 1024;

/// A binding of `postgres_changes` : the changes a channel asks for.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Binding {
    /// What the client is told, and what each change it sees names (`ids`).
    pub id: u32,
    /// The binding as the client gave it.
    pub asked: Map<String, Value>,
}

impl Binding {
    pub(super) fn of(asked: Map<String, Value>) -> Self {
        Self { id: binding_id(&asked), asked }
    }

    /// The binding in the answer to the join : its id first, then what the client gave, in the order of the names.
    pub(super) fn answer(&self) -> String {
        let mut names: Vec<&String> = self.asked.keys().filter(|name| *name != "id").collect();
        names.sort();
        let mut fields = vec![format!("\"id\":{}", self.id)];
        fields.extend(names.into_iter().map(|name| format!("{}:{}", quote(name), sorted(&self.asked[name]))));
        format!("{{{}}}", fields.join(","))
    }
}

/// The id of a binding : the same for the same binding, as Realtime's (a hash of its parameters, under 2^27).
fn binding_id(asked: &Map<String, Value>) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in sorted(&Value::Object(asked.clone())).to_string().bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash & 0x07ff_ffff
}

/// What a client asks for when it joins.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Asked {
    pub private: bool,
    /// Its broadcasts are answered.
    pub ack: bool,
    /// It hears its own broadcasts.
    pub hears_itself: bool,
    /// It is told once the broadcasts of the database are heard.
    pub tells_when_ready: bool,
    /// What was said before is said again : `{ since, limit }`, as it came.
    pub replay: Option<Value>,
    pub presence: bool,
    pub presence_key: Option<String>,
    /// The join is answered once the changes of the database are heard, or after that long.
    pub waits: Option<Duration>,
    pub bindings: Vec<Binding>,
    /// A client of supabase-js 1 : the topic names the table, and each change is an event of its own (`INSERT`…).
    pub names_table: bool,
}

/// A flag as Realtime takes it : `true`, or a text which says so.
fn flag(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Bool(flag)) => *flag,
        Some(Value::String(text)) => text.eq_ignore_ascii_case("true"),
        _ => false,
    }
}

impl Asked {
    /// Reads the payload of a join of the topic `sub_topic` (without `realtime:`).
    ///
    /// # Errors
    ///
    /// Realtime's refusal of what it can not read.
    pub(super) fn of(payload: &Value, sub_topic: &str) -> Result<Self, Refusal> {
        let config = payload.get("config");
        if config.is_some_and(|config| !matches!(config, Value::Null | Value::Object(_))) {
            return Err(Refusal::uncoded("Unknown Error on Channel"));
        }
        let part = |name: &str| config.and_then(|config| config.get(name));
        let of = |name: &str, option: &str| part(name).and_then(|part| part.get(option));
        let presence_key = match of("presence", "key") {
            Some(Value::String(key)) if key.len() > LONGEST_KEY => {
                let said = format!("Presence key is {} bytes, the maximum is {LONGEST_KEY} bytes", key.len());
                return Err(Refusal::new("PresenceKeyTooLarge", said));
            }
            Some(Value::String(key)) => Some(key.clone()).filter(|key| !key.is_empty()),
            Some(key @ (Value::Number(_) | Value::Bool(_))) => Some(key.to_string()),
            _ => None,
        };
        let waits = flag(of("postgres_changes_options", "wait")).then(|| {
            let asked = of("postgres_changes_options", "timeout").and_then(Value::as_u64).filter(|time| *time > 0);
            asked.map_or(WAIT, Duration::from_millis).min(LONGEST_WAIT)
        });
        let bindings = match (config, part("postgres_changes")) {
            (None, _) => vec![Binding::of(named_by(sub_topic))],
            (_, Some(Value::Array(bindings))) => {
                bindings.iter().filter_map(Value::as_object).map(|asked| Binding::of(asked.clone())).collect()
            }
            _ => Vec::new(),
        };
        Ok(Self {
            private: flag(part("private")),
            ack: flag(of("broadcast", "ack")),
            hears_itself: flag(of("broadcast", "self")),
            tells_when_ready: flag(of("broadcast", "replication_ready")),
            replay: of("broadcast", "replay").cloned(),
            presence: flag(of("presence", "enabled")),
            presence_key,
            waits,
            bindings,
            names_table: config.is_none(),
        })
    }
}

/// The parameters a topic names (`public:tasks:id=eq.1`).
fn named_by(sub_topic: &str) -> Map<String, Value> {
    let names = ["schema", "table", "filter"];
    names.into_iter().zip(sub_topic.splitn(3, ':')).map(|(name, part)| (name.to_owned(), Value::from(part))).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn of(config: &Value) -> Asked {
        Asked::of(&json!({ "config": config }), "room:1").unwrap()
    }

    #[test]
    fn a_join_is_read_as_realtime_reads_it() {
        let plain = of(&json!({}));
        assert!(!plain.private && !plain.ack && !plain.hears_itself && !plain.presence && plain.bindings.is_empty());
        assert_eq!((plain.replay, plain.waits, plain.presence_key, plain.names_table), (None, None, None, false));
        let all = of(&json!({
            "private": "true",
            "broadcast": { "ack": "TRUE", "self": true, "replication_ready": "True", "replay": { "since": 5 } },
            "presence": { "enabled": true, "key": 5 },
            "postgres_changes_options": { "wait": true, "timeout": 60_000 },
        }));
        assert!(all.private && all.ack && all.hears_itself && all.tells_when_ready && all.presence);
        assert_eq!(all.presence_key.as_deref(), Some("5"));
        assert_eq!((all.replay, all.waits), (Some(json!({ "since": 5 })), Some(Duration::from_secs(20))));
        // What is no flag is not set, and nothing is refused for it.
        let odd = of(
            &json!({ "private": "x", "broadcast": "x", "presence": { "key": {}, "enabled": 1 }, "postgres_changes_options": { "wait": true, "timeout": -1 } }),
        );
        assert!(!odd.private && !odd.presence && odd.presence_key.is_none());
        assert_eq!(odd.waits, Some(Duration::from_secs(15)));
        let long = Asked::of(&json!({ "config": { "presence": { "key": "k".repeat(1025) } } }), "r").unwrap_err();
        assert_eq!(long.coded(), "PresenceKeyTooLarge: Presence key is 1025 bytes, the maximum is 1024 bytes");
        assert_eq!(Asked::of(&json!({ "config": "x" }), "r").unwrap_err().coded(), "Unknown Error on Channel");
    }

    #[test]
    fn bindings_answer_as_realtime_does() {
        let asked = json!({ "event": "INSERT", "schema": "public", "table": "tasks", "filter": "team_id=eq.4eb4" });
        let two = of(
            &json!({ "postgres_changes": [asked, null, "x", { "event": "UPDATE", "schema": "public", "table": "tasks" }] }),
        );
        assert_eq!(two.bindings.len(), 2);
        let first = &two.bindings[0];
        assert!(first.id < 1 << 27 && first.id != two.bindings[1].id);
        assert_eq!(first.id, Binding::of(asked.as_object().unwrap().clone()).id, "the same for the same binding");
        assert_eq!(
            first.answer(),
            format!(
                r#"{{"id":{},"event":"INSERT","filter":"team_id=eq.4eb4","schema":"public","table":"tasks"}}"#,
                first.id
            )
        );
    }

    #[test]
    fn a_client_without_a_config_names_its_table_in_the_topic() {
        let old = Asked::of(&json!({ "user_token": "x" }), "public:tasks:id=eq.a:b").unwrap();
        assert!(old.names_table && old.bindings.len() == 1);
        assert_eq!(
            Value::Object(old.bindings[0].asked.clone()),
            json!({ "schema": "public", "table": "tasks", "filter": "id=eq.a:b" })
        );
        let schema = Asked::of(&json!({}), "public").unwrap();
        assert_eq!(Value::Object(schema.bindings[0].asked.clone()), json!({ "schema": "public" }));
    }
}
