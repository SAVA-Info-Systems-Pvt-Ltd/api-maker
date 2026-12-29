//! A client of the channels : what it joined, what it may hear and say there, and what each of its messages is answered, as
//! Realtime answers it.
//!
//! A channel lives as long as its token : it is told so and closed at the second the token ends, unless a new one came. At a
//! new token the policies of a private channel are asked again : who may no longer read is told so, and closed.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde_json::{Map, Value, json};
use tokio::sync::mpsc;
use tokio::time::Instant;

use am_supabase::rest::error::ApiError;

use super::super::{Context, Reply, SqlError};
use super::cluster::Remote;
use super::filters::Wanted;
use super::frames::{self, Push, Vsn, quote};
use super::join::{Asked, Binding};
use super::kept::{self, Payload};
use super::{MARK, Member, Out, RECLAIM, Refusal, Route, SUBSCRIBE, UNSUBSCRIBE, WAITING};
use super::{authorize, binary_broadcast, feed, refusals, send_to};

/// How long after a subscription which could not be made it is tried again.
const AGAIN: Duration = Duration::from_secs(7);
/// A socket looks at what is due at least this often.
const LOOK: Duration = Duration::from_secs(3600);

/// What the policies of `realtime.messages` let a client do on a private topic. `None` : not asked yet.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct Rights {
    /// Hear broadcasts.
    pub hears: Option<bool>,
    /// Hear who is there.
    pub sees: Option<bool>,
    /// Send broadcasts.
    pub says: Option<bool>,
    /// Have its broadcasts kept.
    pub keeps: Option<bool>,
    /// Tell that it is there.
    pub tracks: Option<bool>,
}

/// A channel a socket joined.
#[derive(Debug)]
struct Channel {
    join_ref: Option<String>,
    /// The topic without `realtime:` : what the policies of `realtime.messages` see.
    sub_topic: String,
    private: bool,
    /// Its token as it came. `None` : the key of the socket.
    token: Option<String>,
    claims: Map<String, Value>,
    /// When its token ends.
    ends: Option<Instant>,
    ack: bool,
    hears_itself: bool,
    presence_key: String,
    presence_on: bool,
    /// What it tracked last.
    tracked: Option<Map<String, Value>>,
    rights: Rights,
    bindings: Vec<Binding>,
    names_table: bool,
    subscriptions: Vec<String>,
    /// When its subscriptions, which could not be made, are tried again.
    again: Option<Instant>,
}

/// Why the subscriptions of a channel were not made.
enum Unmade {
    /// The same would be refused again : what it asks for is not there.
    Refused(String),
    /// The database, or what reads its changes, does not answer now.
    Later(String),
}

impl Unmade {
    fn said(&self) -> &str {
        let (Self::Refused(why) | Self::Later(why)) = self;
        why
    }
}

/// When a token ends, by the clock of the timers. `None` : it does not, or in a time no clock reaches.
fn end_of(claims: &Map<String, Value>) -> Option<Instant> {
    let ends = claims.get("exp").and_then(Value::as_f64)?.round();
    let left = ends * 1000.0 - chrono::Utc::now().timestamp_millis() as f64;
    Duration::try_from_secs_f64((left / 1000.0).max(0.0)).ok().and_then(|left| Instant::now().checked_add(left))
}

/// What Realtime says of a token which ended.
pub(super) fn ended(claims: &Map<String, Value>, now: i64) -> String {
    let ends = claims.get("exp").and_then(Value::as_f64).unwrap_or(0.0).round();
    format!("Token has expired {} seconds ago", (now as f64 - ends) as i64)
}

/// Waits until a moment ; for ever without one.
pub async fn until(due: Option<Instant>) {
    match due {
        Some(due) => tokio::time::sleep_until(due).await,
        None => std::future::pending().await,
    }
}

/// What a client is told when the policies could not be asked.
fn unasked(error: &SqlError, topic: &str) -> Refusal {
    tracing::warn!(%error, topic, "realtime : the policies of a private channel could not be asked");
    match error {
        SqlError::Server(server) if server.code == "57014" => Refusal::new("QueryCanceled", server.message.clone()),
        SqlError::Server(server) if server.code == "23514" => {
            Refusal::new("MissingPartition", "Realtime was unable to find the expected messages partition")
        }
        SqlError::Server(_) => may_not_read(topic),
        SqlError::Unreachable(_) => {
            Refusal::new("UnableToConnectToProject", "Realtime was unable to connect to the project database")
        }
    }
}

fn may_not_read(topic: &str) -> Refusal {
    Refusal::new("Unauthorized", format!("You do not have permissions to read from this Channel topic: {topic}"))
}

