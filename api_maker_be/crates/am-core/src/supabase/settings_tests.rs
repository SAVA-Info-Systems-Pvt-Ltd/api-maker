//! Which settings file of a Supabase project is read, and the project each one gives : `config.jsonc` as the Supabase
//! CLI writes it today, `config.toml` as its older versions did.

use super::*;

/// The settings of the sample, in both forms.
const TODAY: &str = include_str!("../../../../tools/supabase_to_api_maker_project/supabase/config.jsonc");
const OLDER: &str = include_str!("../../../am-supabase/tests/data/teamboard_config.toml");

/// An app with these files, and its api_maker folder (not there yet).
fn app(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let app = tempfile::tempdir().unwrap();
    for (path, text) in files {
        let path = app.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let folder = app.path().join("api_maker");
    (app, folder)
}

/// The project of a folder, with its `.env` files as the engine reads them.
fn context(folder: &Path) -> Context {
    let environment = environment_of(folder);
    Context::of_folder(folder, &|name| environment.get(name).cloned()).unwrap()
}

#[test]
fn the_connections_to_the_database_follow_the_machine_or_the_settings() {
    for (processors, most) in [(1, 10), (2, 10), (4, 16), (8, 32), (10, 40), (64, 40)] {
        assert_eq!(most_connections(None, processors), most, "{processors} processors");
    }
    assert_eq!(most_connections(Some(25), 2), 25);
    assert_eq!(most_connections(Some(0), 2), 10, "none is not a number of connections");
    assert_eq!(most_connections(Some(-3), 4), 16);
}

#[test]
fn a_statement_reads_the_headers_of_its_request_as_json() {
    let headers = [
        ("host", "example.com"),
        ("x-text", "a \"b\" \\ / \u{1}\t\n ü 😀 </script>"),
        ("accept", "application/json"),
        ("accept", "text/csv"),
        ("", ""),
        ("x-\"name\"", "1"),
        ("host", "other.com"),
    ];
    let of = |headers: &[(&str, &str)]| Asked {
        method: "GET".to_owned(),
        path: "/rest/v1/tasks".to_owned(),
        query: String::new(),
        headers: headers.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect(),
        body: Bytes::new(),
        remote: std::net::Ipv4Addr::LOCALHOST.into(),
    };
    // The last of a name counts, as PostgREST keeps them.
    let wanted: serde_json::Map<String, serde_json::Value> =
        headers.iter().map(|(name, value)| ((*name).to_owned(), (*value).into())).collect();
    assert_eq!((wanted.len(), &wanted["host"]), (5, &"other.com".into()));
    let read = |text: &str| serde_json::from_str::<serde_json::Value>(text).unwrap();
    assert_eq!(read(&json_object(headers.to_vec())), serde_json::Value::Object(wanted));
    assert_eq!(json_object(Vec::new()), "{}");
    // The cookies are an object of their own (`request.cookies`), as the real one read these.
    let cookies = |said: &str| read(&of(&[("cookie", said)]).cookies_json());
    let kept = serde_json::json!({ "a": "3", "b": "2", "c": "", "d": "x=y" });
    assert_eq!(cookies("a=1; b=2; a=3;c; d=x=y"), kept);
    assert_eq!(of(&[]).cookies_json(), "{}");
}

/// Where the caller found the gateway, as Supabase's gateway says it to a service (recorded on 29 Dec 2026).
#[test]
fn a_service_is_told_where_the_caller_found_the_gateway() {
    let of = |headers: &[(&str, &str)]| {
        let asked = Asked {
            method: "GET".to_owned(),
            path: "/rest/v1/rpc/f".to_owned(),
            query: String::new(),
            headers: headers.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect(),
            body: Bytes::new(),
            remote: std::net::Ipv4Addr::new(192, 168, 1, 9).into(),
        };
        asked.forwarded("/rest/v1/")
    };
    let said = of(&[("host", "127.0.0.1:21500")]);
    let wanted = [
        ("x-forwarded-for", "192.168.1.9"),
        ("x-real-ip", "192.168.1.9"),
        ("x-forwarded-host", "127.0.0.1"),
        ("x-forwarded-port", "21500"),
        ("x-forwarded-proto", "http"),
        ("x-forwarded-path", "/rest/v1/rpc/f"),
        ("x-forwarded-prefix", "/rest/v1/"),
    ];
    assert_eq!(said, wanted.map(|(name, value)| (name, value.to_owned())));
    // What a proxy in front of the engine says stays.
    let behind =
        of(&[("x-forwarded-for", "9.9.9.9"), ("x-forwarded-proto", "https"), ("x-forwarded-host", "app.test")]);
    assert!(
        !behind.iter().any(|(name, _)| matches!(*name, "x-forwarded-for" | "x-forwarded-proto" | "x-forwarded-host"))
    );
    assert!(behind.contains(&("x-forwarded-port", "443".to_owned())), "{behind:?}");
}

/// HTML of a function is read as UTF-8 : Supabase's gateway says so where the type does not.
#[test]
fn a_text_says_how_it_is_written() {
    let said = |kind: &str| {
        let mut headers = vec![("Content-Type".to_owned(), kind.to_owned())];
        say_the_charset(200, &mut headers);
        headers.pop().map(|(_, value)| value).unwrap_or_default()
    };
    assert_eq!(said("text/html"), "text/html; charset=UTF-8");
    assert_eq!(said("Text/Plain"), "Text/Plain; charset=UTF-8");
    assert_eq!(said("application/rss+xml"), "application/rss+xml; charset=UTF-8");
    for whole in
        ["text/html; charset=latin1", "text/html;", "text/plain;x=1", "application/json", "image/png", "text/csv", ""]
    {
        assert_eq!(said(whole), whole);
    }
    let mut sent_on = vec![("content-type".to_owned(), "text/html".to_owned())];
    say_the_charset(302, &mut sent_on);
    assert_eq!(sent_on[0].1, "text/html");
}

/// The words beside a status are the ones of the service : `postgrest-js` hands them to the app as `statusText`.
#[test]
fn a_status_has_the_words_of_its_service() {
    let words = |path: &str, status: u16, own: Option<&str>| {
        let headers = own.map(|own| (REASON.to_owned(), own.to_owned())).into_iter().collect();
        let mut reply = Reply { status, headers, body: Bytes::new() };
        say_the_words(path, &mut reply);
        reply.headers.into_iter().map(|(_, words)| words).collect::<Vec<_>>()
    };
    assert_eq!(words("/rest/v1/tasks", 416, None), ["Requested Range Not Satisfiable"]);
    assert_eq!(words("/realtime/v1/api/broadcast", 422, None), ["Unprocessable Content"]);
    // A function of the project may say others, and a status nobody knows has none.
    assert_eq!(words("/rest/v1/rpc/f", 402, Some("Pay first")), ["Pay first"]);
    assert_eq!(words("/rest/v1/rpc/f", 299, None), [""]);
    for (path, status) in [("/rest/v1/tasks", 200), ("/auth/v1/user", 422), ("/storage/v1/bucket", 416)] {
        assert!(words(path, status, None).is_empty(), "{path} {status}");
    }
}

#[test]
fn a_project_has_one_pool_of_connections() {
    let of = |url: &str| {
        let settings = format!("[project]\nname = \"p\"\n\n[db]\nurl = \"{url}\"\nmax_connections = 3\n");
        let (app, folder) = app(&[("api_maker/config.toml", &settings)]);
        (app, context(&folder))
    };
    let (_app, context) = of("postgresql://postgres@127.0.0.1:1/shop");
    let first = context.pool().unwrap();
    assert!(Arc::ptr_eq(&first, &context.pool().unwrap()));
    assert_eq!(context.most_connections, 3);
    let (_app, context) = of("postgresql://postgres@127.0.0.1:port/shop");
    let refused = context.pool().unwrap_err();
    assert_eq!((refused.status, refused.code.as_str()), (503, "PGRST000"));
}

#[test]
fn the_settings_file_is_the_one_the_supabase_cli_takes() {
    let (toml, jsonc, json) =
        (("supabase/config.toml", "toml"), ("supabase/config.jsonc", "jsonc"), ("supabase/config.json", "json"));
    for (files, expected) in [
        (vec![], None),
        // A folder without settings : what `supabase config convert` leaves behind is none.
        (vec![("supabase/config.toml.bak", "x"), ("supabase/config.jsonc.bak", "x")], None),
        (vec![toml], Some(("config.toml", "toml"))),
        (vec![jsonc], Some(("config.jsonc", "jsonc"))),
        (vec![json], Some(("config.json", "json"))),
        // A JSON file wins over `config.toml`.
        (vec![toml, jsonc], Some(("config.jsonc", "jsonc"))),
        (vec![toml, json], Some(("config.json", "json"))),
    ] {
        let (_app, folder) = app(&files);
        let (own, settings) = read_settings(&folder).unwrap();
        assert_eq!(own, None, "{files:?}");
        assert_eq!(settings.as_ref().map(|file| (file.name, file.text.as_str())), expected, "{files:?}");
    }
    // The settings of API Maker beside them.
    let (_app, folder) = app(&[("api_maker/config.toml", "own"), jsonc]);
    let (own, settings) = read_settings(&folder).unwrap();
    assert_eq!((own.as_deref(), settings.map(|file| file.name)), (Some("own"), Some("config.jsonc")));
}

#[test]
fn two_json_files_are_refused_as_by_the_supabase_cli() {
    for others in [vec![], vec![("supabase/config.toml", "project_id = \"c\"\n")]] {
        let mut files = vec![
            ("supabase/config.json", "{ \"project_id\": \"a\" }"),
            ("supabase/config.jsonc", "{ \"project_id\": \"b\" }"),
        ];
        files.extend(others);
        let (app, folder) = app(&files);
        let expected = format!(
            "{} has a config.json and a config.jsonc : keep the one you use, delete the other",
            app.path().join("supabase").display()
        );
        assert_eq!(read_settings(&folder).unwrap_err(), expected);
        assert_eq!(Context::of_folder(&folder, &|_| None).map(|_| ()).unwrap_err(), expected);
    }
}

#[test]
fn the_engine_runs_the_same_project_of_both_files() {
    let (_first, today) = app(&[("supabase/config.jsonc", TODAY)]);
    let (_second, older) = app(&[("supabase/config.toml", OLDER)]);
    let (today, older) = (context(&today), context(&older));
    assert_eq!(today.project, older.project);
    assert_eq!(today.project.name, "teamboard");
    // The ports, the keys and the database of a local Supabase : the `.env` of the app stays as it is.
    assert_eq!((today.project.port, today.project.panel_port, today.project.mail_port), (54321, 54323, 54324));
    assert_eq!(today.db_url, "postgresql://postgres:postgres@127.0.0.1:54322/postgres");
    assert_eq!(today.db_url, older.db_url);
    assert_eq!(today.keys.anon_key, older.keys.anon_key);
    assert_eq!(today.keys.publishable, [keys::LOCAL_PUBLISHABLE_KEY]);
    assert_eq!(*today.schemas(), ["public", "graphql_public", "reporting", "pgmq_public"]);
    // Every setting of Auth : sign-in, codes, templates of SMS, hooks, providers.
    let settings = auth::Settings::of(&today);
    assert_eq!(format!("{settings:?}"), format!("{:?}", auth::Settings::of(&older)));
    assert!(settings.email && settings.email_confirmations && settings.anonymous && settings.sms);
    assert_eq!(settings.password_length, 8);
    assert_eq!(settings.sms_provider.as_deref(), Some("twilio"));
    assert_eq!(settings.sms_template, "Your TeamBoard code is {{ .Code }}");
    assert_eq!(settings.test_otp.get("15550001111").map(String::as_str), Some("123456"));
    assert_eq!(settings.redirect_urls, ["http://localhost:3000/welcome"]);
    assert_eq!(settings.providers.keys().collect::<Vec<_>>(), ["github"]);
    assert_eq!(settings.hooks.iter().count(), 2);
}

#[test]
fn a_value_of_config_jsonc_comes_from_the_env_files_of_the_project() {
    let settings = r#"{
        "project_id": "demo",
        "api": { "port": "env(MY_API_PORT)", "max_rows": 50 }, // a port of this machine
        "auth": {
            "enable_signup": "env(OPEN_TO_ALL)",
            "external": {
                "github": { "enabled": "env(WITH_GITHUB)", "client_id": "env(GITHUB_ID)", "secret": "env(NOT_SET)" },
                "google": { "enabled": false, "client_id": "g" },
            },
        },
        "edge_runtime": { "secrets": { "FROM_CONFIG": "env(GITHUB_ID)" } },
    }"#;
    let (_app, folder) = app(&[
        ("supabase/config.jsonc", settings),
        ("supabase/.env", "MY_API_PORT=54399\nOPEN_TO_ALL=false\nWITH_GITHUB=true\nGITHUB_ID=12345\n"),
    ]);
    let context = context(&folder);
    assert_eq!((context.project.port, context.project.max_rows), (54399, Some(50)));
    assert_eq!(context.project.external_url, "http://127.0.0.1:54399");
    let settings = auth::Settings::of(&context);
    assert!(!settings.signup);
    assert_eq!(settings.providers.keys().collect::<Vec<_>>(), ["github"]);
    // A text stays a text, whatever it looks like.
    assert_eq!((settings.providers["github"].client(), settings.providers["github"].secret.as_str()), ("12345", ""));
    let secret = functions::secrets(&context).into_iter().find(|secret| secret.name == "FROM_CONFIG").unwrap();
    assert_eq!((secret.value.as_str(), secret.source.as_str()), ("12345", functions::source::CONFIG));
}

