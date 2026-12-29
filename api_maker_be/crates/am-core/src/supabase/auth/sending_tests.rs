//! The mails and SMS of Auth without a provider : a developer's machine keeps every one, a project of the Internet says
//! what is missing ; a hook whose secret is not here ; the test messages of the page Mail and SMS. The tests need a
//! database with Supabase's schemas (`AM_TEST_SUPABASE_DB`).

use bson::doc;
use bytes::Bytes;
use serde_json::json;

use super::*;
use crate::supabase::pages::mail as page;

const SMS_ON: &str = "\n[auth.sms]\nenable_signup = true\nenable_confirmations = true\nmax_frequency = \"0s\"\n";

struct Project {
    context: Context,
    _app: tempfile::TempDir,
    /// The part of every address of the test.
    tag: String,
}

impl Project {
    /// A project on the database of the tests, with more settings ; `env` is its environment.
    fn new(url: &str, settings: &str, env: &'static [(&'static str, &'static str)]) -> Self {
        let app = tempfile::tempdir().unwrap();
        let folder = app.path().join("api_maker");
        std::fs::create_dir_all(&folder).unwrap();
        let config = format!(
            "{settings}\n[db]\nurl = \"{url}\"\n\n[auth.email]\nenable_confirmations = true\nmax_frequency = \"0s\"\n{SMS_ON}"
        );
        std::fs::write(folder.join("config.toml"), config).unwrap();
        let env = |name: &str| env.iter().find(|(found, _)| *found == name).map(|(_, value)| (*value).to_owned());
        let context = Context::of_folder(&folder, &env).expect("the project");
        let tag = format!("{:07}", uuid::Uuid::new_v4().as_u128() % 10_000_000);
        Self { context, _app: app, tag }
    }

    async fn post(&self, path: &str, body: Value) -> (u16, Value) {
        self.ask("POST", path, &self.context.keys.anon_key, None, body).await
    }

    /// A request with a key of the project, and the token of a user ; `path` may have a query string.
    async fn ask(&self, method: &str, path: &str, key: &str, token: Option<&str>, body: Value) -> (u16, Value) {
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        let mut headers = vec![("apikey".to_owned(), key.to_owned())];
        headers.extend(token.map(|token| ("authorization".to_owned(), format!("Bearer {token}"))));
        let asked = Asked {
            method: method.to_owned(),
            path: format!("/auth/v1{path}"),
            query: query.to_owned(),
            headers,
            body: Bytes::from(body.to_string()),
            remote: std::net::IpAddr::from([127, 0, 0, 1]),
        };
        let reply = handle(&self.context, &asked, chrono::Utc::now().timestamp()).await;
        (reply.status, serde_json::from_slice(&reply.body).unwrap_or(Value::Null))
    }

    /// The whole text of the newest mail in the catcher.
    fn newest_mail(&self) -> String {
        let newest = self.caught("!tag:sms").first().and_then(|mail| mail["ID"].as_str().map(str::to_owned));
        let asked = Asked {
            method: "GET".to_owned(),
            path: format!("/api/v1/message/{}", newest.expect("a mail")),
            query: String::new(),
            headers: Vec::new(),
            body: Bytes::new(),
            remote: std::net::IpAddr::from([127, 0, 0, 1]),
        };
        let mail: Value = serde_json::from_slice(&mail::mailpit(&self.context, &asked).body).expect("a mail");
        mail["HTML"].as_str().expect("its text").to_owned()
    }

    fn email(&self) -> String {
        format!("sending{}@example.com", self.tag)
    }

    fn phone(&self) -> String {
        format!("1555{}", self.tag)
    }

    /// What the catcher holds, as Mailpit's API tells it.
    fn caught(&self, query: &str) -> Vec<Value> {
        let asked = Asked {
            method: "GET".to_owned(),
            path: "/api/v1/search".to_owned(),
            query: format!("query={query}"),
            headers: Vec::new(),
            body: Bytes::new(),
            remote: std::net::IpAddr::from([127, 0, 0, 1]),
        };
        let reply = mail::mailpit(&self.context, &asked);
        let found: Value = serde_json::from_slice(&reply.body).expect("a list");
        found["messages"].as_array().cloned().unwrap_or_default()
    }

