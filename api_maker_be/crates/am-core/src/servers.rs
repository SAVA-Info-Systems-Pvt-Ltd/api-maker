//! The servers of an installation.
//!
//! An installation is one server or several, and every server runs one process of API Maker, which uses all the
//! processors of its machine. Each server says on the Redis of the installation that it is there, every few
//! seconds ([`start`]) : a sorted set of the ids of the servers, by when each was heard last ([`SERVERS`]), and what
//! each server is ([`Server`], under [`info_key`], gone on its own when the server stops beating). From that every
//! server knows who is there ([`live`]) : the schedulers are spread over the servers that way, the questions asked
//! of every server wait for that many answers, and the admin panel lists the servers.
//!
//! Without Redis a server is alone : it knows itself only.

use std::sync::Arc;
use std::time::Duration;

use bson::{Document, doc};

use crate::app::App;

/// The servers which said that they are there, by when they said it last (milliseconds since 1970).
pub const SERVERS: &str = "AM:important:servers";
/// What a server is, under its id : JSON, kept a while after the server stopped beating.
const INFO_PREFIX: &str = "AM:important:server:";
/// How often a server says that it is there.
pub const BEAT: Duration = Duration::from_secs(5);
/// A server which was not heard for this long is gone.
pub const GONE_AFTER: Duration = Duration::from_secs(15);
/// What a server is stays this long after its last beat.
const INFO_SECONDS: u64 = 60;
/// Servers not heard for this long are taken out of the set.
const FORGOTTEN_AFTER: Duration = Duration::from_secs(10 * 60);

/// The key what a server is is kept under.
#[must_use]
pub fn info_key(id: &str) -> String {
    format!("{INFO_PREFIX}{id}")
}

/// One server of the installation, as it says itself.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Server {
    /// What tells the server from the others, the same after a restart : `uniqueServerId` of the settings, else
    /// the name of the machine and the port.
    pub id: String,
    /// The name the settings give the server (`serverName`), else the name of the machine.
    pub name: String,
    /// Where the server is reached from the inside (`http://10.0.0.5:48246`).
    pub address: String,
    /// The version of API Maker it runs.
    pub version: String,
    /// When the process started, in milliseconds since 1970.
    pub started_at: i64,
    /// The threads the process works with : the processors of its machine.
    pub threads: u64,
    /// The id of this run of the process : another one after a restart.
    pub process: String,
    /// How long a sandbox nothing used stays on the server when its account says nothing
    /// (`sandbox.removeSandboxInactiveSinceMinutes`), in seconds : 0 never. `None` for a server which does not say it.
    pub sandbox_idle_seconds: Option<u64>,
    /// The memory of its machine, in MB : what the sandboxes of all accounts share there. `None` for a server which does
    /// not say it.
    pub memory_mb: Option<u64>,
}

impl Server {
    /// This server, from the settings of its process.
    #[must_use]
    pub fn this(settings: &am_settings::Settings) -> Self {
        let host = &crate::machine::facts().host_name;
        let port = settings.am.port;
        let named = settings.identity.unique_server_id.trim();
        // Every server of an installation is given the same `.env` in many installations : the name of the machine
        // and the port tell servers apart where the settings do not.
        let id = if named.is_empty() || named == "SERVER_ID" { format!("{host}:{port}") } else { named.to_owned() };
        let name =
            if settings.am.server_name.trim().is_empty() { host.clone() } else { settings.am.server_name.clone() };
        let idle = crate::sandbox_env::idle_of_minutes(settings.am.sandbox.remove_sandbox_inactive_since_minutes);
        Self {
            id,
            name,
            address: settings.internal.be_protocol_host_port.clone(),
            version: settings.am.version.clone(),
            started_at: crate::instance::now_millis(),
            threads: u64::try_from(am_settings::machine_cores()).unwrap_or(1),
            process: settings.identity.unique_process_id.clone(),
            sandbox_idle_seconds: Some(if idle == Duration::MAX { 0 } else { idle.as_secs() }),
            memory_mb: Some(crate::machine::facts().total_memory / (1024 * 1024)).filter(|mb| *mb > 0),
        }
    }