/// The word a broadcast which failed is answered with.
fn word_of(error: &SqlError) -> &'static str {
    match error {
        SqlError::Server(server) if server.code == "57014" => "query_canceled",
        SqlError::Server(server) if server.code == "23514" => "missing_partition",
        SqlError::Server(_) => "rls_policy_error",
        SqlError::Unreachable(_) => "unable_to_connect_to_project",
    }
}

/// A client of the channels : what it joined, and where its messages go. Fed by the task which reads its socket, which waits
/// for [`Socket::due`] too.
pub struct Socket {
    id: u64,
    context: Arc<Context>,
    out: mpsc::Sender<Out>,
    vsn: Vsn,
    /// The claims of the API key it came with : the role of a join without a token.
    key_claims: Map<String, Value>,
    /// The headers of its request, as JSON : what `request.headers` is for the policies.
    headers: String,
    channels: HashMap<String, Channel>,
}

impl Socket {
    /// A client which asks to become a socket of the channels : its API key checked. The receiver gives what it is
    /// to be sent.
    ///
    /// # Errors
    ///
    /// The answer to a request without a key of the project (401).
    pub fn open(
        context: &Arc<Context>,
        query: &str,
        headers: &[(String, String)],
        now: i64,
    ) -> Result<(Self, mpsc::Receiver<Out>), Reply> {
        let parameter = |name: &str| {
            query.split('&').find_map(|pair| {
                pair.split_once('=')
                    .filter(|(found, _)| *found == name)
                    .map(|(_, value)| am_supabase::rest::parse::decode(value))
            })
        };
        let header = |name: &str| headers.iter().find(|(found, _)| found == name).map(|(_, value)| value.clone());
        let Some(key) = parameter("apikey").or_else(|| header("apikey")).filter(|key| !key.is_empty()) else {
            return Err(Reply::of_error(
                &ApiError::new(401, "", "No API key found in request")
                    .hint("No `apikey` request header or url param was found."),
            ));
        };
        let Some((_, key_claims)) = context.keys.api_key(&key, now) else {
            return Err(Reply::of_error(
                &ApiError::new(401, "", "Invalid API key")
                    .hint("Double check your Supabase `anon` or `service_role` API key."),
            ));
        };
        let kept: Map<String, Value> = headers
            .iter()
            .filter(|(name, _)| !["authorization", "apikey", "cookie", "sec-websocket-key"].contains(&name.as_str()))
            .map(|(name, value)| (name.clone(), Value::String(value.clone())))
            .collect();
        let (out, outbox) = mpsc::channel(WAITING);
        let socket = Self {
            id: context.realtime.next_socket.fetch_add(1, Ordering::Relaxed) + 1,
            context: Arc::clone(context),
            out,
            vsn: Vsn::of_query(query),
            key_claims,
            headers: Value::Object(kept).to_string(),
            channels: HashMap::new(),
        };
        Ok((socket, outbox))
    }

    /// When the socket has something to do by itself : a token ends, a subscription is tried again. The task which feeds it
    /// calls [`Socket::on_time`] then.
    #[must_use]
    pub fn due(&self) -> Option<Instant> {
        let due = self.channels.values().flat_map(|channel| [channel.ends, channel.again]).flatten().min()?;
        // (No timer holds for years.)
        Some(due.min(Instant::now() + LOOK))
    }

    /// Does what is due ([`Socket::due`]).
    pub async fn on_time(&mut self) {
        let now = Instant::now();
        let is_due = |due: Option<Instant>| due.is_some_and(|due| due <= now);
        let topics = |which: &dyn Fn(&Channel) -> bool| -> Vec<String> {
            self.channels.iter().filter(|(_, channel)| which(channel)).map(|(topic, _)| topic.clone()).collect()
        };
        let (over, again) = (topics(&|channel| is_due(channel.ends)), topics(&|channel| is_due(channel.again)));
        for topic in over {
            let Some(channel) = self.channels.get(&topic) else { continue };
            let said = ended(&channel.claims, chrono::Utc::now().timestamp());
            self.shut(&topic, &said).await;
        }
        for topic in again {
            self.subscribe_again(&topic).await;
        }
    }