    async fn clean(&self) {
        let mine = format!("%{}%", self.tag);
        let sql = "DELETE FROM auth.users WHERE email LIKE $1 OR phone LIKE $1";
        self.context.sql(sql, &[Some(mine)]).await.expect("the users go");
    }
}

/// The six digits of a text.
fn code_of(text: &str) -> String {
    text.split(|letter: char| !letter.is_ascii_digit()).find(|word| word.len() == 6).expect("a code").to_owned()
}

#[tokio::test]
async fn a_developer_signs_in_by_mail_and_phone_without_a_provider() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let project = Project::new(&url, "", &[]);
    let (email, phone) = (project.email(), project.phone());

    // By phone, any number : the code is in the catcher, found by the id the sign-in gives.
    let (status, sent) = project.post("/otp", json!({ "phone": format!("+{phone}") })).await;
    assert_eq!(status, 200, "{sent}");
    let caught = project.caught("tag:sms");
    assert_eq!(caught.len(), 1);
    assert_eq!(caught[0]["ID"], sent["message_id"]);
    assert_eq!(caught[0]["To"][0]["Address"], json!(format!("+{phone}")));
    let text = caught[0]["Snippet"].as_str().expect("a text").to_owned();
    assert!(text.starts_with("Your code is "), "{text}");
    let body = json!({ "type": "sms", "phone": phone, "token": code_of(&text) });
    let (status, signed_in) = project.post("/verify", body).await;
    assert_eq!(status, 200, "{signed_in}");
    assert_eq!(signed_in["user"]["phone"], json!(phone));

    // By mail, beside it.
    let (status, _) = project.post("/otp", json!({ "email": email })).await;
    assert_eq!(status, 200);
    let caught = project.caught("!tag:sms");
    assert_eq!(caught.len(), 1);
    assert_eq!(caught[0]["Tags"], json!([]));
    let body =
        json!({ "type": "email", "email": email, "token": code_of(caught[0]["Snippet"].as_str().expect("a text")) });
    assert_eq!(project.post("/verify", body).await.0, 200);
    project.clean().await;
}

/// Where the link of a mail goes back to : supabase-js says it in the URL of each request (`emailRedirectTo`,
/// `redirectTo`), and the settings say which addresses are allowed.
#[tokio::test]
async fn a_link_goes_back_to_the_address_the_app_asked_for() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let settings = "[auth]\nsite_url = \"http://localhost:3000\"\n\
                    additional_redirect_urls = [\"https://app.example.com/welcome\"]\n";
    let project = Project::new(&url, settings, &[]);
    let (anon, admin) = (project.context.keys.anon_key.clone(), project.context.keys.service_role_key.clone());
    let email = project.email();
    let password = "a-good-password";

    let allowed = ("https%3A%2F%2Fapp.example.com%2Fwelcome", "https://app.example.com/welcome");
    let elsewhere = ("https%3A%2F%2Felsewhere.example.com%2F", "http://localhost:3000");
    for (n, (asked, expected)) in [allowed, elsewhere].into_iter().enumerate() {
        let back = format!("redirect_to={asked}");
        let goes_back = |text: &str| text.contains(&format!("redirect_to={expected}\""));
        // The mails of a sign-up, of an invite, of a recovery, of a magic link.
        let (status, made) = project
            .ask(
                "POST",
                &format!("/signup?{back}"),
                &anon,
                None,
                json!({ "email": format!("{n}a{email}"), "password": password }),
            )
            .await;
        assert_eq!(status, 200, "{made}");
        assert!(goes_back(&project.newest_mail()), "sign-up : {}", project.newest_mail());
        let invited = json!({ "email": format!("{n}b{email}") });
        let (status, made) = project.ask("POST", &format!("/invite?{back}"), &admin, None, invited).await;
        assert_eq!(status, 200, "{made}");
        assert!(goes_back(&project.newest_mail()), "invite : {}", project.newest_mail());
        // The link a server mails itself, with the address in the URL as supabase-js sends it, and in the body.
        for (path, body) in [
            (format!("/admin/generate_link?{back}"), json!({ "type": "invite", "email": format!("{n}c{email}") })),
            (
                "/admin/generate_link".to_owned(),
                json!({ "type": "invite", "email": format!("{n}d{email}"), "redirect_to": if n == 0 { expected } else { "https://elsewhere.example.com/" } }),
            ),
        ] {
            let (status, made) = project.ask("POST", &path, &admin, None, body).await;
            assert_eq!((status, &made["redirect_to"]), (200, &json!(expected)), "{path} : {made}");
            let link = made["action_link"].as_str().expect("a link");
            assert!(link.ends_with(&format!("&redirect_to={expected}")), "{link}");
        }
        // A change of email, by the person who signed in.
        let who = format!("{n}e{email}");
        let new = json!({ "email": who, "password": password, "email_confirm": true });
        assert_eq!(project.ask("POST", "/admin/users", &admin, None, new).await.0, 200);
        let (status, session) =
            project.post("/token?grant_type=password", json!({ "email": who, "password": password })).await;
        assert_eq!(status, 200, "{session}");
        let token = session["access_token"].as_str().expect("a token");
        let changed = json!({ "email": format!("{n}f{email}") });
        let (status, user) = project.ask("PUT", &format!("/user?{back}"), &anon, Some(token), changed).await;
        assert_eq!(status, 200, "{user}");
        assert!(goes_back(&project.newest_mail()), "a change of email : {}", project.newest_mail());
        for path in ["/recover", "/otp"] {
            let (status, sent) = project.post(&format!("{path}?{back}"), json!({ "email": who })).await;
            assert_eq!(status, 200, "{sent}");
            assert!(goes_back(&project.newest_mail()), "{path} : {}", project.newest_mail());
        }
    }
    project.clean().await;
}

