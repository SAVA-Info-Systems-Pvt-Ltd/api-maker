//! `/auth/v1` against what GoTrue 2.200 answered : sign-ups, codes by mail and by SMS, changes of an address, the hooks of
//! a project and everything they may answer, asked of GoTrue by `testdata/gotrue/record.mjs` and asked here of the engine.
//! What the hooks are sent is compared too. The test needs a database with Supabase's schemas (`AM_TEST_SUPABASE_DB`).

use std::collections::BTreeMap;
use std::sync::Arc;

use bytes::Bytes;
use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::{Value, json};

use super::*;

const RECORDED: &str = include_str!("../testdata/gotrue/flows.json");
/// The secret of the hooks of the recording.
const HOOK_SECRET: &[u8] = b"sample-hook-secret-not-real-0123";

#[derive(Debug, Deserialize)]
struct Recorded {
    sql: String,
    scenarios: Vec<Scenario>,
}

#[derive(Debug, Deserialize)]
struct Scenario {
    name: String,
    /// The settings of the project (`config.toml`).
    config: String,
    steps: Vec<Step>,
}

#[derive(Debug, Deserialize)]
struct Step {
    name: String,
    method: String,
    path: String,
    #[serde(default)]
    body: Value,
    /// The fields of a form, in the place of a JSON body.
    #[serde(default)]
    form: Option<BTreeMap<String, String>>,
    /// Headers which come besides.
    #[serde(default)]
    headers: BTreeMap<String, String>,
    /// Its token comes alone, without a key of the project : a program has none.
    #[serde(default)]
    bare: bool,
    /// Whose token comes with it : `service`, a session taken before, `nobody` (no token at all) ; else the anonymous key.
    #[serde(rename = "as")]
    caller: Option<String>,
    /// What is kept for the next steps, and where it is found.
    #[serde(default)]
    take: BTreeMap<String, String>,
    /// What the hooks answer.
    #[serde(default)]
    hooks: BTreeMap<String, Value>,
    answer: Answered,
    heard: Vec<Heard>,
}

#[derive(Debug, Deserialize)]
struct Answered {
    status: u16,
    code: Option<String>,
    location: Option<String>,
    body: Value,
    /// What the tokens of a program claim, by their names.
    #[serde(default)]
    claims: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Deserialize)]
struct Heard {
    name: String,
    body: Value,
}

/// Where the engine answers another way : the step, the place (all of it when it is empty), and why.
const ELSEWHERE: &[(&str, &str, &str)] = &[
    ("sign up by phone", ".body.user.confirmed_at", "the user as the database holds it, with the column it makes"),
    ("an SMS : another address", "", "the codes of people go to the address of the settings, to no other one"),
    (
        "a phone which is none",
        ".heard[0].body.user.confirmation_sent_at",
        "the same number at every run : as for every number, it is told from its second code on",
    ),
];

/// The server of the hooks : it answers as a step says, and keeps what it was sent.
#[derive(Default)]
struct HookServer {
    says: Mutex<BTreeMap<String, Value>>,
    heard: Mutex<Vec<Heard>>,
    /// The calls whose signature is not the one of their body.
    unsigned: Mutex<Vec<String>>,
}