    /// A text message of the client.
    pub async fn text(&mut self, text: &str) {
        let Some(push) = frames::read_text(text) else { return };
        match push.event.as_str() {
            "heartbeat" if push.topic == "phoenix" => self.reply(&push, "ok", "{}"),
            "phx_join" => self.join(push).await,
            "phx_leave" => self.leave(push).await,
            _ if !self.channels.contains_key(&push.topic) => self.unmatched(&push),
            "access_token" => self.access_token(push).await,
            "broadcast" => self.broadcast(push).await,
            "presence" => self.presence(push).await,
            other => self.unknown(format!("the message \"{}\"", other.chars().take(40).collect::<String>())),
        }
    }

    /// A message to a topic which was not joined.
    fn unmatched(&self, push: &Push) {
        let refused = r#"{"status":"error","response":{"reason":"unmatched topic"}}"#;
        self.say(None, push.reference.as_deref(), &push.topic, "phx_reply", refused);
    }

    /// Something of a client which nobody knows here.
    fn unknown(&self, what: String) {
        self.context.unmet.keep(vec![("Realtime", what)]);
    }

    /// The parts of the `config` of a channel which nobody reads.
    fn note_config(&self, config: &Value) {
        const KNOWN: [(&str, &[&str]); 5] = [
            ("broadcast", &["ack", "self", "replay", "replication_ready"]),
            ("presence", &["key", "enabled"]),
            ("postgres_changes", &[]),
            ("postgres_changes_options", &["wait", "timeout"]),
            ("private", &[]),
        ];
        for (name, value) in config.as_object().into_iter().flatten() {
            let Some((_, parts)) = KNOWN.iter().find(|(known, _)| known == name) else {
                self.unknown(format!("config.{} of a channel", name.chars().take(40).collect::<String>()));
                continue;
            };
            for part in value.as_object().into_iter().flatten().map(|(part, _)| part) {
                if !parts.contains(&part.as_str()) {
                    self.unknown(format!("config.{name}.{} of a channel", part.chars().take(40).collect::<String>()));
                }
            }
        }
    }

    /// A binary message of the client : a broadcast (serializer 2.0.0). Its meta is for Realtime, the others are not sent it :
    /// `{ "persist": true }` asks that the message is kept.
    pub async fn binary(&mut self, bytes: &[u8]) {
        let Some(sent) = frames::read_binary(bytes) else { return };
        let push = Push {
            join_ref: sent.join_ref,
            reference: sent.reference,
            topic: sent.topic,
            event: sent.event,
            payload: Value::Null,
        };
        let Some(channel) = self.channels.get(&push.topic) else { return self.unmatched(&push) };
        let private = channel.private;
        let persist = serde_json::from_slice::<Value>(&sent.meta).ok().and_then(|meta| meta.get("persist").cloned());
        let Ok(keeps) = (if private { kept::seconds(persist.as_ref()) } else { Ok(None) }) else {
            return self.not_said(&push, "persistence_invalid_ttl");
        };
        if let Err(word) = self.may_say(&push.topic, keeps.is_some()).await {
            return self.not_said(&push, word);
        }
        let Some(channel) = self.channels.get(&push.topic) else { return };
        let except = (!channel.hears_itself).then_some(self.id);
        let hub = &self.context.realtime;
        hub.say(&push.topic, private, except, &push.event, sent.json, &sent.payload);
        let Some(seconds) = keeps else {
            if channel.ack {
                self.reply(&push, "ok", "{}");
            }
            return;
        };
        if channel.rights.keeps != Some(true) {
            return self.not_said(&push, "persistence_unauthorized");
        }
        // Kept beside : the socket goes on meanwhile.
        let payload = match String::from_utf8(sent.payload) {
            Ok(json) if sent.json => Payload::Json(json),
            Ok(text) => Payload::Bytes(text.into_bytes()),
            Err(bytes) => Payload::Bytes(bytes.into_bytes()),
        };
        let (context, out, vsn, ack) = (Arc::clone(&self.context), self.out.clone(), self.vsn, channel.ack);
        let sub_topic = channel.sub_topic.clone();
        tokio::spawn(async move {
            let done = context.realtime.keep(&context, &sub_topic, &push.event, &payload, seconds).await;
            if ack {
                let answer = match done {
                    Ok(id) => json!({ "status": "ok", "response": { "id": id } }),
                    Err(word) => json!({ "status": "error", "response": { "error": word } }),
                };
                let (join_ref, reference) = (push.join_ref.as_deref(), push.reference.as_deref());
                let text = frames::text(vsn, join_ref, reference, &push.topic, "phx_reply", &answer.to_string());
                send_to(&out, Out::Text(text));
            }
        });
    }

    /// A broadcast which failed : a client which asked to be answered is told why.
    fn not_said(&self, push: &Push, word: &str) {
        if self.channels.get(&push.topic).is_some_and(|channel| channel.ack) {
            self.reply(push, "error", &json!({ "error": word }).to_string());
        }
    }

