//! What a project may ask of who signs in : proof of a person (`[auth.captcha]`), not too often (`[auth.rate_limit]`), sessions
//! which end (`[auth.sessions]`), the characters of a password (`password_requirements`). The words are the ones of Supabase
//! Auth 2.200. The tests need a database with Supabase's schemas (`AM_TEST_SUPABASE_DB`).

use std::io::{Read as _, Write as _};
use std::net::IpAddr;

use bytes::Bytes;
use serde_json::json;

use super::*;

/// A project which people reach from the Internet, with more settings.
struct Project {
    context: Context,
    _app: tempfile::TempDir,
    email: String,
}

/// An address of the Internet (one of the documentation's).
const VISITOR: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(203, 0, 113, 9));

impl Project {
    fn new(settings: &str) -> Option<Self> {
        let url = crate::supabase::test_services::supabase_database()?;
        let app = tempfile::tempdir().expect("a folder");
        let folder = app.path().join("api_maker");
        std::fs::create_dir_all(&folder).expect("the folder of the project");
        let config = format!(
            "[api]\nexternal_url = \"https://project.example.com\"\n\n[db]\nurl = \"{url}\"\n\n[auth]\nenable_signup = true\n{settings}\n"
        );
        std::fs::write(folder.join("config.toml"), config).expect("written");
        let context = Context::of_folder(&folder, &|_| None).expect("the project");
        let email = format!("guards-{}@example.com", uuid::Uuid::new_v4().simple());
        Some(Self { context, _app: app, email })
    }

    /// A request at a time, from an address, with a key of the project.
    async fn ask(&self, path: &str, key: &str, body: Value, from: IpAddr, now: i64) -> (u16, Value) {
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        let asked = Asked {
            method: "POST".to_owned(),
            path: format!("/auth/v1{path}"),
            query: query.to_owned(),
            headers: vec![("apikey".to_owned(), key.to_owned())],
            body: Bytes::from(body.to_string()),
            remote: from,
        };
        let reply = handle(&self.context, &asked, now).await;
        (reply.status, serde_json::from_slice(&reply.body).unwrap_or(Value::Null))
    }

    /// The same as a visitor, now.
    async fn post(&self, path: &str, body: Value) -> (u16, Value) {
        self.ask(path, &self.context.keys.anon_key, body, VISITOR, chrono::Utc::now().timestamp()).await
    }

    async fn clean(&self) {
        let sql = "DELETE FROM auth.users WHERE email = $1";
        self.context.sql(sql, &[Some(self.email.clone())]).await.expect("the user goes");
    }
}

/// The status, the code and the words of a refusal.
fn refusal((status, body): &(u16, Value)) -> (u16, &str, &str) {
    let text = |name: &str| body.get(name).and_then(Value::as_str).unwrap_or_default();
    (*status, text("error_code"), text("msg"))
}

