//! The mails of Auth kept by the catcher, and the page Mail and SMS : the newest first, one mail whole, some or all taken
//! away.
//! The live test needs a database with Supabase's schemas (`AM_TEST_SUPABASE_DB`) : else it does nothing.

use bson::doc;
use bytes::Bytes;
use serde_json::{Value, json};

use super::*;
use crate::supabase::Asked;

/// The context of a project folder made for a test, with the folder it lives in.
fn project_with(config: &str) -> (tempfile::TempDir, Context) {
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("config.toml"), config).unwrap();
    let context = Context::of_folder(&own, &|_| None).unwrap();
    (folder, context)
}

fn kept(context: &Context, to: &str, subject: &str, html: &str) {
    let from = ("Admin".to_owned(), "admin@email.com".to_owned());
    context.mailbox.keep(mail::Mail::now(from, to, subject.to_owned(), html.to_owned()));
}

#[test]
fn the_page_lists_the_mails_the_catcher_keeps_the_newest_first() {
    // The database is never reached : the catcher is the engine's own.
    let (_folder, context) = project_with(
        "[project]\nname = \"m\"\n\n[db]\nurl = \"postgresql://u:p@127.0.0.1:1/d\"\n\n[mail]\nport = 54999\n",
    );
    let sms = json!({ "sending": "catcher", "hook": null, "phoneSignIn": false, "provider": null });
    assert_eq!(
        state(&context),
        json!({ "sending": "catcher", "hook": null, "sms": sms, "local": true, "keepCopy": true,
            "catcher": { "url": "http://127.0.0.1:54999", "total": 0 }, "mails": [] })
    );

    for number in 1..=3 {
        kept(
            &context,
            &format!("person{number}@example.com"),
            &format!("Mail {number}"),
            &format!("<h2>Mail {number}</h2>\n<p>Tom &amp; Jerry</p>"),
        );
    }
    let shown = state(&context);
    assert_eq!(shown["catcher"]["total"], json!(3));
    let mails = shown["mails"].as_array().unwrap();
    let subjects: Vec<&str> = mails.iter().filter_map(|mail| mail["subject"].as_str()).collect();
    assert_eq!(subjects, ["Mail 3", "Mail 2", "Mail 1"], "the newest first");
    assert_eq!(mails[0]["to"], json!(["person3@example.com"]));
    assert_eq!(mails[0]["from"], json!({ "name": "Admin", "address": "admin@email.com" }));
    assert_eq!(mails[0]["snippet"], json!("Mail 3\nTom & Jerry"), "the text of the HTML");
    assert!(mails[0].get("html").is_none(), "a list says no mail whole");

    // One mail whole.
    let id = mails[1]["id"].as_str().unwrap().to_owned();
    assert_eq!(id.len(), 22, "an id as Mailpit gives them");
    let whole = message(&context, &doc! { "id": &id }).unwrap();
    assert_eq!(whole["subject"], json!("Mail 2"));
    assert_eq!(whole["html"], json!("<h2>Mail 2</h2>\n<p>Tom &amp; Jerry</p>"));
    assert_eq!(whole["text"], json!("Mail 2\nTom & Jerry"));
    assert!(message(&context, &doc! { "id": "not-kept" }).is_err());

    // Taken away : one, then every one.
    assert_eq!(clear(&context, &doc! { "ids": [&id] }), json!({ "total": 2 }));
    assert!(message(&context, &doc! { "id": &id }).is_err(), "gone");
    assert_eq!(clear(&context, &doc! {}), json!({ "total": 0 }));
    assert_eq!(state(&context)["mails"], json!([]));
}

#[test]
fn the_catcher_keeps_the_newest_mails_only() {
    let (_folder, context) =
        project_with("[project]\nname = \"m\"\n\n[db]\nurl = \"postgresql://u:p@127.0.0.1:1/d\"\n");
    for number in 0..1005 {
        kept(&context, "a@example.com", &format!("Mail {number}"), "<p>x</p>");
    }
    let shown = state(&context);
    assert_eq!(shown["catcher"]["total"], json!(1000), "the oldest went first");
    assert_eq!(shown["mails"].as_array().map(Vec::len), Some(200), "the page lists 200");
    assert_eq!(shown["mails"][0]["subject"], json!("Mail 1004"));
}