    /// The socket closed : its channels are left, its presence goes, its subscriptions are removed.
    pub async fn closed(mut self) {
        for (topic, channel) in std::mem::take(&mut self.channels) {
            self.part(&topic, &channel).await;
        }
    }

    fn say(&self, join_ref: Option<&str>, reference: Option<&str>, topic: &str, event: &str, payload: &str) {
        send_to(&self.out, Out::Text(frames::text(self.vsn, join_ref, reference, topic, event, payload)));
    }

    fn reply(&self, push: &Push, status: &str, response: &str) {
        let payload = format!("{{\"status\":\"{status}\",\"response\":{response}}}");
        self.say(push.join_ref.as_deref(), push.reference.as_deref(), &push.topic, "phx_reply", &payload);
    }

    /// Tells a client something of its channel.
    fn system(&self, join_ref: Option<&str>, topic: &str, extension: &str, status: &str, message: &str) {
        let sub_topic = topic.strip_prefix("realtime:").unwrap_or(topic);
        let said = json!({ "message": message, "status": status, "extension": extension, "channel": sub_topic });
        self.say(join_ref, None, topic, "system", &said.to_string());
    }

    /// Closes a channel : the client is told why.
    async fn shut(&mut self, topic: &str, why: &str) {
        let Some(channel) = self.channels.remove(topic) else { return };
        self.system(channel.join_ref.as_deref(), topic, "system", "error", why);
        self.say(channel.join_ref.as_deref(), channel.join_ref.as_deref(), topic, "phx_close", "{}");
        self.part(topic, &channel).await;
    }

    async fn join(&mut self, push: Push) {
        let Some(sub_topic) = push.topic.strip_prefix("realtime:").map(str::to_owned) else {
            return self.unmatched(&push);
        };
        // A topic joined again : the channel it had goes first, and is said to be closed once the new one is answered.
        let before = self.channels.remove(&push.topic);
        if let Some(before) = &before {
            self.part(&push.topic, before).await;
        }
        if let Err(refused) = self.enter(&push, sub_topic).await {
            self.reply(&push, "error", &json!({ "reason": refused.coded() }).to_string());
        }
        if let Some(before) = before {
            self.say(before.join_ref.as_deref(), before.join_ref.as_deref(), &push.topic, "phx_close", "{}");
        }
    }

    /// The token of a join and its claims : a key there is no token, the key of the socket decides then.
    fn token_of(&self, payload: &Value) -> Result<(Option<String>, Map<String, Value>), Refusal> {
        let text = |name: &str| payload.get(name).and_then(Value::as_str);
        let named = payload.get("access_token").filter(|token| !token.is_null()).or_else(|| payload.get("user_token"));
        if named.and_then(Value::as_str).is_some_and(|token| token.starts_with("sb_")) {
            return Ok((None, self.key_claims.clone()));
        }
        let Some(token) = text("user_token").or_else(|| text("access_token")) else {
            return Ok((None, self.key_claims.clone()));
        };
        self.claims_of(token).map(|claims| (Some(token.to_owned()), claims))
    }

    fn claims_of(&self, token: &str) -> Result<Map<String, Value>, Refusal> {
        let checked = self.context.keys.realtime_claims(token, chrono::Utc::now().timestamp());
        checked.map_err(|(code, said)| Refusal::new(code, said))
    }

    /// What a client may read on a private topic : broadcasts, and who is there when it asked for that.
    ///
    /// # Errors
    ///
    /// It may read neither, or the policies could not be asked.
    async fn reads(&self, claims: &Map<String, Value>, topic: &str, presence: bool) -> Result<Rights, Refusal> {
        let asked: &[&str] = if presence { &["broadcast", "presence"] } else { &["broadcast"] };
        let (read, _) = authorize(&self.context, claims, topic, &self.headers, asked, &[])
            .await
            .map_err(|error| unasked(&error, topic))?;
        let rights = Rights {
            hears: Some(read.first() == Some(&true)),
            sees: presence.then(|| read.get(1) == Some(&true)),
            ..Rights::default()
        };
        if rights.hears == Some(true) || rights.sees == Some(true) { Ok(rights) } else { Err(may_not_read(topic)) }
    }

