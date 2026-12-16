//! The functions of the project's own providers : each one written into a project, run by Deno, and what it asks of a
//! stand-in of its provider when Auth sends a code. They need a Deno (`AM_DENO_PATH`) : else they do nothing.

use std::sync::Arc;

use bson::doc;
use parking_lot::Mutex;
use serde_json::{Value, json};

use super::hooks::{self, Name};
use super::own_providers::*;
use crate::supabase::config_file;
use crate::supabase::pages::mail as page;
use crate::supabase::{Asked, Context, environment_of, functions};
use crate::testing::{MockAsked, mock_http, mock_json};

const CONFIG: &str =
    "# mine\n[project]\nname = \"own\"\n\n[api]\nport = 54999\n\n[db]\nurl = \"postgresql://p@127.0.0.1:1/p\"\n";

/// A project of an app, with the settings Supabase had.
fn app(supabase: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let app = tempfile::tempdir().unwrap();
    let folder = std::fs::canonicalize(app.path()).unwrap().join("api_maker");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::create_dir_all(app.path().join("supabase").join("functions")).unwrap();
    std::fs::write(folder.join("config.toml"), CONFIG).unwrap();
    std::fs::write(app.path().join("supabase").join("config.toml"), format!("project_id = \"own\"\n{supabase}"))
        .unwrap();
    (app, folder)
}

fn context_of(folder: &std::path::Path) -> Context {
    let environment = environment_of(folder);
    Context::of_folder(folder, &|name| environment.get(name).cloned()).expect("the project")
}

fn written(folder: &std::path::Path, hook: Name, provider: Option<&str>) -> Result<Written, String> {
    let context = context_of(folder);
    let environment = environment_of(folder);
    write(folder, &context.project, hook, provider, &|name| environment.get(name).cloned())
}

#[test]
fn a_provider_is_written_into_a_project() {
    let (app, folder) =
        app("\n[auth.sms.twilio]\nenabled = true\naccount_sid = \"AC1\"\nmessage_service_sid = \"MG1\"\n");
    // The provider Supabase's settings use, with what they know of it.
    let made = written(&folder, Name::SendSms, None).expect("written");
    assert!(made.function.ends_with("supabase/functions/send-sms/index.ts"), "{}", made.function.display());
    assert_eq!((made.secret, made.missing.as_slice()), ("SEND_SMS_HOOK_SECRET", ["TWILIO_AUTH_TOKEN"].as_slice()));
    assert!(app.path().join("supabase/functions/_shared/auth-hook.ts").is_file());
    let config = std::fs::read_to_string(folder.join("config.toml")).unwrap();
    assert!(config.starts_with("# mine\n"), "{config}");
    assert!(config.contains(
        "[auth.hook.send_sms]\nenabled = true\nuri = \"http://127.0.0.1:54999/functions/v1/send-sms\"\nsecrets = \"env(SEND_SMS_HOOK_SECRET)\"\n"
    ));
    assert!(config.contains("[functions.send-sms]\nverify_jwt = false\n"));
    assert!(!config.contains("whsec_"), "the secret is in .env.secrets");
    let secrets = std::fs::read_to_string(folder.join("edge_functions/.env")).unwrap();
    assert!(secrets.contains("TWILIO_ACCOUNT_SID=\"AC1\"") && secrets.contains("TWILIO_FROM=\"MG1\""), "{secrets}");
    // Read again, the hook can be called, and its function reads its secret.
    let context = context_of(&folder);
    let hooks = hooks::Hooks::of(&context.project);
    assert!(hooks.get(Name::SendSms).is_ok_and(|hook| hook.is_some()), "{hooks:?}");
    let environment = functions::environment(&context);
    assert!(environment.iter().any(|(name, value)| name == "SEND_SMS_HOOK_SECRET" && value.starts_with("v1,whsec_")));
    assert!(functions::code_of(&context, "send-sms").is_some());
    // It is the project's now : not written over.
    assert!(written(&folder, Name::SendSms, None).is_err_and(|why| why.contains("is there already")));
    assert!(
        written(&folder, Name::SendEmail, Some("pigeon"))
            .is_err_and(|why| why.contains("resend, sendgrid, postmark, smtp, http"))
    );
    // Another one keeps what is there.
    let made = written(&folder, Name::SendEmail, None).expect("written");
    assert_eq!(made.missing, ["RESEND_API_KEY", "MAIL_FROM"]);
    assert!(!made.was_there);
    assert_eq!(context_of(&folder).project.secrets_env, ["SEND_SMS_HOOK_SECRET", "SEND_EMAIL_HOOK_SECRET"]);
    // A server has the code, without what is not committed : the same command makes the secret there, and says what the
    // function reads and does not find.
    std::fs::remove_file(folder.join(".env.secrets")).unwrap();
    std::fs::remove_file(folder.join("edge_functions/.env")).unwrap();
    let before = std::fs::read_to_string(folder.join("config.toml")).unwrap();
    assert!(hooks::Hooks::of(&context_of(&folder).project).get(Name::SendEmail).is_err());
    let made = written(&folder, Name::SendEmail, None).expect("its secret");
    assert!(made.was_there && made.function.ends_with("send-email/index.ts"), "{made:?}");
    assert_eq!(
        (made.secret, made.missing.as_slice()),
        ("SEND_EMAIL_HOOK_SECRET", ["RESEND_API_KEY", "MAIL_FROM"].as_slice())
    );
    let hooks = hooks::Hooks::of(&context_of(&folder).project);
    assert!(hooks.get(Name::SendEmail).is_ok_and(|hook| hook.is_some()), "{hooks:?}");
    assert!(hooks.get(Name::SendSms).is_err(), "the other one is asked for on its own");
    // `doctor` names what its function does not find, until it has a value.
    let missing = || unset(&context_of(&folder), Name::SendEmail);
    assert_eq!(missing(), ["RESEND_API_KEY", "MAIL_FROM"]);
    assert!(unset(&context_of(&folder), Name::SendSms).is_empty(), "a hook which can not be called says so itself");
    config_file::write_function_secrets(&folder, &[("RESEND_API_KEY", Some("re_1"))]).unwrap();
    assert_eq!(missing(), ["MAIL_FROM"]);
    config_file::write_function_secrets(&folder, &[("MAIL_FROM", Some("hello@example.com"))]).unwrap();
    assert!(missing().is_empty());
    std::fs::remove_file(folder.join("edge_functions/.env")).unwrap();
    std::fs::write(folder.join("config.toml"), format!("{before}\n[mail]\nsending = \"catcher\"\n")).unwrap();
    assert!(missing().is_empty(), "nothing goes out");
    std::fs::write(folder.join("config.toml"), &before).unwrap();
    assert_eq!(
        std::fs::read_to_string(folder.join("config.toml")).unwrap(),
        before,
        "the settings stay as the code has them"
    );
    assert!(written(&folder, Name::SendEmail, None).is_err_and(|why| why.contains("is there already")));
    assert_eq!(
        (hook_of("send_sms"), hook_of("send-email"), hook_of("other")),
        (Some(Name::SendSms), Some(Name::SendEmail), None)
    );
}