fn signup(email: &str) -> Asked {
    Asked {
        method: "POST".to_owned(),
        path: "/auth/v1/signup".to_owned(),
        query: String::new(),
        headers: Vec::new(),
        body: Bytes::from(json!({ "email": email, "password": "a-good-password" }).to_string()),
        remote: std::net::IpAddr::from([127, 0, 0, 1]),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_mails_of_auth_are_kept_by_the_catcher() {
    let Ok(url) = std::env::var("AM_TEST_SUPABASE_DB") else { return };
    let (_folder, context) = project_with(&format!(
        "[project]\nname = \"mail\"\n\n[db]\nurl = \"{url}\"\n\n[auth]\nsite_url = \"http://localhost:3000\"\n\n\
         [auth.email]\nenable_confirmations = true\nmax_frequency = \"0s\"\n\n\
         [auth.email.smtp]\nadmin_email = \"no-reply@project.test\"\nsender_name = \"The Project\"\n"
    ));
    let tag = uuid::Uuid::new_v4().simple().to_string()[..10].to_owned();
    let email = format!("caught-{tag}@example.com");
    let mut asked = signup(&email);
    asked.headers.push(("apikey".to_owned(), context.keys.anon_key.clone()));
    let reply = crate::supabase::auth::handle(&context, &asked, chrono::Utc::now().timestamp()).await;
    assert_eq!(reply.status, 200, "{}", String::from_utf8_lossy(&reply.body));

    // GoTrue's template, from the sender of the settings, its link and its code.
    let kept = context.mailbox.newest_first();
    assert_eq!(kept[0].to, vec![email.clone()]);
    assert_eq!(kept[0].from, ("The Project".to_owned(), "no-reply@project.test".to_owned()));
    assert_eq!(kept[0].subject, "Confirm your email address");
    assert!(kept[0].html.contains("/auth/v1/verify?token="), "{}", kept[0].html);
    assert!(kept[0].text.contains("Or enter this code: "), "{}", kept[0].text);
    let shown = state(&context);
    assert_eq!(shown["mails"][0]["subject"], json!("Confirm your email address"));

    // Mailpit's API of the mail port reads the same mails.
    let mailpit = Asked {
        method: "GET".to_owned(),
        path: "/api/v1/messages".to_owned(),
        query: String::new(),
        headers: Vec::new(),
        body: Bytes::new(),
        remote: std::net::IpAddr::from([127, 0, 0, 1]),
    };
    let listed: Value = serde_json::from_slice(&mail::mailpit(&context, &mailpit).body).unwrap();
    assert_eq!(listed["messages"][0]["To"][0]["Address"], json!(email));

    context.sql("DELETE FROM auth.users WHERE email = $1", &[Some(email)]).await.unwrap();
}

#[test]
fn the_way_mails_go_out_is_read_from_the_settings() {
    let project =
        |text: &str| am_supabase::config::Project::read(Some(text), None, &|_| None).expect("the settings of the test");
    let of = |text: &str| (Sending::of(&project(text)), mail::keeps_copy(&project(text)));
    let hook = "[auth.hook.send_email]\nenabled = true\nuri = \"https://hooks.example.com/mail\"\n";
    assert_eq!(of(""), (Sending::Catcher, true), "a developer's machine");
    assert_eq!(of(hook), (Sending::Hook, true));
    // On the Internet nobody reads the catcher : no copy, and nothing kept in silence.
    let public = "[api]\nexternal_url = \"https://api.example.com\"\n\n";
    assert_eq!(of(public), (Sending::Nowhere, false));
    assert_eq!(of(&format!("{public}{hook}")), (Sending::Hook, false));
    assert_eq!(
        of(&format!("{public}{hook}\n[mail]\nsending = \"catcher\"\nkeep_copy = true\n")),
        (Sending::Catcher, true)
    );
}
