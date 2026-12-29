//! The messages Realtime keeps for three days at most in `realtime.messages` : what was said on a private topic before a
//! client joined it (`broadcast.replay`), and the broadcasts a client asks to keep (`persist`).

use std::sync::atomic::Ordering;

use serde_json::Value;

use super::super::{Context, SqlError};
use super::{Hub, Refusal};

/// The most messages said again at a join.
const MOST: i64 = 100;
/// How many are said again when the client does not say it.
const AS_MANY: i64 = 25;
/// The longest a message is kept, in seconds : three days, after which Realtime drops the day of its table.
const LONGEST: i64 = 72 * 60 * 60;
/// How many messages may wait to be kept at a time.
const WAITING: usize = 5000;

/// What was said on a topic : `$1` the topic, `$2` since when, `$3` how many at most. The last ones, the newest first.
const SAID: &str = "SELECT id::text, event, payload::text, encode(binary_payload, 'hex')
  FROM realtime.messages
  WHERE topic = $1::text AND private = true AND extension = 'broadcast'
    AND inserted_at >= ($2::text)::timestamp AND inserted_at < (now() AT TIME ZONE 'utc') + interval '1 minute'
    AND coalesce(expires_at, 'infinity'::timestamp) > (now() AT TIME ZONE 'utc')
  ORDER BY inserted_at DESC LIMIT $3::int";

/// Keeps a message (`skip_broadcast` : it was sent already) : `$1` its id, `$2` the topic, `$3` the event, `$4` its JSON, `$5` its
/// bytes, `$6` until when, `$7` when it was said.
const KEEP: &str = "INSERT INTO realtime.messages
  (id, topic, event, payload, binary_payload, expires_at, inserted_at, updated_at, extension, private, skip_broadcast)
  VALUES ($1::text::uuid, $2::text, $3::text, $4::text::jsonb, decode($5::text, 'hex'), ($6::text)::timestamp,
    ($7::text)::timestamp, ($7::text)::timestamp, 'broadcast', true, true)";

/// What a message holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Payload {
    /// JSON, as text.
    Json(String),
    Bytes(Vec<u8>),
}

/// A message which was said before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Said {
    pub id: String,
    pub event: String,
    pub payload: Payload,
}

/// How PostgreSQL reads a time without a zone.
fn time(at: chrono::DateTime<chrono::Utc>) -> String {
    at.format("%Y-%m-%d %H:%M:%S%.6f").to_string()
}

/// Which messages a join asks to be said again : since when, and how many at most.
fn asked(replay: &Value) -> Result<(chrono::DateTime<chrono::Utc>, i64), Refusal> {
    let refused = || Refusal::new("UnableToReplayMessages", "Replay params are not valid");
    let number = |name: &str, otherwise: i64| match replay.get(name) {
        None | Some(Value::Null | Value::Bool(false)) => Ok(otherwise),
        Some(value) => value.as_i64().ok_or_else(refused),
    };
    let (since, limit) = (number("since", 0)?, number("limit", AS_MANY)?);
    let since = chrono::DateTime::from_timestamp_millis(since)
        .filter(|since| (0..10_000).contains(&chrono::Datelike::year(since)))
        .ok_or_else(refused)?;
    Ok((since, limit.clamp(1, MOST)))
}

/// What was said on a private topic before, the oldest first : `replay` as the client gave it (`{ since, limit }`).
///
/// # Errors
///
/// Realtime's refusal : its parameters are none, or the database does not answer.
pub(super) async fn said_before(context: &Context, topic: &str, replay: &Value) -> Result<Vec<Said>, Refusal> {
    let (since, most) = asked(replay)?;
    let values = [Some(topic.to_owned()), Some(time(since)), Some(most.to_string())];
    let rows = context.read(SAID, &values).await.map_err(|error| {
        tracing::warn!(%error, "realtime : what was said before could not be read");
        Refusal::new("UnableToReplayMessages", "Realtime was unable to replay messages")
    })?;
    let mut said: Vec<Said> = rows
        .rows
        .into_iter()
        .filter_map(|row| {
            let [id, event, json, bytes] = <[Option<String>; 4]>::try_from(row).ok()?;
            let payload = match bytes {
                Some(bytes) => Payload::Bytes(hex::decode(bytes).ok()?),
                None => {
                    let json = json.and_then(|json| serde_json::from_str::<Value>(&json).ok()).unwrap_or_default();
                    Payload::Json(super::frames::sorted(&json).to_string())
                }
            };
            Some(Said { id: id?, event: event.unwrap_or_default(), payload })
        })
        .collect();
    said.reverse();
    Ok(said)
}