    /// Joins a channel, and tells the client what there is : the answer, what was said before, who is there, whether the
    /// changes of the database are heard.
    async fn enter(&mut self, push: &Push, sub_topic: String) -> Result<(), Refusal> {
        if sub_topic.is_empty() {
            return Err(Refusal::new("TopicNameRequired", "You must provide a topic name"));
        }
        let asked = Asked::of(&push.payload, &sub_topic)?;
        self.note_config(push.payload.get("config").unwrap_or(&Value::Null));
        let (token, claims) = self.token_of(&push.payload)?;
        let rights =
            if asked.private { self.reads(&claims, &sub_topic, asked.presence).await? } else { Rights::default() };
        let said = match &asked.replay {
            None => Vec::new(),
            Some(_) if !asked.private => {
                return Err(Refusal::new("UnableToReplayMessages", "Replay is not allowed for public channels"));
            }
            Some(_) if rights.hears == Some(false) => return Err(may_not_read(&sub_topic)),
            Some(replay @ Value::Object(_)) => kept::said_before(&self.context, &sub_topic, replay).await?,
            Some(_) => Vec::new(),
        };
        let context = Arc::clone(&self.context);
        let hub = &context.realtime;
        hub.add(
            &push.topic,
            Member {
                socket: self.id,
                out: self.out.clone(),
                vsn: self.vsn,
                private: asked.private,
                hears: rights.hears != Some(false),
                presence: asked.presence && rights.sees != Some(false),
                replayed: said.iter().map(|said| said.id.clone()).collect(),
            },
        );
        // The feed runs while a client is joined : the changes and the broadcasts of the database reach it.
        let feed = hub.feed.ensure(&context).await;
        let mut channel = Channel {
            join_ref: push.join_ref.clone(),
            sub_topic,
            private: asked.private,
            token,
            ends: end_of(&claims),
            claims,
            ack: asked.ack,
            hears_itself: asked.hears_itself,
            presence_key: asked.presence_key.unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
            presence_on: asked.presence,
            tracked: None,
            rights,
            bindings: asked.bindings,
            names_table: asked.names_table,
            subscriptions: Vec::new(),
            again: None,
        };
        let mut waited = false;
        if let Some(most) = asked.waits.filter(|_| !channel.bindings.is_empty()) {
            let made = match &feed {
                Ok(()) => tokio::time::timeout(most, self.subscribe(&push.topic, &channel)).await.ok(),
                Err(_) => None,
            };
            let refused = match made {
                Some(Ok(made)) => {
                    channel.subscriptions = made;
                    waited = true;
                    None
                }
                Some(Err(Unmade::Refused(why))) => Some(Refusal::new("RealtimeDisabledForConfiguration", why)),
                Some(Err(Unmade::Later(_))) | None => Some(Refusal::new(
                    "PostgresChangesSubscribeTimeout",
                    format!("Timed out after {}ms waiting for the postgres_changes subscription", most.as_millis()),
                )),
            };
            if let Some(refused) = refused {
                self.part(&push.topic, &channel).await;
                return Err(refused);
            }
        }
        let listed: Vec<String> = channel.bindings.iter().map(Binding::answer).collect();
        self.reply(push, "ok", &format!("{{\"postgres_changes\":[{}]}}", listed.join(",")));
        let join_ref = push.join_ref.as_deref();
        for one in said {
            let meta = json!({ "id": one.id, "replayed": true }).to_string();
            match one.payload {
                Payload::Json(json) => {
                    let event = quote(&one.event);
                    let payload =
                        format!("{{\"event\":{event},\"meta\":{meta},\"payload\":{json},\"type\":\"broadcast\"}}");
                    self.say(join_ref, None, &push.topic, "broadcast", &payload);
                }
                Payload::Bytes(bytes) => {
                    let frame = frames::user_broadcast(&push.topic, &one.event, meta.as_bytes(), false, &bytes);
                    if let Some(frame) = frame.filter(|_| self.vsn == Vsn::V2) {
                        send_to(&self.out, Out::Binary(frame));
                    }
                }
            }
        }
        if asked.tells_when_ready && feed.is_ok() {
            self.system(join_ref, &push.topic, "system", "ok", "Replication connection established");
        }
        if channel.presence_on && channel.rights.sees != Some(false) {
            let state = hub.presence_state_of_all(&push.topic, channel.private).await;
            self.say(join_ref, None, &push.topic, "presence_state", &state);
        }
        if !channel.bindings.is_empty() {
            if !waited {
                let made = match &feed {
                    Ok(()) => self.subscribe(&push.topic, &channel).await,
                    Err(why) => Err(Unmade::Later(why.clone())),
                };
                match made {
                    Ok(made) => channel.subscriptions = made,
                    Err(why) => {
                        self.system(join_ref, &push.topic, "postgres_changes", "error", why.said());
                        channel.again = matches!(why, Unmade::Later(_)).then(|| Instant::now() + AGAIN);
                    }
                }
            }
            if !channel.subscriptions.is_empty() {
                self.system(join_ref, &push.topic, "postgres_changes", "ok", "Subscribed to PostgreSQL");
            }
        }
        self.channels.insert(push.topic.clone(), channel);
        if asked.tells_when_ready && feed.is_err() {
            self.shut(&push.topic, "Replication connection was not established in time").await;
        }
        Ok(())
    }