#[test]
fn a_settings_file_with_a_mistake_is_said_with_its_place() {
    let (_app, folder) =
        app(&[("supabase/config.jsonc", "{\n  \"project_id\": \"demo\",\n  \"api\": { \"port\": }\n}\n")]);
    let said = Context::of_folder(&folder, &|_| None).map(|_| ()).unwrap_err();
    assert_eq!(said, "supabase/config.jsonc : expected value at line 3 column 20");
}

/// A request of a client of Supabase, with the project's publishable key.
fn asked(context: &Context, path: &str) -> Asked {
    Asked {
        method: "GET".to_owned(),
        path: path.to_owned(),
        query: String::new(),
        headers: vec![("apikey".to_owned(), context.keys.publishable[0].clone())],
        body: Bytes::new(),
        remote: std::net::IpAddr::from([127, 0, 0, 1]),
    }
}

#[tokio::test]
async fn the_data_api_answers_as_supabase_s_gateway_when_it_is_off() {
    // A database nobody answers at : the gateway answers before any database is asked.
    let own = "[db]\nurl = \"postgresql://postgres:postgres@127.0.0.1:1/postgres\"\n";
    let now = chrono::Utc::now().timestamp();
    let (_off, folder) = app(&[
        ("api_maker/config.toml", own),
        ("supabase/config.jsonc", r#"{ "project_id": "off", "api": { "enabled": false } }"#),
    ]);
    let off = Arc::new(context(&folder));
    assert!(!off.project.api_enabled);
    for path in ["/rest/v1/todos", "/rest/v1/", "/rest/v1", "/rest/v1/rpc/who", "/graphql/v1"] {
        let reply = handle_whole(&off, &asked(&off, path), path, now).await;
        assert_eq!(reply.status, 503, "{path}");
        assert_eq!(String::from_utf8_lossy(&reply.body), r#"{"message":"name resolution failed"}"#, "{path}");
        assert_eq!(reply.headers, [("content-type".to_owned(), "application/json; charset=utf-8".to_owned())]);
    }
    // Auth, Storage and the rest stay : only the Data API is off.
    let settings = handle_whole(&off, &asked(&off, "/auth/v1/settings"), "/auth/v1/settings", now).await;
    assert_eq!(settings.status, 200, "{}", String::from_utf8_lossy(&settings.body));
    // On, as in a project which says nothing : PostgREST's answer, which asks the database.
    let (_on, folder) = app(&[("api_maker/config.toml", own), ("supabase/config.jsonc", r#"{ "project_id": "on" }"#)]);
    let on = Arc::new(context(&folder));
    assert!(on.project.api_enabled);
    let reply = handle_whole(&on, &asked(&on, "/rest/v1/todos"), "/rest/v1/todos", now).await;
    assert_ne!(String::from_utf8_lossy(&reply.body), r#"{"message":"name resolution failed"}"#);
}

#[test]
fn slashes_in_a_row_are_one_as_supabase_s_gateway_reads_them() {
    for (said, read) in [
        ("/storage/v1/object/public/photos/fair//hills.jpg", "/storage/v1/object/public/photos/fair/hills.jpg"),
        ("//rest/v1/tasks", "/rest/v1/tasks"),
        ("///rest/v1///tasks//", "/rest/v1/tasks/"),
        ("/rest/v1/tasks", "/rest/v1/tasks"),
        ("/storage/v1/object/a/%2F%2Fb.jpg", "/storage/v1/object/a/%2F%2Fb.jpg"),
        // A request of the S3 protocol is signed with its path
        ("/storage/v1/s3/photos/fair//hills.jpg", "/storage/v1/s3/photos/fair//hills.jpg"),
        ("/storage/v1/s3/photos/../hills.jpg", "/storage/v1/s3/photos/../hills.jpg"),
        // A dot says nothing, two go up : a name which begins with one is a name
        ("/rest/v1/./tasks", "/rest/v1/tasks"),
        ("/rest/v1/a/../tasks", "/rest/v1/tasks"),
        ("/rest/v1/tasks/..", "/rest/v1/"),
        ("/rest/v1/../../../x", "/x"),
        ("/..", "/"),
        ("/auth/v1/.well-known/jwks.json", "/auth/v1/.well-known/jwks.json"),
        ("/storage/v1/object/a/..b/.c", "/storage/v1/object/a/..b/.c"),
        ("/", "/"),
        ("", ""),
    ] {
        assert_eq!(single_slashes(said), read, "{said}");
    }
    for path in ["//rest/v1/tasks", "//auth/v1/token", "///storage/v1/object/a", "//functions/v1/hello"] {
        assert!(is_endpoint(path), "{path}");
    }
    for path in ["//", "//rest", "/x//rest/v1/tasks", "//api//rest/v1"] {
        assert!(!is_endpoint(path), "{path}");
    }
}

#[test]
fn a_key_may_be_in_the_address() {
    let read = |query: &str, header: Option<&str>| {
        let asked = key_from_the_address(Asked {
            method: "GET".to_owned(),
            path: "/rest/v1/tasks".to_owned(),
            query: query.to_owned(),
            headers: header.map(|key| ("apikey".to_owned(), key.to_owned())).into_iter().collect(),
            body: Bytes::new(),
            remote: std::net::Ipv4Addr::LOCALHOST.into(),
        });
        (asked.header("apikey").map(str::to_owned), asked.query)
    };
    let key = Some("sb_publishable_a-b_c".to_owned());
    assert_eq!(read("apikey=sb_publishable_a-b_c", None), (key.clone(), String::new()));
    assert_eq!(
        read("select=id&apikey=sb_publishable_a-b_c&title=eq.a%26b", None),
        (key.clone(), "select=id&title=eq.a%26b".to_owned())
    );
    // Said twice, it is no filter either ; a filter on a column of that name stays one.
    assert_eq!(read("apikey=sb_publishable_a-b_c&id=eq.1", key.as_deref()), (key.clone(), "id=eq.1".to_owned()));
    assert_eq!(read("apikey=eq.1&id=eq.1", key.as_deref()), (key, "apikey=eq.1&id=eq.1".to_owned()));
    assert_eq!(read("my_apikey=eq.1", None), (None, "my_apikey=eq.1".to_owned()));
}

/// Settings of `[auth]` and `[storage]` the Supabase CLI hands to its services.
#[tokio::test]
async fn keys_the_issuer_and_the_switch_of_s3_are_the_ones_of_the_settings() {
    let settings = "project_id = \"own\"\n[auth]\njwt_issuer = \"https://id.example.com\"\nanon_key = \"env(MY_ANON)\"\n\
                    service_role_key = \"the server's\"\npublishable_key = \"sb_publishable_mine\"\nsecret_key = \"sb_secret_mine\"\n\
                    [db]\nport = 1\n[storage.s3_protocol]\nenabled = false\n";
    let own = "[db]\nurl = \"postgresql://u:p@127.0.0.1:1/p\"\n";
    let files =
        [("supabase/config.toml", settings), (".env", "MY_ANON=the visitor's\n"), ("api_maker/config.toml", own)];
    let (_app, folder) = app(&files);
    let context = Arc::new(context(&folder));
    assert_eq!((&*context.keys.anon_key, &*context.keys.service_role_key), ("the visitor's", "the server's"));
    // (The keys such a project had while nobody read these settings go on opening it, on the machine of a developer.)
    assert_eq!(context.keys.publishable, ["sb_publishable_mine", keys::LOCAL_PUBLISHABLE_KEY]);
    assert_eq!(context.keys.secret, ["sb_secret_mine", keys::LOCAL_SECRET_KEY]);
    let on_the_internet = own.replace("[db]", "[api]\nexternal_url = \"https://api.example.com\"\n[db]");
    let (_app, folder) = app(&[("supabase/config.toml", settings), ("api_maker/config.toml", &on_the_internet)]);
    assert_eq!(self::context(&folder).keys.secret, ["sb_secret_mine"], "a key everybody knows opens nothing there");
    // One which was made for the project, and is kept.
    let own = "[db]\nurl = \"postgresql://u:p@127.0.0.1:1/p\"\n[auth]\nsecret_key = \"sb_secret_new\"\n";
    let kept = r#"{ "secret_key": "sb_secret_before", "publishable_key": "sb_publishable_before" }"#;
    let (_app, folder) = app(&[("api_maker/config.toml", own), ("api_maker/data/keys.json", kept)]);
    let kept = self::context(&folder).keys;
    assert_eq!(kept.secret, ["sb_secret_new", "sb_secret_before"]);
    assert_eq!(kept.publishable, ["sb_publishable_before"]);
    let settings = auth::Settings::of(&context);
    assert_eq!(settings.token_issuer, "https://id.example.com");
    assert!(settings.issuer.ends_with("/auth/v1"), "the links of the mails lead to this server");
    let asked = |path: &str| Asked {
        method: "GET".to_owned(),
        path: path.to_owned(),
        query: String::new(),
        headers: vec![("apikey".to_owned(), "sb_secret_mine".to_owned())],
        body: Bytes::new(),
        remote: std::net::Ipv4Addr::LOCALHOST.into(),
    };
    let path = "/storage/v1/s3/files";
    let off = handle_whole(&context, &asked(path), path, 0).await;
    let said: serde_json::Value = serde_json::from_slice(&off.body).expect("the words of Storage");
    assert_eq!((off.status, &said["message"]), (404, &serde_json::json!("Route GET:/s3/files not found")));
    // The document of the issuer names it, with its addresses below it.
    let path = "/auth/v1/.well-known/openid-configuration";
    let document = handle_whole(&context, &asked(path), path, 0).await;
    let document: serde_json::Value = serde_json::from_slice(&document.body).expect("a document");
    assert_eq!(document["issuer"], "https://id.example.com");
    assert_eq!(document["jwks_uri"], "https://id.example.com/.well-known/jwks.json");
}

/// What a project asks for and does not get is named : in `supabase/config.toml`, and in the file of API Maker.
#[test]
fn settings_which_do_nothing_are_named_with_their_file() {
    let supabase =
        "project_id = \"loud\"\n[auth]\nsite_url = \"https://a.example\"\n[auth.web3.solana]\nenabled = true\n";
    let own = "[mail]\nsending = \"catcher\"\nsendig = \"hook\"\n";
    let (_app, folder) = app(&[("supabase/config.toml", supabase), ("api_maker/config.toml", own)]);
    let missed: Vec<(String, String)> =
        missed_settings(&folder).into_iter().map(|(file, missed)| (file, missed.settings.join(" "))).collect();
    let named = |file: &str, name: &str| (file.to_owned(), name.to_owned());
    assert_eq!(
        missed,
        [named("supabase/config.toml", "auth.web3.solana.enabled"), named("api_maker/config.toml", "mail.sendig")]
    );
}