/// A service like hCaptcha's : it takes the token `good` with the secret `s3cret`, and tells what it was asked.
fn service() -> (String, std::sync::mpsc::Receiver<String>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = format!("http://{}/siteverify", listener.local_addr().expect("its address"));
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut read = Vec::new();
            let mut buffer = [0; 4096];
            // (The head, and as many bytes after it as it says.)
            let whole = |read: &[u8]| {
                let text = String::from_utf8_lossy(read);
                let (head, body) = text.split_once("\r\n\r\n")?;
                let length = head.lines().find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length").then(|| value.trim().parse::<usize>().ok())?
                })?;
                (body.len() >= length).then(|| body.to_owned())
            };
            let body = loop {
                match stream.read(&mut buffer) {
                    Ok(some) if some > 0 => read.extend_from_slice(&buffer[..some]),
                    _ => return,
                }
                if let Some(body) = whole(&read) {
                    break body;
                }
            };
            let good = body.contains("response=good") && body.contains("secret=s3cret");
            let answer = if good {
                r#"{"success":true}"#
            } else {
                r#"{"success":false,"error-codes":["invalid-input-response","timeout-or-duplicate"]}"#
            };
            let head = "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\nconnection: close";
            let _ = write!(stream, "{head}\r\ncontent-length: {}\r\n\r\n{answer}", answer.len());
            if tell.send(body).is_err() {
                return;
            }
        }
    });
    (address, told)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn who_signs_up_proves_to_be_a_person_where_the_project_asks_for_it() {
    let (address, told) = service();
    let captcha = format!(
        "[auth.captcha]\nenabled = true\nprovider = \"hcaptcha\"\nsecret = \"s3cret\"\nverify_url = \"{address}\"\n"
    );
    let Some(project) = Project::new(&captcha) else { return };
    let person = json!({ "email": project.email, "password": "secret-1234" });
    let with = |token: &str| {
        let mut body = person.clone();
        body["gotrue_meta_security"] = json!({ "captcha_token": token });
        body
    };
    let none = "captcha protection: request disallowed (no captcha_token found)";
    assert_eq!(refusal(&project.post("/signup", person.clone()).await), (400, "captcha_failed", none));
    assert_eq!(refusal(&project.post("/signup", with(" ")).await), (400, "captcha_failed", none));
    let wrong = "captcha protection: request disallowed (invalid-input-response, timeout-or-duplicate)";
    assert_eq!(refusal(&project.post("/signup", with("bad")).await), (400, "captcha_failed", wrong));
    assert!(told.recv().expect("asked").contains("remoteip=203.0.113.9"), "the service hears who asks");
    let (status, made) = project.post("/signup", with("good")).await;
    assert_eq!(status, 200, "{made}");
    // A sign-in with a password needs a token too ; a refresh token does not, nor does the server of the project.
    let signs_in = "/token?grant_type=password";
    assert_eq!(refusal(&project.post(signs_in, person.clone()).await).1, "captcha_failed");
    let (status, session) = project.post(signs_in, with("good")).await;
    assert_eq!(status, 200, "{session}");
    let renewed = project.post("/token?grant_type=refresh_token", json!({ "refresh_token": session["refresh_token"] }));
    assert_eq!(renewed.await.0, 200);
    let (server, now) = (&project.context.keys.service_role_key, chrono::Utc::now().timestamp());
    assert_eq!(project.ask(signs_in, server, person.clone(), VISITOR, now).await.0, 200);
    project.clean().await;

    // A service which cannot be asked lets nobody in.
    let nobody = "[auth.captcha]\nenabled = true\nprovider = \"turnstile\"\nsecret = \"x\"\nverify_url = \"http://127.0.0.1:1/\"\n";
    let project = Project::new(nobody).expect("a database");
    let failed = (500, "unexpected_failure", "captcha verification process failed");
    assert_eq!(refusal(&project.post("/signup", with("good")).await), failed);
}