/// For how long the sender asks that a message is kept, in seconds : `persist` is `true`, or `{ "ttl": 60 }`. `None` : it does not
/// ask.
///
/// # Errors
///
/// A time which is none, or longer than three days.
pub(super) fn seconds(persist: Option<&Value>) -> Result<Option<i64>, ()> {
    let within = |seconds: i64| if (1..=LONGEST).contains(&seconds) { Ok(Some(seconds)) } else { Err(()) };
    match persist {
        None | Some(Value::Null | Value::Bool(false)) => Ok(None),
        Some(Value::Bool(true)) => Ok(Some(LONGEST)),
        Some(Value::String(text)) => match text.as_str() {
            "true" => Ok(Some(LONGEST)),
            "false" => Ok(None),
            _ => Err(()),
        },
        Some(Value::Object(options)) => match options.get("ttl") {
            None | Some(Value::Null) => Ok(Some(LONGEST)),
            Some(Value::String(text)) => text.parse().map_err(|_| ()).and_then(within),
            Some(ttl) => ttl.as_i64().ok_or(()).and_then(within),
        },
        Some(_) => Err(()),
    }
}

/// What is said to a client whose time is none.
pub(super) fn no_such_time() -> String {
    format!("persist ttl must be a positive integer of seconds from 1 to {LONGEST}")
}

impl Hub {
    /// Keeps a message which was sent : its id.
    ///
    /// # Errors
    ///
    /// Realtime's word for why it was not kept.
    pub(super) async fn keep(
        &self,
        context: &Context,
        topic: &str,
        event: &str,
        payload: &Payload,
        seconds: i64,
    ) -> Result<String, &'static str> {
        struct Waits<'a>(&'a std::sync::atomic::AtomicUsize);
        impl Drop for Waits<'_> {
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::Relaxed);
            }
        }
        // The time is taken before anything waits, each a microsecond later than the last one : they are said again in their
        // order.
        let at = {
            let mut last = self.last_kept.lock();
            *last = chrono::Utc::now().timestamp_micros().max(*last + 1);
            chrono::DateTime::from_timestamp_micros(*last).unwrap_or_default()
        };
        let waiting = self.keeping.fetch_add(1, Ordering::Relaxed);
        let _waits = Waits(&self.keeping);
        if waiting >= WAITING {
            return Err("persistence_buffer_full");
        }
        let id = uuid::Uuid::new_v4().to_string();
        let (json, bytes) = match payload {
            Payload::Json(json) => (Some(json.clone()), None),
            Payload::Bytes(bytes) => (None, Some(hex::encode(bytes))),
        };
        let until = at + chrono::Duration::seconds(seconds);
        let values = [
            Some(id.clone()),
            Some(topic.to_owned()),
            Some(event.to_owned()),
            json,
            bytes,
            Some(time(until)),
            Some(time(at)),
        ];
        match context.sql_kept(KEEP, &values).await {
            Ok(_) => Ok(id),
            Err(error) => {
                tracing::warn!(%error, "realtime : a message was sent, but could not be kept");
                Err(match error {
                    SqlError::Server(_) => "persistence_failed",
                    SqlError::Unreachable(_) => "persistence_unavailable",
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_time_to_keep_a_message_is_read_as_realtime_reads_it() {
        for (persist, wanted) in [
            (json!(true), Ok(Some(LONGEST))),
            (json!({}), Ok(Some(LONGEST))),
            (json!({ "ttl": null }), Ok(Some(LONGEST))),
            (json!({ "ttl": 60 }), Ok(Some(60))),
            (json!({ "ttl": "60" }), Ok(Some(60))),
            (json!({ "ttl": LONGEST }), Ok(Some(LONGEST))),
            (json!(false), Ok(None)),
            (json!(null), Ok(None)),
            (json!({ "ttl": 0 }), Err(())),
            (json!({ "ttl": -1 }), Err(())),
            (json!({ "ttl": LONGEST + 1 }), Err(())),
            (json!({ "ttl": 1.5 }), Err(())),
            (json!({ "ttl": "1 hour" }), Err(())),
            (json!("yes"), Err(())),
            (json!(5), Err(())),
        ] {
            assert_eq!(seconds(Some(&persist)), wanted, "{persist}");
        }
        assert_eq!(seconds(None), Ok(None));
    }

    #[test]
    fn what_a_join_wants_said_again_is_read_as_realtime_reads_it() {
        let of = |replay: Value| asked(&replay).map(|(since, limit)| (since.timestamp_millis(), limit));
        assert_eq!(of(json!({})).unwrap(), (0, 25));
        assert_eq!(of(json!({ "since": 5, "limit": 2 })).unwrap(), (5, 2));
        assert_eq!(of(json!({ "limit": 0 })).unwrap(), (0, 1));
        assert_eq!(of(json!({ "limit": 1000 })).unwrap(), (0, 100));
        assert_eq!(of(json!({ "since": -5 })).unwrap(), (-5, 25));
        for odd in
            [json!({ "since": "x" }), json!({ "limit": "2" }), json!({ "since": 1.5 }), json!({ "since": i64::MAX })]
        {
            assert_eq!(
                of(odd.clone()).unwrap_err().coded(),
                "UnableToReplayMessages: Replay params are not valid",
                "{odd}"
            );
        }
    }
}