#[tokio::test]
async fn a_project_of_the_internet_says_what_is_missing() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let public = "[api]\nexternal_url = \"https://api.example.com\"\n";
    let project = Project::new(&url, public, &[]);
    let (email, phone) = (project.email(), project.phone());
    let (status, refused) = project.post("/signup", json!({ "email": email, "password": "a-good-password" })).await;
    assert_eq!((status, refused["msg"].as_str()), (500, Some("Error sending confirmation email")));
    // Phone sign-in is off where nothing sends the codes, as without a provider on Supabase.
    let (status, refused) = project.post("/otp", json!({ "phone": phone })).await;
    assert_eq!((status, refused["error_code"].as_str()), (400, Some("phone_provider_disabled")));
    assert!(project.context.mailbox.newest_first().is_empty(), "nobody reads the catcher there");
    let there = "SELECT 1 FROM auth.users WHERE email = $1";
    assert!(project.context.sql(there, &[Some(email)]).await.expect("read").rows.is_empty(), "the user is not made");
    let state = page::state(&project.context);
    assert_eq!((state["sending"].as_str(), state["sms"]["sending"].as_str()), (Some("none"), Some("none")));
    assert_eq!((&state["local"], &state["sms"]["phoneSignIn"]), (&json!(false), &json!(false)));

    // A provider of Supabase's settings says people sign in by phone : the engine has nothing to call it with.
    let twilio = format!("{public}\n[auth.sms.twilio]\nenabled = true\naccount_sid = \"AC1\"\n");
    let project = Project::new(&url, &twilio, &[]);
    let (status, refused) = project.post("/otp", json!({ "phone": project.phone() })).await;
    assert_eq!((status, refused["msg"].as_str()), (500, Some("Unable to get SMS provider")));
    let state = page::state(&project.context);
    assert_eq!(state["sms"]["provider"], json!("twilio"), "the page can say whose SMS these were");

    // The catcher when the settings ask for it : a server of a team for its tests.
    let asked = format!("{public}\n[mail]\nsending = \"catcher\"\n\n[sms]\nsending = \"catcher\"\n");
    let twilio = format!("{asked}\n[auth.sms.twilio]\nenabled = true\n");
    let project = Project::new(&url, &twilio, &[]);
    assert_eq!(project.post("/otp", json!({ "phone": project.phone() })).await.0, 200);
    assert_eq!(project.post("/otp", json!({ "email": project.email() })).await.0, 200);
    assert_eq!(project.context.mailbox.newest_first().len(), 2);
    project.clean().await;
}