#[test]
fn a_relay_without_a_sign_in_needs_no_password() {
    let (_app, folder) = app("");
    written(&folder, Name::SendEmail, Some("smtp")).expect("written");
    let missing = || unset(&context_of(&folder), Name::SendEmail);
    assert_eq!(missing(), ["SMTP_HOST", "MAIL_FROM"]);
    config_file::write_function_secrets(&folder, &[("SMTP_HOST", Some("relay")), ("MAIL_FROM", Some("a@b.c"))])
        .unwrap();
    assert!(missing().is_empty());
    config_file::write_function_secrets(&folder, &[("SMTP_USER", Some("me"))]).unwrap();
    assert_eq!(missing(), ["SMTP_PASS"], "with a name, its password");
}

/// A request a provider was sent : its path, its authorization, its body (a form as an object).
fn told(asked: &MockAsked) -> Value {
    let body = match serde_json::from_slice::<Value>(&asked.body) {
        Ok(body) => body,
        Err(_) => MockAsked::pairs(&String::from_utf8_lossy(&asked.body))
            .into_iter()
            .map(|(name, value)| (name, json!(value)))
            .collect::<serde_json::Map<_, _>>()
            .into(),
    };
    let key = asked.header("authorization").or_else(|| asked.header("x-postmark-server-token"));
    json!({ "path": asked.path, "key": key, "body": body })
}