    /// The subscriptions of the bindings of a channel. All or none : a binding which can not be subscribed undoes the
    /// others.
    async fn subscribe(&self, topic: &str, channel: &Channel) -> Result<Vec<String>, Unmade> {
        let hub = &self.context.realtime;
        let claims_text = Value::Object(channel.claims.clone()).to_string();
        let mut made: Vec<String> = Vec::new();
        let mut outcome = Ok(());
        for binding in &channel.bindings {
            let wanted = match Wanted::of(&binding.asked) {
                Ok(wanted) => wanted,
                Err(why) => {
                    outcome = Err(Unmade::Refused(why));
                    break;
                }
            };
            let id = format!("{MARK}{}", &uuid::Uuid::new_v4().to_string()[MARK.len()..]);
            // The route first : a change which comes as the row is written finds its channel.
            let route = Route {
                socket: self.id,
                topic: topic.to_owned(),
                binding: binding.id,
                is_an_event: channel.names_table,
            };
            hub.routes.lock().insert(id.clone(), route);
            made.push(id.clone());
            let values = [
                Some(feed::PUBLICATION.to_owned()),
                Some(wanted.schema.clone()),
                Some(wanted.table.clone()),
                Some(id),
                Some(wanted.filters_json()),
                Some(claims_text.clone()),
                Some(wanted.action.to_owned()),
                wanted.columns.as_ref().map(|columns| json!(columns).to_string()),
            ];
            match self.context.sql(SUBSCRIBE, &values).await {
                Ok(rows) if !rows.rows.is_empty() => {}
                Ok(_) => {
                    outcome = Err(Unmade::Refused(format!(
                        "Unable to subscribe to changes with given parameters. Please check Realtime is enabled for the given connect parameters: {}",
                        wanted.said()
                    )));
                    break;
                }
                Err(SqlError::Server(server)) => {
                    outcome = Err(Unmade::Refused(format!(
                        "Unable to subscribe to changes with given parameters. An exception happened so please check your connect parameters: {}. Exception: {}",
                        wanted.said(),
                        refusals::error_text(&server.code, &server.message)
                    )));
                    break;
                }
                Err(SqlError::Unreachable(why)) => {
                    outcome = Err(Unmade::Later(why));
                    break;
                }
            }
        }
        match outcome {
            Ok(()) => Ok(made),
            Err(why) => {
                self.unsubscribe(&made).await;
                Err(why)
            }
        }
    }

    /// Tries the subscriptions of a channel again : it is told once they are made.
    async fn subscribe_again(&mut self, topic: &str) {
        let Some(channel) = self.channels.get(topic) else { return };
        let made = match self.context.realtime.feed.ensure(&self.context).await {
            Ok(()) => self.subscribe(topic, channel).await,
            Err(why) => Err(Unmade::Later(why)),
        };
        let join_ref = channel.join_ref.clone();
        let (subscriptions, again) = match made {
            Ok(made) => {
                self.system(join_ref.as_deref(), topic, "postgres_changes", "ok", "Subscribed to PostgreSQL");
                (made, None)
            }
            Err(Unmade::Refused(why)) => {
                self.system(join_ref.as_deref(), topic, "postgres_changes", "error", &why);
                (Vec::new(), None)
            }
            Err(Unmade::Later(_)) => (Vec::new(), Some(Instant::now() + AGAIN)),
        };
        if let Some(channel) = self.channels.get_mut(topic) {
            (channel.subscriptions, channel.again) = (subscriptions, again);
        }
    }

    async fn unsubscribe(&self, ids: &[String]) {
        if ids.is_empty() {
            return;
        }
        {
            let mut routes = self.context.realtime.routes.lock();
            for id in ids {
                routes.remove(id);
            }
        }
        let list = am_supabase::ident::array_literal(ids.iter().map(|id| Some(id.as_str())));
        if let Err(error) = self.context.sql(UNSUBSCRIBE, &[Some(list)]).await {
            tracing::debug!(%error, "realtime : subscriptions could not be removed ; the feed sweeps them later");
        }
    }