    /// The server as JSON, as it is kept on Redis.
    #[must_use]
    pub fn to_json(&self) -> String {
        am_value::json::document_to_string(&self.to_document())
    }

    /// The server as a document : what the admin panel is answered with.
    #[must_use]
    pub fn to_document(&self) -> Document {
        let mut document = doc! {
            "id": &self.id,
            "name": &self.name,
            "address": &self.address,
            "version": &self.version,
            "startedAt": self.started_at,
            "threads": i64::try_from(self.threads).unwrap_or(i64::MAX),
            "process": &self.process,
        };
        if let Some(seconds) = self.sandbox_idle_seconds {
            document.insert("sandboxIdleSeconds", i64::try_from(seconds).unwrap_or(i64::MAX));
        }
        if let Some(mb) = self.memory_mb {
            document.insert("memoryMb", i64::try_from(mb).unwrap_or(i64::MAX));
        }
        document
    }

    /// A server as it was kept on Redis. `None` for what is no server.
    #[must_use]
    pub fn of_json(text: &str) -> Option<Self> {
        let Ok(bson::Bson::Document(kept)) = am_value::json::parse(text) else { return None };
        let text = |name: &str| kept.get_str(name).unwrap_or_default().to_owned();
        let number = |name: &str| kept.get(name).and_then(am_value::js::value::as_number).unwrap_or(0.0);
        let id = text("id");
        if id.is_empty() {
            return None;
        }
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a time and a count which fit")]
        Some(Self {
            id,
            name: text("name"),
            address: text("address"),
            version: text("version"),
            started_at: number("startedAt") as i64,
            threads: number("threads").max(0.0) as u64,
            process: text("process"),
            sandbox_idle_seconds: kept
                .get("sandboxIdleSeconds")
                .and_then(am_value::js::value::as_number)
                .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
                .map(|seconds| seconds as u64),
            memory_mb: Some(number("memoryMb")).filter(|mb| mb.is_finite() && *mb >= 1.0).map(|mb| mb as u64),
        })
    }
}

/// Says that this server is there, now and every [`BEAT`], for as long as the process runs. Servers which were
/// not heard for long are taken out of the set on the way.
pub fn start(app: &Arc<App>) {
    let state = Arc::downgrade(app);
    crate::background::forever("the beat which says this server is there", move || {
        let state = state.clone();
        async move {
            let mut every = tokio::time::interval(BEAT);
            every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                every.tick().await;
                let Some(app) = state.upgrade() else { return };
                beat(&app).await;
            }
        }
    });
}

/// One beat : the time of this server in the set, what it is under its key.
async fn beat(app: &App) {
    let Some(mut connection) = app.events.connection().await else { return };
    let now = crate::instance::now_millis();
    let forgotten = now - i64::try_from(FORGOTTEN_AFTER.as_millis()).unwrap_or(i64::MAX);
    let me = &app.server;
    let done: redis::RedisResult<()> = redis::pipe()
        .cmd("ZADD")
        .arg(SERVERS)
        .arg(now)
        .arg(&me.id)
        .ignore()
        .cmd("SET")
        .arg(info_key(&me.id))
        .arg(me.to_json())
        .arg("EX")
        .arg(INFO_SECONDS)
        .ignore()
        .cmd("ZREMRANGEBYSCORE")
        .arg(SERVERS)
        .arg("-inf")
        .arg(forgotten)
        .ignore()
        .query_async(&mut connection)
        .await;
    if let Err(error) = done {
        tracing::warn!(%error, "this server could not say on Redis that it is there");
    }
}

/// This server leaves the installation : the process stops. The others know at once, not after [`GONE_AFTER`].
pub async fn leave(app: &App) {
    let Some(mut connection) = app.events.connection().await else { return };
    let me = &app.server.id;
    let _: redis::RedisResult<()> = redis::pipe()
        .cmd("ZREM")
        .arg(SERVERS)
        .arg(me)
        .ignore()
        .cmd("DEL")
        .arg(info_key(me))
        .ignore()
        .query_async(&mut connection)
        .await;
}