#[tokio::test]
async fn every_provider_is_asked_as_it_wants_it() {
    if functions::deno::find(std::path::Path::new("/nowhere")).await.is_ok_and(|found| found.program().is_none()) {
        eprintln!("there is no Deno (AM_DENO_PATH) : the providers are not run");
        return;
    }
    let refuses = Arc::new(Mutex::new(false));
    let refusing = Arc::clone(&refuses);
    let (address, seen) = mock_http(move |asked| match (*refusing.lock(), asked.path.as_str()) {
        (true, "/sms/json") => {
            mock_json(200, &json!({ "messages": [{ "status": "4", "error-text": "Bad Credentials" }] }))
        }
        (true, _) => mock_json(401, &json!({ "message": "Authenticate" })),
        (false, "/sms/json") => mock_json(200, &json!({ "messages": [{ "status": "0" }] })),
        (false, "/send/") => mock_json(200, &json!({ "status": "success" })),
        (false, _) => mock_json(201, &json!({ "id": "1" })),
    })
    .await;
    let text = "Your code is 123456";
    let from = "The App <hello@example.com>";
    let (subject, html) = ("Your sign-in link", "token=");
    let wanted = |provider: &Provider| match (provider.hook, provider.name) {
        (Name::SendSms, "twilio") => {
            json!({ "path": "/2010-04-01/Accounts/TWILIO_ACCOUNT_SID/Messages.json", "key": "Basic VFdJTElPX0FDQ09VTlRfU0lEOlRXSUxJT19BVVRIX1RPS0VO", "body": { "To": "+15550001111", "Body": text, "From": "TWILIO_FROM" } })
        }
        (Name::SendSms, "messagebird") => {
            json!({ "path": "/messages", "key": "AccessKey MESSAGEBIRD_ACCESS_KEY", "body": { "originator": "MESSAGEBIRD_ORIGINATOR", "recipients": "15550001111", "body": text, "datacoding": "auto" } })
        }
        (Name::SendSms, "vonage") => {
            json!({ "path": "/sms/json", "key": null, "body": { "api_key": "VONAGE_API_KEY", "api_secret": "VONAGE_API_SECRET", "from": "VONAGE_FROM", "to": "15550001111", "text": text, "type": "unicode" } })
        }
        (Name::SendSms, "textlocal") => {
            json!({ "path": "/send/", "key": null, "body": { "apikey": "TEXTLOCAL_API_KEY", "sender": "TEXTLOCAL_SENDER", "numbers": "15550001111", "message": text } })
        }
        (Name::SendSms, _) => {
            json!({ "path": "/own", "key": "Bearer SMS_API_KEY", "body": { "to": "+15550001111", "text": text } })
        }
        (_, "resend") => {
            json!({ "path": "/emails", "key": "Bearer RESEND_API_KEY", "body": { "from": from, "to": ["me@example.com"], "subject": subject, "html": html } })
        }
        (_, "sendgrid") => {
            json!({ "path": "/v3/mail/send", "key": "Bearer SENDGRID_API_KEY", "body": { "personalizations": [{ "to": [{ "email": "me@example.com" }] }], "from": { "email": "hello@example.com", "name": "The App" }, "subject": subject, "content": [{ "type": "text/html", "value": html }], "tracking_settings": { "click_tracking": { "enable": false } } } })
        }
        (_, "postmark") => {
            json!({ "path": "/email", "key": "POSTMARK_SERVER_TOKEN", "body": { "From": from, "To": "me@example.com", "Subject": subject, "HtmlBody": html, "MessageStream": "outbound", "TrackLinks": "None" } })
        }
        (_, _) => {
            json!({ "path": "/own", "key": "Bearer MAIL_API_KEY", "body": { "from": from, "to": "me@example.com", "subject": subject, "html": html } })
        }
    };
    for provider in PROVIDERS.iter().filter(|provider| provider.name != "smtp") {
        let who = format!("{} {}", provider.hook.setting(), provider.name);
        let (_app, folder) = app("");
        *refuses.lock() = false;
        let made = written(&folder, provider.hook, Some(provider.name)).expect("written");
        assert_eq!(made.missing, provider.needs, "{who}");
        // The provider of the test stands at its address, and every secret has its own name for a value.
        let code = std::fs::read_to_string(&made.function).unwrap();
        let host = |code: &str| {
            let at = code.find("fetch('https://").or_else(|| code.find("fetch(`https://"))?;
            let rest = &code[at + "fetch('".len()..];
            Some(rest[..rest["https://".len()..].find('/')? + "https://".len()].to_owned())
        };
        if let Some(host) = host(&code) {
            std::fs::write(&made.function, code.replace(&host, &address)).unwrap();
        }
        let own = format!("{address}/own");
        let value = |name: &'static str| match name {
            "MAIL_FROM" => from,
            "SMS_API_URL" | "MAIL_API_URL" => own.as_str(),
            other => other,
        };
        let values: Vec<(&str, Option<&str>)> = provider.needs.iter().map(|name| (*name, Some(value(name)))).collect();
        config_file::write_function_secrets(&folder, &values).unwrap();
        let context = context_of(&folder);
        let asked = if provider.hook == Name::SendSms {
            doc! { "phone": "+15550001111" }
        } else {
            doc! { "to": "me@example.com" }
        };
        let sent = page::test(&context, &asked).await.expect("asked");
        assert_eq!(sent["success"], json!(true), "{who} : {sent} {:?}", context.functions.lines(None));
        let mut heard = told(seen.lock().last().expect("a request"));
        // The mail is the one of the project's template, with its link.
        for place in ["/body/html", "/body/HtmlBody", "/body/content/0/value"] {
            if let Some(found) = heard.pointer_mut(place) {
                assert!(
                    found
                        .as_str()
                        .is_some_and(|text| text.contains("/auth/v1/verify?token=") && text.contains("123456")),
                    "{who} : {found}"
                );
                *found = json!(html);
            }
        }
        assert_eq!(heard, wanted(provider), "{who}");
        // What the provider refuses is told, without what it said.
        *refuses.lock() = true;
        let refused = page::test(&context, &asked).await.expect("asked");
        assert_eq!(refused["success"], json!(false), "{who}");
        assert!(
            refused["message"].as_str().is_some_and(|why| why.ends_with("did not take the message")),
            "{who} : {refused}"
        );
        // Nobody but Auth is served.
        let stranger = Asked {
            method: "POST".to_owned(),
            path: format!("/functions/v1/{}", if provider.hook == Name::SendSms { "send-sms" } else { "send-email" }),
            query: String::new(),
            headers: vec![
                ("webhook-id".to_owned(), "1".to_owned()),
                ("webhook-timestamp".to_owned(), chrono::Utc::now().timestamp().to_string()),
                ("webhook-signature".to_owned(), "v1,AAAA".to_owned()),
            ],
            body: bytes::Bytes::from_static(b"{}"),
            remote: std::net::IpAddr::from([127, 0, 0, 1]),
        };
        let calls = seen.lock().len();
        let answer = functions::handle(&context, &stranger, 0).await.whole().await;
        let answer: Value = serde_json::from_slice(&answer.body).unwrap();
        assert_eq!(answer, json!({ "error": { "http_code": 401, "message": "Not signed by Auth" } }), "{who}");
        assert_eq!(seen.lock().len(), calls, "nothing was sent");
        context.functions.stop().await;
    }
}