    async fn leave(&mut self, push: Push) {
        let channel = self.channels.remove(&push.topic);
        self.reply(&push, "ok", "{}");
        if let Some(channel) = channel {
            self.say(channel.join_ref.as_deref(), channel.join_ref.as_deref(), &push.topic, "phx_close", "{}");
            self.part(&push.topic, &channel).await;
        }
    }

    /// A channel goes : its member, its presence (the others are told), its subscriptions.
    async fn part(&self, topic: &str, channel: &Channel) {
        let hub = &self.context.realtime;
        hub.remove(self.id, topic);
        if let Some(leaves) = hub.untrack(topic, channel.private, self.id) {
            hub.presence_changed(topic, channel.private, &json!({}), &leaves);
        }
        self.unsubscribe(&channel.subscriptions).await;
    }

    /// A new token of a channel. The policies are asked again with it.
    async fn access_token(&mut self, push: Push) {
        let topic = push.topic;
        let Some(token) = push.payload.get("access_token").and_then(Value::as_str) else { return };
        let Some(channel) = self.channels.get(&topic) else { return };
        // (A key is no token of a user.)
        if token.starts_with("sb_") || channel.token.as_deref() == Some(token) {
            return;
        }
        let claims = match self.claims_of(token) {
            Ok(claims) => claims,
            Err(refused) => return self.shut(&topic, &refused.said).await,
        };
        let before = channel.rights;
        let mut rights = Rights::default();
        if channel.private {
            rights = match self.reads(&claims, &channel.sub_topic, channel.presence_on).await {
                Ok(rights) => rights,
                Err(refused) => return self.shut(&topic, &refused.said).await,
            };
            let lost = |before: Option<bool>, now: Option<bool>| before == Some(true) && now == Some(false);
            if lost(before.hears, rights.hears) || lost(before.sees, rights.sees) {
                let why =
                    format!("You no longer have permission to read from this Channel topic: {}", channel.sub_topic);
                return self.shut(&topic, &why).await;
            }
        }
        let (private, token) = (channel.private, Some(token.to_owned()));
        let Some(channel) = self.channels.get_mut(&topic) else { return };
        (channel.token, channel.ends, channel.rights) = (token, end_of(&claims), rights);
        channel.claims = claims.clone();
        let hub = &self.context.realtime;
        hub.change(self.id, &topic, |member| {
            member.hears = rights.hears != Some(false);
            member.presence = channel.presence_on && rights.sees != Some(false);
        });
        let (join_ref, subscriptions) = (channel.join_ref.clone(), channel.subscriptions.clone());
        // Who may see who is there since this token is told the whole of it.
        if channel.presence_on && before.sees == Some(false) && rights.sees == Some(true) {
            let state = hub.presence_state_of_all(&topic, private).await;
            self.say(join_ref.as_deref(), None, &topic, "presence_state", &state);
        }
        if subscriptions.is_empty() {
            return;
        }
        let list = am_supabase::ident::array_literal(subscriptions.iter().map(|id| Some(id.as_str())));
        let claims = Value::Object(claims).to_string();
        match self.context.sql(RECLAIM, &[Some(claims), Some(list)]).await {
            Ok(_) => {
                self.system(join_ref.as_deref(), &topic, "postgres_changes", "ok", "Subscribed to PostgreSQL");
            }
            Err(error) => tracing::warn!(%error, "realtime : the subscriptions could not take the new token"),
        }
    }