impl HookServer {
    async fn start() -> (Arc<Self>, String) {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let server = Arc::new(Self::default());
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let address = socket.local_addr().expect("an address").to_string();
        let shared = Arc::clone(&server);
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = socket.accept().await {
                let server = Arc::clone(&shared);
                tokio::spawn(async move {
                    let mut read = Vec::new();
                    let (head, body) = loop {
                        let mut buffer = [0_u8; 8192];
                        let Ok(count @ 1..) = stream.read(&mut buffer).await else { return };
                        read.extend_from_slice(&buffer[..count]);
                        let Some(end) = read.windows(4).position(|window| window == b"\r\n\r\n") else { continue };
                        let head = String::from_utf8_lossy(&read[..end]).to_ascii_lowercase();
                        let length =
                            header_of(&head, "content-length").and_then(|length| length.parse().ok()).unwrap_or(0);
                        if read.len() >= end + 4 + length {
                            break (head, read[end + 4..end + 4 + length].to_vec());
                        }
                    };
                    let (status, headers, said) = server.answer(&head, &body).await;
                    if status == 0 {
                        return;
                    }
                    let mut reply =
                        format!("HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n", said.len());
                    for (name, value) in headers {
                        reply.push_str(&format!("{name}: {value}\r\n"));
                    }
                    reply.push_str("\r\n");
                    reply.push_str(&said);
                    let _ = stream.write_all(reply.as_bytes()).await;
                });
            }
        });
        (server, address)
    }

    /// Its answer to a call : status 0 is a connection which ends without one.
    async fn answer(&self, head: &str, body: &[u8]) -> (u16, Vec<(String, String)>, String) {
        let name = head.split(' ').nth(1).unwrap_or_default().trim_start_matches('/').to_owned();
        let sent: Value = serde_json::from_slice(body).expect("a hook is sent JSON");
        // Signed as Standard Webhooks says, with the bytes which were sent. The head was read in small letters : so is the
        // signature.
        let (id, timestamp) = (header_of(head, "webhook-id"), header_of(head, "webhook-timestamp"));
        let at = timestamp.and_then(|at| at.parse::<i64>().ok()).unwrap_or_default();
        let wanted =
            hooks::signature(&[HOOK_SECRET.to_vec()], id.unwrap_or_default(), at, &String::from_utf8_lossy(body));
        let fresh = (chrono::Utc::now().timestamp() - at).abs() < 60;
        if header_of(head, "webhook-signature") != Some(wanted.to_ascii_lowercase().as_str()) || !fresh {
            self.unsigned.lock().push(name.clone());
        }
        self.heard.lock().push(Heard { name: name.clone(), body: sent.clone() });
        let json = vec![("content-type".to_owned(), "application/json".to_owned())];
        let Some(said) = self.says.lock().get(&name).cloned() else { return (200, json, "{}".to_owned()) };
        if said == "add" {
            let mut claims = sent["claims"].clone();
            claims["plan"] = json!("gold");
            return (200, json, json!({ "claims": claims }).to_string());
        }
        if let Some(delay) = said["delay"].as_u64() {
            tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
        }
        if said["cut"] == json!(true) {
            return (0, Vec::new(), String::new());
        }
        let headers = said["headers"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(name, value)| Some((name.clone(), value.as_str()?.to_owned())))
            .collect();
        let status = said["status"].as_u64().and_then(|status| u16::try_from(status).ok()).unwrap_or(200);
        (status, headers, said["body"].as_str().unwrap_or_default().to_owned())
    }
}

fn header_of<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(found, _)| *found == name)
        .map(|(_, value)| value.trim())
}

/// A text with what was taken in the place of its `{{names}}` : `{{back.code}}` is a value of the query of an address
/// which was taken, `{{basic:id:secret}}` the header of two names.
fn filled(text: &str, kept: &BTreeMap<String, String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("{{") {
        let (said, after) = after.split_once("}}").expect("a name ends");
        let taken = |name: &str| kept.get(name).unwrap_or_else(|| panic!("nothing was taken as {name}")).clone();
        out.push_str(before);
        out.push_str(&if let Some(pair) = said.strip_prefix("basic:") {
            use base64::Engine as _;
            let pair: Vec<String> = pair.split(':').map(taken).collect();
            format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(pair.join(":")))
        } else if let Some((name, part)) = said.split_once('.') {
            query_in(&taken(name)).get(part).cloned().unwrap_or_default()
        } else {
            taken(said)
        });
        rest = after;
    }
    out + rest
}

/// The values of the query of an address.
fn query_in(address: &str) -> BTreeMap<String, String> {
    let query = address.split_once('?').map_or("", |(_, query)| query.split('#').next().unwrap_or_default());
    am_supabase::rest::parse::pairs(query).into_iter().collect()
}

/// The methods of a session (`amr`) by their names : they are told by the second each was used in, the latest first, and two
/// of one second or of two depends on the run.
fn methods_in_order(mut value: Value) -> Value {
    match &mut value {
        Value::Array(listed) => listed.iter_mut().for_each(|one| *one = methods_in_order(one.take())),
        Value::Object(object) => {
            for (name, one) in object.iter_mut() {
                *one = methods_in_order(one.take());
                if let (true, Value::Array(methods)) = (name == "amr", one) {
                    methods.sort_by_key(|entry| entry["method"].to_string());
                }
            }
        }
        _ => {}
    }
    value
}