#[tokio::test]
async fn an_smtp_server_is_spoken_to_as_it_wants_it() {
    use crate::testing::{MailOptions, MailServer};
    if functions::deno::find(std::path::Path::new("/nowhere")).await.is_ok_and(|found| found.program().is_none()) {
        eprintln!("there is no Deno (AM_DENO_PATH) : the SMTP provider is not run");
        return;
    }
    let server =
        MailServer::start(MailOptions { auth: "PLAIN LOGIN", password: "pw", refused_recipient: "refused-" }).await;
    // The server of Supabase's settings, when no provider is named.
    let (_app, folder) = app(&format!(
        "\n[auth.email.smtp]\nenabled = true\nhost = \"127.0.0.1\"\nport = {}\nuser = \"u\"\npass = \"pw\"\nadmin_email = \"hello@example.com\"\nsender_name = \"The Café\"\n",
        server.port
    ));
    let made = written(&folder, Name::SendEmail, None).expect("written");
    assert!(made.missing.is_empty(), "{:?}", made.missing);
    let context = context_of(&folder);
    let sent = page::test(&context, &doc! { "to": "me@example.com" }).await.expect("asked");
    assert_eq!(sent["success"], json!(true), "{sent} {:?}", context.functions.lines(None));
    let mail = server.last();
    assert!(mail.contains("To: <me@example.com>"), "{mail}");
    assert!(mail.contains("From: =?utf-8?B?VGhlIENhZsOp?= <hello@example.com>"), "{mail}");
    assert!(mail.contains("Subject: =?utf-8?B?WW91ciBzaWduLWluIGxpbms=?="), "{mail}");
    assert!(mail.contains("/auth/v1/verify?token=") && mail.contains("123456"), "{mail}");
    // What the server refuses is told.
    let refused = page::test(&context, &doc! { "to": "refused-me@example.com" }).await.expect("asked");
    assert_eq!(
        (&refused["success"], &refused["message"]),
        (&json!(false), &json!("The mail server did not take the mail"))
    );
    // What Deno says of a server which is not there is for the log, not for who signs up.
    let nobody = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port().to_string();
    config_file::write_function_secrets(&folder, &[("SMTP_PORT", Some(nobody.as_str()))]).unwrap();
    let context = context_of(&folder);
    let gone = page::test(&context, &doc! { "to": "me@example.com" }).await.expect("asked");
    assert_eq!(gone["message"], json!("It could not be sent : the log of the function says why"));
    let mut said = Vec::new();
    for _ in 0..100 {
        said = context.functions.lines(Some("send-email"));
        if said.iter().any(|line| line["text"].as_str().is_some_and(|text| text.contains("ConnectionRefused"))) {
            context.functions.stop().await;
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("the log says why : {said:?}");
}