    /// Whether the client may send a broadcast on a channel, and (`keeps`) whether it is kept, which is noted in its rights :
    /// always on a public one, asked once for each token on a private one.
    ///
    /// # Errors
    ///
    /// Realtime's word for why it may not.
    async fn may_say(&mut self, topic: &str, keeps: bool) -> Result<(), &'static str> {
        let Some(channel) = self.channels.get(topic) else { return Err("unauthorized") };
        if !channel.private {
            return Ok(());
        }
        let mut rights = channel.rights;
        let mut asked: Vec<&str> = Vec::new();
        if rights.says.is_none() {
            asked.push("broadcast");
        }
        if keeps && rights.keeps.is_none() {
            asked.push("persistence");
        }
        if !asked.is_empty() {
            let (_, write) = authorize(&self.context, &channel.claims, &channel.sub_topic, &self.headers, &[], &asked)
                .await
                .map_err(|error| {
                    tracing::warn!(%error, topic, "realtime : the policies of a broadcast could not be asked");
                    word_of(&error)
                })?;
            for (name, allowed) in asked.into_iter().zip(write.into_iter().chain(std::iter::repeat(false))) {
                if name == "broadcast" {
                    rights.says = Some(allowed);
                } else {
                    rights.keeps = Some(allowed);
                }
            }
            if let Some(channel) = self.channels.get_mut(topic) {
                channel.rights = rights;
            }
        }
        if rights.says == Some(true) { Ok(()) } else { Err("unauthorized") }
    }

    /// A broadcast in a text message : to the other clients of the channel, its fields in order.
    async fn broadcast(&mut self, push: Push) {
        if let Err(word) = self.may_say(&push.topic, false).await {
            return self.not_said(&push, word);
        }
        let Some(channel) = self.channels.get(&push.topic) else { return };
        let (private, ack, except) = (channel.private, channel.ack, (!channel.hears_itself).then_some(self.id));
        let payload = frames::sorted(&push.payload).to_string();
        self.context.realtime.to_topic(&push.topic, private, except, |member| {
            Some(Out::Text(frames::text(member.vsn, None, None, &push.topic, "broadcast", &payload)))
        });
        self.context.realtime.publish(Remote::Broadcast { topic: push.topic.clone(), private, payload });
        if ack {
            self.reply(&push, "ok", "{}");
        }
    }

    /// Whether the client may tell that it is there, asked once for each token on a private channel ; whether it sees who is
    /// there, when that was not asked yet.
    async fn may_track(&mut self, topic: &str) -> bool {
        let Some(channel) = self.channels.get(topic) else { return false };
        if !channel.private {
            return true;
        }
        let mut rights = channel.rights;
        if rights.tracks.is_none() {
            let read: &[&str] = if rights.sees.is_none() { &["presence"] } else { &[] };
            let asked =
                authorize(&self.context, &channel.claims, &channel.sub_topic, &self.headers, read, &["presence"]).await;
            let Ok((read, write)) = asked.inspect_err(|error| {
                tracing::warn!(%error, topic, "realtime : the policies of presence could not be asked");
            }) else {
                return false;
            };
            rights.tracks = Some(write.first() == Some(&true));
            rights.sees = rights.sees.or(Some(read.first() == Some(&true)));
            if let Some(channel) = self.channels.get_mut(topic) {
                channel.rights = rights;
            }
        }
        rights.tracks == Some(true)
    }

    async fn presence(&mut self, push: Push) {
        let topic = push.topic.as_str();
        let Some(event) = push.payload.get("event") else { return self.reply(&push, "ok", "{}") };
        match event.as_str().unwrap_or_default().to_ascii_lowercase().as_str() {
            "track" => {
                if !self.may_track(topic).await {
                    return self.reply(&push, "error", "{}");
                }
                let state = match push.payload.get("payload") {
                    None => Map::new(),
                    Some(Value::Object(state)) => state.clone(),
                    Some(_) => {
                        return self.reply(&push, "error", r#"{"reason":"Presence track payload must be a map"}"#);
                    }
                };
                let Some(channel) = self.channels.get_mut(topic) else { return };
                if channel.tracked.as_ref() == Some(&state) {
                    return self.reply(&push, "ok", "{}");
                }
                let (private, first) = (channel.private, !channel.presence_on);
                let sees = channel.rights.sees != Some(false);
                channel.presence_on = true;
                channel.tracked = Some(state.clone());
                let (key, join_ref) = (channel.presence_key.clone(), channel.join_ref.clone());
                let context = Arc::clone(&self.context);
                let hub = &context.realtime;
                let (joins, leaves) = hub.track(topic, private, self.id, &key, state);
                self.reply(&push, "ok", "{}");
                // A client which did not ask for presence when it joined is told the whole of it once it tracks.
                if first && sees {
                    hub.change(self.id, topic, |member| member.presence = true);
                    let state = hub.presence_state_of_all(topic, private).await;
                    self.say(join_ref.as_deref(), None, topic, "presence_state", &state);
                }
                hub.presence_changed(topic, private, &joins, &leaves);
            }
            "untrack" => {
                let Some(channel) = self.channels.get_mut(topic) else { return };
                channel.tracked = None;
                let private = channel.private;
                let leaves = self.context.realtime.untrack(topic, private, self.id);
                self.reply(&push, "ok", "{}");
                if let Some(leaves) = leaves {
                    self.context.realtime.presence_changed(topic, private, &json!({}), &leaves);
                }
            }
            _ => self.reply(&push, "error", "{}"),
        }
    }
}

/// A broadcast of one message, as each client of a serializer gets it.
pub(super) fn said(vsn: Vsn, topic: &str, event: &str, json: bool, payload: &[u8]) -> Option<Out> {
    binary_broadcast(vsn, topic, event, b"", json, payload)
}