#[tokio::test]
async fn a_hook_whose_secret_is_not_here_is_not_left_out_in_silence() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let hooks = "[auth.hook.send_email]\nenabled = true\nuri = \"https://hooks.example.com/mail\"\nsecrets = \"env(MAIL_HOOK)\"\n\n\
                 [auth.hook.send_sms]\nenabled = true\nuri = \"https://hooks.example.com/sms\"\nsecrets = \"env(SMS_HOOK)\"\n";
    // On a developer's machine : kept by the catcher, the page says why.
    let project = Project::new(&url, hooks, &[]);
    assert_eq!(project.post("/otp", json!({ "email": project.email() })).await.0, 200);
    assert_eq!(project.post("/otp", json!({ "phone": project.phone() })).await.0, 200);
    assert_eq!(project.context.mailbox.newest_first().len(), 2);
    let state = page::state(&project.context);
    assert_eq!(state["sending"], json!("hook"));
    for hook in [&state["hook"], &state["sms"]["hook"]] {
        assert!(hook["problem"].as_str().is_some_and(|why| why.contains("has no secrets")), "{hook}");
    }
    project.clean().await;
    // On the Internet : refused.
    let project = Project::new(&url, &format!("[api]\nexternal_url = \"https://api.example.com\"\n\n{hooks}"), &[]);
    let (status, refused) = project.post("/otp", json!({ "email": project.email() })).await;
    assert_eq!((status, refused["msg"].as_str()), (500, Some("Error sending confirmation email")));
    let (status, refused) = project.post("/otp", json!({ "phone": project.phone() })).await;
    assert_eq!((status, refused["msg"].as_str()), (500, Some("Unable to get SMS provider")));
}

#[tokio::test]
async fn a_hook_which_decides_and_can_not_be_called_refuses() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let hooks = "[auth.hook.before_user_created]\nenabled = true\nuri = \"https://hooks.example.com/who\"\nsecrets = \"env(HOOK)\"\n";
    let project = Project::new(&url, hooks, &[]);
    let (status, refused) = project.post("/otp", json!({ "email": project.email() })).await;
    assert_eq!((status, refused["msg"].as_str()), (500, Some("Error running hook: before-user-created")));
    assert!(project.context.mailbox.newest_first().is_empty());
}

#[tokio::test]
async fn the_page_tests_the_providers_of_the_project() {
    let (address, seen) = crate::testing::mock_http(|asked| match asked.path.as_str() {
        "/refuses" => {
            crate::testing::mock_json(200, &json!({ "error": { "http_code": 422, "message": "No credit left" } }))
        }
        _ => crate::testing::mock_json(200, &json!({})),
    })
    .await;
    const ENV: &[(&str, &str)] = &[("HOOK", "v1,whsec_c2FtcGxlLWhvb2stc2VjcmV0LW5vdC1yZWFsLTAxMjM=")];
    let hook = |name: &str, path: &str| {
        format!("[auth.hook.{name}]\nenabled = true\nuri = \"{address}/{path}\"\nsecrets = \"env(HOOK)\"\n\n")
    };
    let url = "postgresql://nobody@127.0.0.1:1/none";
    let project = Project::new(url, &format!("{}{}", hook("send_email", "mail"), hook("send_sms", "refuses")), ENV);
    let mailed = page::test(&project.context, &doc! { "to": "me@example.com" }).await.expect("tested");
    assert_eq!(mailed, json!({ "success": true, "message": "Your mail provider took it.", "transcript": [] }));
    let sent: Value = serde_json::from_slice(&seen.lock()[0].body).expect("JSON");
    assert_eq!(sent["email_data"]["token"], json!("123456"));
    assert_eq!(sent["user"]["email"], json!("me@example.com"));
    let refused = page::test(&project.context, &doc! { "phone": "+1 555 000 1111" }).await.expect("tested");
    assert_eq!(refused, json!({ "success": false, "message": "No credit left", "transcript": [] }));
    assert!(page::test(&project.context, &doc! { "phone": "abc" }).await.is_err());
    // Without a hook : the catcher has it.
    let project = Project::new(url, "", &[]);
    let kept = page::test(&project.context, &doc! { "phone": "+15550001111" }).await.expect("tested");
    assert_eq!(kept["message"], json!("The catcher kept it : it is in the list."));
    assert_eq!(project.caught("tag:sms").len(), 1);
}