/// A project which moved here with an earlier version signed its people in without a proof. With the settings of Supabase and
/// without the secret it still does, and it is said.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_its_secret_nobody_is_asked_for_a_proof() {
    for (settings, why) in [
        ("provider = \"turnstile\"\nsecret = \"env(NOT_ON_THIS_MACHINE)\"", "its secret is not set on this machine"),
        ("provider = \"other\"\nsecret = \"x\"", "its provider is \"other\", not \"hcaptcha\" or \"turnstile\""),
    ] {
        let Some(project) = Project::new(&format!("[auth.captcha]\nenabled = true\n{settings}\n")) else { return };
        let person = json!({ "email": project.email, "password": "secret-1234" });
        let (status, made) = project.post("/signup", person).await;
        assert_eq!(status, 200, "{made}");
        let said = captcha::unchecked(&project.context.project).expect("it is said");
        assert!(said.contains(why), "{said}");
        let told = crate::supabase::missed_settings(&project.context.folder);
        assert!(told.iter().any(|(_, missed)| missed.said == said), "{told:?}");
        project.clean().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_address_which_comes_too_often_waits() {
    let limits = "[auth.rate_limit]\nenabled = true\nsign_in_sign_ups = 30\ntoken_verifications = 30\n";
    let Some(project) = Project::new(limits) else { return };
    let (anon, now) = (project.context.keys.anon_key.clone(), chrono::Utc::now().timestamp());
    let tries = async |from: IpAddr, at: i64| project.ask("/recover", &anon, json!({}), from, at).await;
    for _ in 0..30 {
        assert_eq!(tries(VISITOR, now).await.1["error_code"], json!("validation_failed"));
    }
    let too_often = (429, "over_request_rate_limit", "Request rate limit reached");
    assert_eq!(refusal(&tries(VISITOR, now).await), too_often);
    // Another address, another door, ten seconds later : each is let in. A server of the same network never waits.
    assert_eq!(tries(IpAddr::from([198, 51, 100, 7]), now).await.0, 400);
    assert_eq!(project.ask("/otp", &anon, json!({}), VISITOR, now).await.0, 400);
    assert_eq!(tries(VISITOR, now + 10).await.0, 400);
    for _ in 0..40 {
        assert_eq!(tries(IpAddr::from([10, 0, 0, 3]), now).await.0, 400);
    }

    // Without `enabled` nothing is counted, as before.
    let project = Project::new("[auth.rate_limit]\nsign_in_sign_ups = 1\n").expect("a database");
    for _ in 0..40 {
        assert_eq!(project.post("/recover", json!({})).await.0, 400);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_ends_when_the_project_says_so() {
    let Some(project) = Project::new("[auth.sessions]\ntimebox = \"2h\"\ninactivity_timeout = \"30m\"\n") else {
        return;
    };
    let (anon, now) = (project.context.keys.anon_key.clone(), chrono::Utc::now().timestamp());
    let (_, session) = project.post("/signup", json!({ "email": project.email, "password": "secret-1234" })).await;
    let token = |session: &Value| json!({ "refresh_token": session["refresh_token"] });
    let renew = async |session: &Value, at: i64| {
        project.ask("/token?grant_type=refresh_token", &anon, token(session), VISITOR, at).await
    };
    let idle = "Invalid Refresh Token: Session Expired (Inactivity)";
    assert_eq!(refusal(&renew(&session, now + 1_900).await), (400, "session_expired", idle));
    let over = "Invalid Refresh Token: Session Expired";
    assert_eq!(refusal(&renew(&session, now + 7_300).await), (400, "session_expired", over));
    let (status, renewed) = renew(&session, now + 1_700).await;
    assert_eq!(status, 200, "{renewed}");
    project.clean().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_password_has_the_characters_the_project_asks_for() {
    let rules = "minimum_password_length = 8\npassword_requirements = \"lower_upper_letters_digits\"\n";
    let Some(project) = Project::new(rules) else { return };
    let with = |password: &str| json!({ "email": project.email, "password": password });
    let characters = "Password should contain at least one character of each: abcdefghijklmnopqrstuvwxyz, \
                      ABCDEFGHIJKLMNOPQRSTUVWXYZ, 0123456789.";
    let (length, both) = (
        "Password should be at least 8 characters.",
        format!("Password should be at least 8 characters. {characters}"),
    );
    for (password, said, reasons) in [
        ("all-small-1", characters, json!(["characters"])),
        ("Short-1", length, json!(["length"])),
        ("short", both.as_str(), json!(["length", "characters"])),
    ] {
        let refused = project.post("/signup", with(password)).await;
        assert_eq!(refusal(&refused), (422, "weak_password", said));
        assert_eq!(refused.1["weak_password"]["reasons"], reasons, "{password}");
    }
    let (status, made) = project.post("/signup", with("Good-enough-1")).await;
    assert_eq!(status, 200, "{made}");
    project.clean().await;
}