/// The ids of the servers which are there, sorted, this one always among them.
pub async fn live_ids(app: &App) -> Vec<String> {
    let me = app.server.id.clone();
    let Some(mut connection) = app.events.connection().await else { return vec![me] };
    let since = crate::instance::now_millis() - i64::try_from(GONE_AFTER.as_millis()).unwrap_or(i64::MAX);
    let found: redis::RedisResult<Vec<String>> =
        redis::cmd("ZRANGEBYSCORE").arg(SERVERS).arg(since).arg("+inf").query_async(&mut connection).await;
    let mut ids = found.unwrap_or_default();
    if !ids.contains(&me) {
        ids.push(me);
    }
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// The first server of an installation : the one which runs the longest, among the servers which are there. What
/// lives on one server of the installation (the repositories checked out of the people) goes to it, as the runs of
/// `x-am-run-in-sandbox: 1` go to the oldest sandbox. A server which never said when it started comes last ; the ids
/// part servers which started at the same moment.
#[must_use]
pub fn first_of(live: &[Server]) -> Option<&Server> {
    live.iter().min_by(|a, b| {
        let started = |server: &Server| if server.started_at > 0 { server.started_at } else { i64::MAX };
        started(a).cmp(&started(b)).then_with(|| a.id.cmp(&b.id))
    })
}

/// The servers which are there, sorted by their ids, with what each says it is. A server which beat but whose
/// description is not there (yet) is known by its id only.
pub async fn live(app: &App) -> Vec<Server> {
    let ids = live_ids(app).await;
    let keys: Vec<String> = ids.iter().map(|id| info_key(id)).collect();
    let described = crate::kv::values(app, &keys).await;
    ids.into_iter()
        .zip(described.into_iter().chain(std::iter::repeat(None)))
        .map(|(id, text)| {
            if id == app.server.id {
                return app.server.clone();
            }
            text.as_deref().and_then(Server::of_json).unwrap_or(Server { id, ..Server::default() })
        })
        .collect()
}

/// The channel the servers ask each other questions on (`AM_NODE_INFORMATION`).
const QUESTIONS: &str = "AM_NODE_INFORMATION";
/// How long a server may take to answer a question once it was asked : its answer is dropped after that.
const ANSWER_PATIENCE: Duration = Duration::from_secs(10);

/// What a server can be asked by the others ([`ask_others`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Question {
    /// What the server is, and what it holds for an account (`SHARE_NODE_INFORMATION_REQUEST`).
    Information,
    /// Work one server does for another, on its own machine : the log of its process ([`crate::server_ops`]).
    Operation,
}

impl Question {
    /// The name of the question on the channel.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Information => "SHARE_NODE_INFORMATION_REQUEST",
            Self::Operation => "SERVER_OPERATION",
        }
    }

    /// How long the server asked may take to answer.
    #[must_use]
    pub fn patience(self) -> Duration {
        ANSWER_PATIENCE
    }

    /// The question of a name.
    #[must_use]
    pub fn of_name(name: &str) -> Option<Self> {
        [Self::Information, Self::Operation].into_iter().find(|question| question.name() == name)
    }
}