/// What is new at every run, as its kind : the same as `kind` of `record.mjs`.
fn same_kind(value: &Value, name: &str, places: &[(&str, &str)]) -> Value {
    match value {
        Value::Array(listed) => listed.iter().map(|one| same_kind(one, name, places)).collect(),
        Value::Object(object) => object
            .iter()
            // What the engine tells more than GoTrue : the id of a message of the catcher, the messages ready to be sent.
            .filter(|(name, _)| !matches!(name.as_str(), "message_id" | "mails" | "text"))
            .map(|(name, one)| (name.clone(), same_kind(one, name, places)))
            .collect::<Map<_, _>>()
            .into(),
        Value::Number(_) if matches!(name, "iat" | "exp" | "expires_at" | "timestamp" | "auth_time" | "updated_at") => {
            json!("<number>")
        }
        Value::String(text) if !text.is_empty() => json!(text_kind(text, name, places)),
        other => other.clone(),
    }
}

fn text_kind(text: &str, name: &str, places: &[(&str, &str)]) -> String {
    let code = text.len() == 6 && text.bytes().all(|byte| byte.is_ascii_digit());
    match name {
        "access_token" | "refresh_token" | "ip_address" | "qr_code" | "secret" | "uri" | "id_token"
        | "client_secret" | "authorization_id" => return format!("<{name}>"),
        "token" | "token_new" | "otp" | "email_otp" if code => return "<code>".to_owned(),
        "token_hash" | "token_hash_new" | "hashed_token" => {
            return if text.starts_with("pkce_") { "pkce_<hash>" } else { "<hash>" }.to_owned();
        }
        _ => {}
    }
    if text.len() == 36 && uuid::Uuid::parse_str(text).is_ok() {
        return "<uuid>".to_owned();
    }
    if chrono::DateTime::parse_from_rfc3339(text).is_ok() {
        return if text.starts_with("0001-") { "<no time>" } else { "<time>" }.to_owned();
    }
    let mut text = text.to_owned();
    for name in ["access_token", "refresh_token", "expires_at"] {
        text = with_part(&text, &format!("{name}="), |letter| letter != '&', &format!("<{name}>"));
    }
    if text.contains("/verify?token=pkce_") {
        text = with_part(&text, "token=pkce_", |letter| letter.is_ascii_hexdigit(), "<hash>");
    } else if text.contains("/verify?token=") {
        text = with_part(&text, "token=", |letter| letter.is_ascii_hexdigit(), "<hash>");
    }
    // The code of a flow of PKCE the browser comes back with.
    for start in ["?code=", "&code="] {
        text = with_part(&text, start, |letter| letter.is_ascii_hexdigit() || letter == '-', "<uuid>");
    }
    let of_a_request = |letter: char| letter.is_ascii_lowercase() || letter.is_ascii_digit();
    text = with_part(&text, "authorization_id=", of_a_request, "<authorization_id>");
    text = with_part(&text, "request this after ", |letter| letter.is_ascii_digit(), "<n>");
    places.iter().fold(text, |text, (place, name)| text.replace(place, name))
}

/// A text whose letters after `start` (while they are `of` the part) are written `kind`.
fn with_part(text: &str, start: &str, of: impl Fn(char) -> bool, kind: &str) -> String {
    let Some(at) = text.find(start).map(|at| at + start.len()) else { return text.to_owned() };
    let end = text[at..].find(|letter| !of(letter)).map_or(text.len(), |length| at + length);
    if end == at { text.to_owned() } else { format!("{}{kind}{}", &text[..at], &text[end..]) }
}

