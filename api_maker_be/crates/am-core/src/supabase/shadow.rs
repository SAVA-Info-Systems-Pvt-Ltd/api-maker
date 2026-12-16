//! Shadow mode : while an app still runs on Supabase, its client (`API_MAKER_SHADOW=1`) sends each read to the engine
//! too, and tells the engine what differed (`POST /am/v1/shadow`). The engine keeps them in `api_maker/.run/shadow.log`
//! (a JSON object a line, the newest last, at most a few MiB : the oldest half goes first) ; the page Shadow mode of the
//! panel lists them.
//!
//! Only a client of this machine may write there (a loopback address, or the token of the local channel).

use std::io::Write as _;
use std::path::PathBuf;

use bytes::Bytes;
use serde_json::{Map, Value, json};

use super::{Asked, Context, Reply};

/// The path a client posts a difference to.
pub const PATH: &str = "/am/v1/shadow";
/// The most bytes the log keeps.
const MOST_BYTES: u64 = 4 * 1024 * 1024;
/// The most bytes of one difference.
const MOST_ENTRY: usize = 64 * 1024;

/// The log of a project.
fn log_of(context: &Context) -> PathBuf {
    context.folder.join(".run").join("shadow.log")
}

fn answer(status: u16, body: &Value) -> Reply {
    Reply::json(status, body)
}

/// `POST /am/v1/shadow` : a difference a client saw, kept.
#[must_use]
pub fn handle(context: &Context, asked: &Asked) -> Reply {
    if asked.method != "POST" {
        return answer(405, &json!({ "message": "POST a difference" }));
    }
    let local = asked.remote.is_loopback() || asked.header("x-am-local-token") == Some(context.local.token.as_str());
    if !local {
        return answer(403, &json!({ "message": "Only a client of this machine tells the differences it saw" }));
    }
    if asked.body.len() > MOST_ENTRY {
        return answer(413, &json!({ "message": "A difference is at most 64 KiB" }));
    }
    let Ok(Value::Object(said)) = serde_json::from_slice::<Value>(&asked.body) else {
        return answer(400, &json!({ "message": "A difference is a JSON object" }));
    };
    let mut entry = Map::new();
    entry.insert("at".to_owned(), json!(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)));
    for key in ["method", "path", "query", "status", "difference", "supabase", "engine", "role"] {
        if let Some(value) = said.get(key) {
            entry.insert(key.to_owned(), value.clone());
        }
    }
    match keep(context, &Value::Object(entry)) {
        Ok(()) => Reply { status: 204, headers: Vec::new(), body: Bytes::new() },
        Err(error) => answer(500, &json!({ "message": format!("The difference could not be kept : {error}") })),
    }
}

/// Adds an entry to the log, the oldest half dropped when it is too large.
fn keep(context: &Context, entry: &Value) -> std::io::Result<()> {
    let path = log_of(context);
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    if std::fs::metadata(&path).is_ok_and(|found| found.len() > MOST_BYTES) {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let lines: Vec<&str> = text.lines().collect();
        let kept = lines[lines.len() / 2..].join("\n");
        std::fs::write(&path, format!("{kept}\n"))?;
    }
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&path)?;
    writeln!(file, "{entry}")
}

/// The differences kept, the newest first, at most `most`.
#[must_use]
pub fn entries(context: &Context, most: usize) -> (Vec<Value>, usize) {
    let text = std::fs::read_to_string(log_of(context)).unwrap_or_default();
    let all: Vec<Value> = text.lines().filter_map(|line| serde_json::from_str(line).ok()).collect();
    let total = all.len();
    (all.into_iter().rev().take(most).collect(), total)
}

/// Forgets every difference.
///
/// # Errors
///
/// When the log can not be removed.
pub fn clear(context: &Context) -> std::io::Result<()> {
    match std::fs::remove_file(log_of(context)) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context() -> (tempfile::TempDir, Context) {
        let folder = tempfile::tempdir().unwrap();
        let own = folder.path().join("api_maker");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(
            own.join("config.toml"),
            "[project]\nname = \"s\"\n\n[db]\nurl = \"postgresql://u:p@127.0.0.1:1/p\"\n",
        )
        .unwrap();
        let context = Context::of_folder(&own, &|_| None).unwrap();
        (folder, context)
    }

    fn asked(remote: [u8; 4], body: &str, token: Option<&str>) -> Asked {
        Asked {
            method: "POST".to_owned(),
            path: PATH.to_owned(),
            query: String::new(),
            headers: token.map(|token| vec![("x-am-local-token".to_owned(), token.to_owned())]).unwrap_or_default(),
            body: Bytes::from(body.to_owned()),
            remote: std::net::IpAddr::from(remote),
        }
    }

    #[test]
    fn a_difference_is_kept_from_this_machine_only() {
        let (_folder, context) = context();
        let said = r#"{"method":"GET","path":"/rest/v1/tasks","query":"select=*","status":{"supabase":200,"engine":200},"difference":"$[0].title","secret":"dropped"}"#;
        assert_eq!(handle(&context, &asked([127, 0, 0, 1], said, None)).status, 204);
        assert_eq!(handle(&context, &asked([10, 0, 0, 9], said, None)).status, 403);
        let token = context.local.token.clone();
        assert_eq!(handle(&context, &asked([10, 0, 0, 9], said, Some(&token))).status, 204, "the local channel");
        assert_eq!(handle(&context, &asked([127, 0, 0, 1], "[1]", None)).status, 400);
        let (listed, total) = entries(&context, 10);
        assert_eq!(total, 2);
        assert_eq!(listed[0]["difference"], json!("$[0].title"));
        assert!(listed[0].get("secret").is_none(), "only what a difference says");
        assert!(listed[0]["at"].is_string());
        clear(&context).unwrap();
        assert_eq!(entries(&context, 10).1, 0);
        clear(&context).unwrap();
    }

    #[test]
    fn the_log_keeps_its_newest_half_when_it_is_too_large() {
        let (_folder, context) = context();
        let path = log_of(&context);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let line = format!("{}\n", json!({ "path": "x".repeat(1000) }));
        std::fs::write(&path, line.repeat(5000)).unwrap();
        keep(&context, &json!({ "path": "newest" })).unwrap();
        let (listed, total) = entries(&context, 1);
        assert!(total < 3000, "{total}");
        assert_eq!(listed[0]["path"], json!("newest"));
    }
}