/// Asks every other server which is there a question, and gives their answers with how many servers were asked.
/// The answers are given once every server answered, or when `wait` is over. A server alone answers itself : it
/// asks nobody.
pub async fn ask_others(
    app: &App,
    question: Question,
    data: serde_json::Value,
    wait: Duration,
) -> (usize, Vec<serde_json::Value>) {
    use futures_util::StreamExt as _;

    let others = live_ids(app).await.into_iter().filter(|id| *id != app.server.id).count();
    if others == 0 {
        return (0, Vec::new());
    }
    let Some(mut pubsub) = app.events.pubsub().await else { return (others, Vec::new()) };
    let Some(mut connection) = app.events.connection().await else { return (others, Vec::new()) };
    // The answers come on a channel of this question alone.
    let channel = uuid::Uuid::new_v4().to_string();
    if pubsub.subscribe(&channel).await.is_err() {
        return (others, Vec::new());
    }
    let asked = serde_json::json!({ "_id": channel, "type": question.name(), "data": data, "from": app.server.id });
    let sent: redis::RedisResult<i64> =
        redis::cmd("PUBLISH").arg(QUESTIONS).arg(asked.to_string()).query_async(&mut connection).await;
    if sent.is_err() {
        return (others, Vec::new());
    }
    let mut answers = Vec::with_capacity(others);
    let mut messages = pubsub.into_on_message();
    let deadline = tokio::time::Instant::now() + wait;
    while let Ok(Some(message)) = tokio::time::timeout_at(deadline, messages.next()).await {
        let Ok(text) = message.get_payload::<String>() else { continue };
        let Ok(serde_json::Value::Object(mut answer)) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        answers.push(answer.remove("data").unwrap_or(serde_json::Value::Null));
        if answers.len() >= others {
            break;
        }
    }
    (others, answers)
}

/// Asks one other server a question, and gives its answer, `None` when it did not answer within `wait`. Only that server
/// answers : the question names it (`to`).
pub async fn ask_server(
    app: &App,
    server: &str,
    question: Question,
    data: serde_json::Value,
    wait: Duration,
) -> Option<serde_json::Value> {
    use futures_util::StreamExt as _;

    let mut pubsub = app.events.pubsub().await?;
    let mut connection = app.events.connection().await?;
    let channel = uuid::Uuid::new_v4().to_string();
    pubsub.subscribe(&channel).await.ok()?;
    let asked = serde_json::json!({ "_id": channel, "type": question.name(), "data": data, "from": app.server.id, "to": server });
    let sent: redis::RedisResult<i64> =
        redis::cmd("PUBLISH").arg(QUESTIONS).arg(asked.to_string()).query_async(&mut connection).await;
    sent.ok()?;
    let mut messages = pubsub.into_on_message();
    let deadline = tokio::time::Instant::now() + wait;
    while let Ok(Some(message)) = tokio::time::timeout_at(deadline, messages.next()).await {
        let Ok(text) = message.get_payload::<String>() else { continue };
        if let Ok(serde_json::Value::Object(mut answer)) = serde_json::from_str::<serde_json::Value>(&text) {
            return Some(answer.remove("data").unwrap_or(serde_json::Value::Null));
        }
    }
    None
}