/// Where two values differ, each place with what was wanted and what came.
fn differences(wanted: &Value, got: &Value, place: &str, found: &mut Vec<String>) {
    match (wanted, got) {
        (Value::Object(wanted), Value::Object(got)) => {
            for name in wanted.keys().chain(got.keys().filter(|name| !wanted.contains_key(*name))) {
                let one = |of: &Map<String, Value>| of.get(name).cloned().unwrap_or_else(|| json!("(not there)"));
                differences(&one(wanted), &one(got), &format!("{place}.{name}"), found);
            }
        }
        (Value::Array(wanted), Value::Array(got)) if wanted.len() == got.len() => {
            let (mut wanted, mut got) = (wanted.clone(), got.clone());
            // The database gives the identities of a user in any order.
            if place.ends_with(".identities") {
                wanted.sort_by_key(|one| one["provider"].to_string());
                got.sort_by_key(|one| one["provider"].to_string());
            }
            for (at, (wanted, got)) in wanted.iter().zip(&got).enumerate() {
                differences(wanted, got, &format!("{place}[{at}]"), found);
            }
        }
        _ if wanted == got => {}
        _ => found.push(format!("    {place} : wanted {wanted}, got {got}")),
    }
}

/// Asks the engine the steps of a scenario : where it answers another way.
async fn play(scenario: &Scenario, url: &str) -> Vec<String> {
    let (server, address) = HookServer::start().await;
    let app = tempfile::tempdir().unwrap();
    let folder = app.path().join("api_maker");
    std::fs::create_dir_all(&folder).unwrap();
    let config = scenario.config.replace("{{hooks}}", &address);
    std::fs::write(
        folder.join("config.toml"),
        format!("[project]\nname = \"flows\"\n\n[db]\nurl = \"{url}\"\n\n{config}"),
    )
    .unwrap();
    let context = Context::of_folder(&folder, &|_| None).expect("the project");
    let u = format!("{:07}", uuid::Uuid::new_v4().as_u128() % 10_000_000);
    let mut kept: BTreeMap<String, String> =
        [("u".to_owned(), u.clone()), ("service".to_owned(), context.keys.service_role_key.clone())].into();
    let hooks_at = format!("http://{address}/");
    let issuer = format!("{}/auth/v1", context.project.external_url);
    let places = [(hooks_at.as_str(), "http://{{hooks}}/"), (issuer.as_str(), "{{auth}}"), (u.as_str(), "{{u}}")];
    let mut wrong = Vec::new();
    for step in &scenario.steps {
        if let Some(secret) = kept.get("secret") {
            let code = mfa::totp(secret, chrono::Utc::now().timestamp());
            kept.insert("totp".to_owned(), code);
        }
        server.heard.lock().clear();
        *server.says.lock() = step.hooks.clone();
        let path = filled(&step.path, &kept);
        let (path, query) = path.split_once('?').unwrap_or((&path, ""));
        let kind = if step.form.is_some() { "application/x-www-form-urlencoded" } else { "application/json" };
        let mut headers = vec![
            ("content-type".to_owned(), kind.to_owned()),
            ("x-supabase-api-version".to_owned(), API_VERSION.to_owned()),
        ];
        match step.caller.as_deref() {
            Some("nobody") => {}
            caller => {
                if !step.bare {
                    headers.push(("apikey".to_owned(), context.keys.anon_key.clone()));
                }
                let token = caller.map_or(&context.keys.anon_key, |caller| &kept[caller]);
                headers.push(("authorization".to_owned(), format!("Bearer {token}")));
            }
        }
        for (name, value) in &step.headers {
            headers.retain(|(found, _)| found != name);
            headers.push((name.clone(), filled(value, &kept)));
        }
        let asked = Asked {
            method: step.method.clone(),
            path: format!("/auth/v1{path}"),
            query: query.to_owned(),
            headers,
            body: match &step.form {
                Some(form) => {
                    let form = form.iter().map(|(name, value)| (name.clone(), filled(value, &kept))).collect();
                    Bytes::from(external::go_encode(&form))
                }
                None if step.body.is_null() => Bytes::new(),
                None => Bytes::from(filled(&step.body.to_string(), &kept)),
            },
            remote: std::net::IpAddr::from([127, 0, 0, 1]),
        };
        let reply = handle(&context, &asked, chrono::Utc::now().timestamp()).await;
        let heard = server.heard.lock().clone();
        let body: Value = serde_json::from_slice(&reply.body).unwrap_or(Value::Null);
        let header = |name: &str| reply.headers.iter().find(|(found, _)| found == name).map(|(_, value)| value.clone());
        // The values of the address the browser is sent to (`location.code`).
        let sent_to = json!(query_in(&header("location").unwrap_or_default()));
        let claims: BTreeMap<&String, Value> = step
            .answer
            .claims
            .keys()
            .map(|name| {
                let token = body[name].as_str().unwrap_or_default();
                let claims = am_crypto::jws::read_unchecked(token).map(|(_, claims)| Value::Object(claims));
                (name, same_kind(&claims.unwrap_or_default(), "", &places))
            })
            .collect();
        for (name, place) in &step.take {
            let (from, rest) = place.split_once('.').unwrap_or((place, ""));
            let of = match from {
                "body" => Some(&body),
                "location" => Some(&sent_to),
                hook => heard.iter().rev().find(|call| call.name == hook).map(|call| &call.body),
            };
            let found = of.and_then(|of| of.pointer(&format!("/{}", rest.replace('.', "/")))).and_then(Value::as_str);
            let Some(found) = found.filter(|found| !found.is_empty()) else {
                wrong.push(format!("{} : no {place} in {body} {heard:?}", step.name));
                return wrong;
            };
            kept.insert(name.clone(), found.to_owned());
        }
        let got = json!({
            "status": reply.status,
            "code": header("x-sb-error-code"),
            "location": header("location").map(|location| text_kind(&location, "", &places)),
            "body": same_kind(&body, "", &places),
            "claims": claims,
            "heard": heard.iter().map(|call| json!({ "name": call.name, "body": same_kind(&call.body, "", &places) })).collect::<Vec<_>>(),
        });
        let wanted = json!({
            "status": step.answer.status,
            "code": step.answer.code,
            "location": step.answer.location,
            "body": step.answer.body,
            "claims": step.answer.claims,
            "heard": step.heard.iter().map(|call| json!({ "name": call.name, "body": call.body })).collect::<Vec<_>>(),
        });
        let (wanted, got) = (methods_in_order(wanted), methods_in_order(got));
        let mut found = Vec::new();
        differences(&wanted, &got, "", &mut found);
        found.retain(|difference| {
            let place = difference.trim_start();
            !ELSEWHERE.iter().any(|(name, at, _)| *name == step.name && place.starts_with(at))
        });
        if !found.is_empty() {
            wrong.push(format!("  {} / {}\n{}", scenario.name, step.name, found.join("\n")));
        }
    }
    let unsigned = server.unsigned.lock().clone();
    if !unsigned.is_empty() {
        wrong.push(format!("  {} : calls without their signature : {unsigned:?}", scenario.name));
    }
    let mine = format!("%{u}%");
    context
        .sql("DELETE FROM auth.users WHERE email LIKE $1 OR phone LIKE $1", &[Some(mine)])
        .await
        .expect("the users of the test go");
    wrong
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn auth_answers_as_gotrue_answered() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let recorded: Recorded = serde_json::from_str(RECORDED).expect("the recording");
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("config.toml"), format!("[project]\nname = \"f\"\n\n[db]\nurl = \"{url}\"\n")).unwrap();
    let context = Context::of_folder(&own, &|_| None).expect("the project");
    context.sql("DELETE FROM auth.users WHERE phone = '15550001111'", &[]).await.expect("no user of the test number");
    context.sql_script(&recorded.sql).await.expect("the functions of the hooks");
    let steps: usize = recorded.scenarios.iter().map(|scenario| scenario.steps.len()).sum();
    let played = futures_util::future::join_all(recorded.scenarios.iter().map(|scenario| play(scenario, &url))).await;
    let mut wrong: Vec<String> = Vec::new();
    for (scenario, found) in recorded.scenarios.iter().zip(played) {
        // (The three tries of a hook leave one second of their five : a busy machine takes it. Once more, with nothing beside.)
        let was_slow = found.iter().any(|difference| difference.contains("got \"hook_timeout\""));
        wrong.extend(if was_slow { play(scenario, &url).await } else { found });
    }
    assert!(wrong.is_empty(), "{} of {steps} steps differ :\n{}", wrong.len(), wrong.join("\n"));
    assert!(steps > 140, "{steps} steps were compared");
    context.sql("DELETE FROM auth.users WHERE phone = '15550001111'", &[]).await.expect("its user goes");
    context.sql("DROP SCHEMA flows CASCADE", &[]).await.expect("the functions go");
}