/// Answers the questions the other servers ask ([`ask_others`], [`ask_server`]), for as long as the process runs.
pub fn answer_questions(app: &Arc<App>) {
    use futures_util::StreamExt as _;

    let state = Arc::downgrade(app);
    crate::background::forever("the answers to the questions of the other servers", move || {
        let state = state.clone();
        async move {
            loop {
                let Some(app) = state.upgrade() else { return };
                let subscribed = app.events.subscribe(&[QUESTIONS]).await;
                drop(app);
                if let Some(mut messages) = subscribed {
                    while let Some(message) = messages.next().await {
                        let Some(app) = state.upgrade() else { return };
                        let Ok(text) = message.get_payload::<String>() else { continue };
                        let Ok(serde_json::Value::Object(asked)) = serde_json::from_str::<serde_json::Value>(&text)
                        else {
                            continue;
                        };
                        let text_of =
                            |name: &str| asked.get(name).and_then(serde_json::Value::as_str).map(str::to_owned);
                        // A server answers the others : what it asked itself, it answers on its own. A question for another
                        // server is not its own.
                        if text_of("from").as_deref() == Some(app.server.id.as_str()) {
                            continue;
                        }
                        if text_of("to").is_some_and(|to| to != app.server.id) {
                            continue;
                        }
                        let (Some(channel), Some(question)) =
                            (text_of("_id"), text_of("type").as_deref().and_then(Question::of_name))
                        else {
                            continue;
                        };
                        let data = asked.get("data").cloned().unwrap_or(serde_json::Value::Null);
                        tokio::spawn(async move {
                            let answered =
                                tokio::time::timeout(question.patience(), answer_of(&app, question, &data)).await;
                            let Ok(answer) = answered else { return };
                            let from = serde_json::Value::String(app.server.id.clone());
                            app.events.publish(&channel, &format!(r#"{{"data":{answer},"from":{from}}}"#)).await;
                        });
                    }
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }
    });
}

/// What this server answers a question with, as JSON.
async fn answer_of(app: &Arc<App>, question: Question, data: &serde_json::Value) -> String {
    let text = |name: &str| {
        data.get(name).and_then(serde_json::Value::as_str).filter(|text| !text.is_empty()).map(str::to_owned)
    };
    let document = match question {
        Question::Information => crate::nodes::this_server(app, text("userId").as_deref()).await,
        Question::Operation => crate::server_ops::run_here(app, &am_value::json5::from_json(data.clone())).await,
    };
    am_value::json::document_to_string(&document)
}

/// What servers are, by their ids, as they described themselves; the ones which did not are left out.
pub async fn described(app: &App, ids: &[String]) -> crate::FastMap<String, Server> {
    let keys: Vec<String> = ids.iter().map(|id| info_key(id)).collect();
    let texts = crate::kv::values(app, &keys).await;
    texts
        .into_iter()
        .flatten()
        .filter_map(|text| Server::of_json(&text))
        .map(|server| (server.id.clone(), server))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_is_kept_as_json_and_read_back() {
        let server = Server {
            id: "machine-1:48246".to_owned(),
            name: "server1".to_owned(),
            address: "http://10.0.0.5:48246".to_owned(),
            version: "3.4.0".to_owned(),
            started_at: 1_791_300_000_000,
            threads: 8,
            process: "p-1".to_owned(),
            sandbox_idle_seconds: Some(300),
            memory_mb: Some(16_384),
        };
        assert_eq!(Server::of_json(&server.to_json()), Some(server.clone()));
        // A server which keeps its idle sandboxes says 0 ; one of an older version says nothing.
        let keeps = Server { sandbox_idle_seconds: Some(0), ..server.clone() };
        assert_eq!(Server::of_json(&keeps.to_json()), Some(keeps));
        let older = Server { sandbox_idle_seconds: None, memory_mb: None, ..server };
        assert!(!older.to_json().contains("sandboxIdleSeconds") && !older.to_json().contains("memoryMb"));
        assert_eq!(Server::of_json(&older.to_json()), Some(older));
        // What is no server.
        assert_eq!(Server::of_json("{}"), None);
        assert_eq!(Server::of_json("[]"), None);
        assert_eq!(Server::of_json("nope"), None);
        // A server which says less is still one.
        let short = Server::of_json(r#"{"id":"x"}"#).expect("a server");
        assert_eq!((short.id.as_str(), short.threads, short.started_at, short.sandbox_idle_seconds), ("x", 0, 0, None));
        assert_eq!(info_key("x"), "AM:important:server:x");
    }

    #[test]
    fn a_question_is_known_by_its_name() {
        for question in [Question::Information, Question::Operation] {
            assert_eq!(Question::of_name(question.name()), Some(question));
        }
        assert_eq!(Question::of_name("RESTART"), None);
    }

    #[test]
    fn the_first_server_is_the_one_which_runs_the_longest() {
        let server = |id: &str, started_at: i64| Server { id: id.to_owned(), started_at, ..Server::default() };
        let live = [server("b", 300), server("a", 200), server("c", 200), server("d", 0)];
        assert_eq!(first_of(&live).map(|first| first.id.as_str()), Some("a"));
        // A server which never said when it started comes after the ones which did.
        assert_eq!(first_of(&[server("z", 0), server("y", 5)]).map(|first| first.id.as_str()), Some("y"));
        assert_eq!(first_of(&[]), None);
    }
}
