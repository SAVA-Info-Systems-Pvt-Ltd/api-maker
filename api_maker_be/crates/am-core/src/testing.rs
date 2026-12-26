//! What the tests of the crate share.

use std::sync::Arc;

use crate::app::App;

/// An application which never reaches a Redis, on an embedded store in memory which nothing writes : for the work which
/// asks neither (writing files of git, environments of sandboxes, routes which only read settings). The folder is its
/// application root, gone with the value.
pub(crate) async fn app() -> (Arc<App>, tempfile::TempDir) {
    app_with(&[]).await
}

/// Names with their values : variables of the environment, or arguments of the command line.
type Pairs<'a> = Vec<(&'a str, &'a str)>;

/// The tests of the crate share one Redis : a flush of the keys under `AM:temp:internal` and of the kept answers and the
/// keys of code under `AM:temp:user` (every save of a secret makes both : [`crate::sites::hooks::common::flush_all_caches`])
/// takes the keys of every other test which runs then. A flush takes this lock shared ; a test which counts on its keys
/// staying (the count of the sign ins of an address, the keys an account removed leaves to another, a key its code
/// keeps and reads back) holds it alone meanwhile, and makes no flush itself then.
pub(crate) static INTERNAL_KEYS: tokio::sync::RwLock<()> = tokio::sync::RwLock::const_new(());

/// What a pull of git tells the other servers waits for the end of the pull, and the end of one tells what waited for any pull of
/// the process : a test holds this lock from the beginning of a pull to its end.
pub(crate) static PULLS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// [`app`] with more variables of the environment (`am__sandbox__removeSandboxInactiveSinceMinutes`, …). One whose
/// name begins with `--` is an argument of the command line instead (`("--ACCESS_TOKEN", "abcd")`).
pub(crate) async fn app_with(more: &[(&str, &str)]) -> (Arc<App>, tempfile::TempDir) {
    let root = tempfile::tempdir().expect("a temporary folder");
    let (args, more): (Pairs<'_>, Pairs<'_>) = more.iter().partition(|(name, _)| name.starts_with("--"));
    let process_env: am_settings::EnvMap = [
        ("am__dataStore", "sqlite::memory:"),
        ("am__passCommunication", "communication"),
        ("am__passJWT", "jwt"),
        ("am__passDBEncryptDecrypt", "db"),
        ("am__redisInternal", r#"{nodes: [{port: 1, host: "127.0.0.1", pass: ""}]}"#),
    ]
    .into_iter()
    .chain(more)
    .map(|(name, value)| (name.to_owned(), value.to_owned()))
    .collect();
    let options = am_settings::LoadOptions {
        app_root: root.path().to_path_buf(),
        args: args.into_iter().map(|(name, value)| format!("{name}={value}")).collect(),
        process_env,
        run_mode: am_settings::RunMode::ApiMaker,
    };
    let settings = Arc::new(am_settings::Settings::load(options).expect("settings"));
    let store_options = am_internal_db::StoreOptions { create: true, ..am_internal_db::StoreOptions::default() };
    let meta =
        Arc::new(am_meta::MetaStore::connect("sqlite::memory:", &store_options).await.expect("a store in memory"));
    (App::new(settings, meta), root)
}

/// Takes the folder a runner of a test worked in away, once the runner is stopped. What it started may outlive it for a
/// moment and write there meanwhile : tried again.
pub(crate) fn remove_folder(folder: &std::path::Path) {
    for _ in 0..50 {
        match std::fs::remove_dir_all(folder) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            _ => return,
        }
    }
}

/// Whether Node.js is installed on this machine : a server whose sandboxes are processes of it (`AM_SANDBOX_HOST=local`)
/// can run code then.
pub(crate) fn has_node() -> bool {
    std::process::Command::new("node").arg("--version").output().is_ok_and(|output| output.status.success())
}

/// The settings of an installation which runs code of an account on the Node.js of this machine, when it has one : a sandbox
/// of Docker would be a container of the server of development of this machine by its name, and an image for it.
pub(crate) fn code_runs_here() -> &'static [(&'static str, &'static str)] {
    if has_node() { &[("AM_SANDBOX_HOST", "local")] } else { &[] }
}

/// The store of the test `name` : `AM_TEST_STORE` when it names a MongoDB (a scratch database of the test's own), else
/// an embedded store of the test's own (`sqlite::memory:`, the default : the tests which need a store always run).
///
///   AM_TEST_STORE='mongodb://user:pass@127.0.0.1:27017/am_core_test?authSource=admin' cargo test -p am-core
pub(crate) fn test_store(name: &str) -> String {
    match std::env::var("AM_TEST_STORE") {
        Ok(url) if url.trim().starts_with("mongodb") => scratch_database(url.trim(), name),
        _ => "sqlite::memory:".to_owned(),
    }
}

/// An application with a real store of its own, empty at the start : [`test_store`] (the embedded store, or the
/// scratch database `AM_TEST_STORE` names, with `name` added to its name). Always `Some` : the `Option` stays for the
/// tests written when a store needed a server.
///
/// `more` : more variables of the environment (a key of the right length, …). One whose name begins with `--` is an
/// argument of the command line instead (`("--ACCESS_TOKEN", "abcd")` : what only the command line can say).
pub(crate) async fn app_on_store_with(name: &str, more: &[(&str, &str)]) -> Option<(Arc<App>, tempfile::TempDir)> {
    let connection = test_store(name);
    // The folder of the application is named after the test : what a test leaves is found by its name.
    let root = tempfile::Builder::new().prefix(&format!("am-{name}-")).tempdir().expect("a temporary folder");
    let (args, more): (Pairs<'_>, Pairs<'_>) = more.iter().partition(|(name, _)| name.starts_with("--"));
    let process_env: am_settings::EnvMap = [
        ("am__dataStore", connection.as_str()),
        ("am__passCommunication", "communication"),
        ("am__passJWT", "jwt"),
        ("am__passDBEncryptDecrypt", "db"),
        ("am__redisInternal", r#"{nodes: [{port: 1, host: "127.0.0.1", pass: ""}]}"#),
    ]
    .into_iter()
    .chain(more)
    .map(|(name, value)| (name.to_owned(), value.to_owned()))
    .collect();
    let options = am_settings::LoadOptions {
        app_root: root.path().to_path_buf(),
        args: args.into_iter().map(|(name, value)| format!("{name}={value}")).collect(),
        process_env,
        run_mode: am_settings::RunMode::ApiMaker,
    };
    let settings = Arc::new(am_settings::Settings::load(options).expect("settings"));
    let store_options = am_internal_db::StoreOptions { create: true, ..am_internal_db::StoreOptions::default() };
    let meta = Arc::new(
        am_meta::MetaStore::connect(&connection, &store_options).await.expect("a store URL which names a database"),
    );
    meta.database().drop().await.expect("the scratch database is emptied");
    Some((App::new(settings, meta), root))
}

/// Another server of the installation of `app` : the same store and the same Redis (a cache of its own), a folder of
/// its own, and more variables of the environment (`uniqueServerId` : two servers of one machine are told apart by
/// their ids). Nothing of the store is removed. For what every server of an installation does.
pub(crate) async fn another_server(app: &App, more: &[(&str, &str)]) -> (Arc<App>, tempfile::TempDir) {
    let root = tempfile::tempdir().expect("a temporary folder");
    let mut process_env = app.settings.layers.process_env.clone();
    for (name, value) in more {
        process_env.insert((*name).to_owned(), (*value).to_owned());
    }
    let options = am_settings::LoadOptions {
        app_root: root.path().to_path_buf(),
        args: Vec::new(),
        process_env,
        run_mode: am_settings::RunMode::ApiMaker,
    };
    let settings = Arc::new(am_settings::Settings::load(options).expect("settings"));
    let meta = Arc::new(am_meta::MetaStore::new(app.meta.database().clone()));
    (App::new(settings, meta), root)
}

/// The MongoDB server of the instances of the tests (`AM_TEST_MONGODB`) : the databases of accounts, apart from the
/// store of API Maker. The tests which call this read the variable first.
pub(crate) async fn mongodb_of_instances() -> mongodb::Client {
    let server = std::env::var("AM_TEST_MONGODB").expect("AM_TEST_MONGODB names the MongoDB of the instances");
    mongodb::Client::with_uri_str(&server).await.expect("a client of the MongoDB of the instances")
}

/// The key the secrets of a test installation are encrypted for the database with : of the length the settings ask for.
pub(crate) const DB_KEY: &str = "0123456789abcdef0123456789abcdef";

/// An installation of its own : [`app_on_store_with`] whose Redis is a real one too (`AM_TEST_REDIS=host:port`),
/// with the settings of the root user made. For what an installation does as a whole and no shared database can be
/// used for : the settings of the root user, the sign in, the second factors. `None` without the two variables.
///
/// Nothing of it runs code of an account : no sandbox is started.
pub(crate) async fn installation(name: &str) -> Option<(Arc<App>, tempfile::TempDir)> {
    installation_with(name, &[]).await
}

/// [`installation`], with more variables of the environment (a setting the test needs to be another).
///
/// A test whose installation does run code of an account removes the sandboxes it started before it ends, by their
/// account ([`am_sandbox::Sandboxes::remove_account`]) : by their names they are the ones of any server of this
/// machine on the same port.
pub(crate) async fn installation_with(name: &str, settings: &[(&str, &str)]) -> Option<(Arc<App>, tempfile::TempDir)> {
    let redis = std::env::var("AM_TEST_REDIS").ok()?;
    let (host, port) = redis.split_once(':')?;
    let nodes = format!(r#"{{nodes: [{{port: {port}, host: "{host}", pass: ""}}]}}"#);
    // The captcha is asked as a release build asks for it : a debug build asks for none without `AM_CAPTCHA`.
    let mut more = vec![
        ("am__passDBEncryptDecrypt", DB_KEY),
        ("am__redisInternal", nodes.as_str()),
        (crate::sites::users::captcha::ASKED_ENV, "true"),
    ];
    more.extend_from_slice(settings);
    let (app, root) = app_on_store_with(name, &more).await?;
    crate::sites::settings::ensure(&app).await.expect("the settings of the root user");
    Some((app, root))
}

/// A person of the admin panel, stored as the panel stores one : its password encrypted for the database. Gives the
/// person as its token names it (`_id`, `email`, `userType`, `active`).
pub(crate) async fn person(app: &App, kind: &str, email: &str, password: &str) -> bson::Document {
    let id = bson::oid::ObjectId::new();
    let stored = am_crypto::fixed_iv::encrypt(password, &app.settings.am.pass_db_encrypt_decrypt)
        .expect("a key of the right length");
    let name = email.split('@').next().unwrap_or_default();
    let user = bson::doc! {
        "_id": id, "guid": id.to_hex(), "name": name, "email": email, "password": stored, "userType": kind, "apiPath": name, "active": true,
        "createdAt": bson::DateTime::now(), "updatedAt": bson::DateTime::now(), "__v": 0,
    };
    app.meta
        .database()
        .collection::<bson::Document>(crate::app::collection::USERS)
        .insert_one(&user)
        .await
        .expect("the person is stored");
    app.meta.cache().invalidate(crate::app::collection::USERS);
    bson::doc! { "_id": id.to_hex(), "name": name, "email": email, "userType": kind, "active": true }
}

/// The person `id` as the store has it now, when it is active : what the tests read past the cache.
pub(crate) async fn fresh_user(app: &App, id: bson::oid::ObjectId) -> crate::error::Outcome<Option<bson::Document>> {
    app.meta
        .database()
        .collection::<bson::Document>(crate::app::collection::USERS)
        .find_one(bson::doc! { "_id": id, "active": true })
        .await
        .map_err(|error| crate::error::Thrown::exception(error.to_string()))
}

/// An installation with one account (`apiPath` the name of the test) whose instance `db` of `kind` reaches `server`.
pub(crate) struct Installation {
    pub(crate) app: Arc<App>,
    pub(crate) account: String,
    _root: tempfile::TempDir,
}

impl Installation {
    /// The installation, on a store of its own, with the Redis `AM_TEST_REDIS` names when it is set.
    pub(crate) async fn of(test: &str, kind: &str, server: &str) -> Option<Self> {
        use crate::app::collection;
        use bson::oid::ObjectId;

        let redis = std::env::var("AM_TEST_REDIS").ok().and_then(|redis| {
            let (host, port) = redis.split_once(':')?;
            Some(format!(r#"{{nodes: [{{port: {port}, host: "{host}", pass: ""}}]}}"#))
        });
        let more: Vec<(&str, &str)> = redis.iter().map(|nodes| ("am__redisInternal", nodes.as_str())).collect();
        let (app, root) = app_on_store_with(test, &more).await?;
        let user_id = ObjectId::new();
        let user = bson::doc! {
            "_id": user_id, "apiPath": test, "email": "dev@shop.test", "userType": "ADMIN", "active": true,
        };
        let database = app.meta.database();
        database.collection::<bson::Document>(collection::USERS).insert_one(user).await.expect("the account");
        let instance = bson::doc! {
            "_id": ObjectId::new(), "user": user_id, "active": true, "name": "db", "type": kind,
            "connectionStringForTesting": server,
        };
        database.collection::<bson::Document>(collection::INSTANCES).insert_one(instance).await.expect("the instance");
        Some(Self { app, account: user_id.to_hex(), _root: root })
    }

    /// Removes what the installation kept : its store is emptied.
    pub(crate) async fn end(self) {
        let _ = self.app.meta.database().drop().await;
    }

    /// Runs a statement on a database of the instance, through the engine's driver : the rows.
    pub(crate) async fn sql(&self, database: &str, sql: &str) -> Result<Vec<bson::Document>, String> {
        use crate::app::collection;

        let account = bson::oid::ObjectId::parse_str(&self.account).expect("an id");
        let user = self
            .app
            .find_one(collection::USERS, bson::doc! { "_id": account })
            .await
            .expect("read")
            .expect("the account");
        let instance =
            crate::sites::instances::active_instance(&self.app, &bson::Bson::String("db".to_owned()), account)
                .await
                .expect("read")
                .expect("the instance");
        let (am, engine) = crate::sites::instances::reach(&self.app, &user, instance, database, "")
            .await
            .map_err(|thrown| crate::system::indexes::said(&thrown))?;
        let answer = engine
            .plain(&self.app, &am, database, &bson::Bson::String(sql.to_owned()))
            .await
            .map_err(|thrown| crate::system::indexes::said(&thrown))?;
        Ok(rows_of(answer))
    }
}

/// The rows of what a driver answered a statement with : a list of rows, the first list of several, or the `rows` (the
/// `recordset`) of an object.
fn rows_of(answer: bson::Bson) -> Vec<bson::Document> {
    use bson::Bson;

    let documents = |items: &[Bson]| items.iter().filter_map(Bson::as_document).cloned().collect::<Vec<_>>();
    match answer {
        Bson::Array(items) => match items.first() {
            Some(Bson::Array(first)) => documents(first),
            _ => documents(&items),
        },
        Bson::Document(answer) => match (answer.get("recordset"), answer.get("rows")) {
            (Some(Bson::Array(rows)), _) | (None, Some(Bson::Array(rows))) => documents(rows),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// The first value of the first row, as a text.
pub(crate) fn first(rows: &[bson::Document]) -> String {
    rows.first()
        .and_then(|row| row.iter().next())
        .map(|(_, value)| am_value::js::value::to_text(value))
        .unwrap_or_default()
}

/// Runs the work of a test as the server runs a request : on threads with the stack of its workers
/// ([`crate::WORKER_STACK`]), a runtime of 4 of them. The thread of a test has 2 MiB, which a deep call outgrows in a
/// build which is not optimised (the pages of a website which reads its data from MongoDB took between 2 and 3 MiB).
/// A panic of the work is the test's.
pub(crate) fn on_a_worker_stack<F, Fut>(work: F)
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: std::future::Future<Output = ()>,
{
    let name = std::thread::current().name().unwrap_or("a test").to_owned();
    let ran = std::thread::Builder::new()
        .name(name)
        .stack_size(crate::WORKER_STACK)
        .spawn(move || {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(4)
                .thread_stack_size(crate::WORKER_STACK)
                .enable_all()
                .build()
                .expect("the runtime of the test");
            runtime.block_on(work());
        })
        .expect("the thread of the test")
        .join();
    if let Err(panic) = ran {
        std::panic::resume_unwind(panic);
    }
}

/// Removes the scratch database of a test, so a run leaves nothing on the server.
pub(crate) async fn drop_database(app: &App) {
    app.meta.database().drop().await.expect("the scratch database is removed");
}

/// Runs a test again in a process of its own, unless this process is that one : the test passes when that one
/// passes. Gives whether the test was run elsewhere. For what a test says of the whole process, such as what is in
/// its memory, which the other tests of the crate would change under it in the process they share. `test` is the
/// whole name of the test (`engine::mysql::tests::name`).
pub(crate) fn ran_alone(test: &str) -> bool {
    ran_alone_with(test, &[])
}

/// [`ran_alone`], with these variables in the environment of that process : for what reads its environment.
pub(crate) fn ran_alone_with(test: &str, environment: &[(&str, &std::ffi::OsStr)]) -> bool {
    if std::env::var("AM_TEST_ALONE").is_ok_and(|alone| alone == test) {
        return false;
    }
    let program = std::env::current_exe().expect("the program of the tests is known");
    let done = std::process::Command::new(program)
        .args(["--exact", test, "--test-threads=1"])
        .env("AM_TEST_ALONE", test)
        .envs(environment.iter().copied())
        .output()
        .expect("the program of the tests runs again");
    let printed = String::from_utf8_lossy(&done.stdout);
    // `--exact` with a name which is no test runs nothing, and passes.
    assert!(
        done.status.success() && printed.contains("test result: ok. 1 passed;"),
        "{test} in a process of its own :\n{printed}{}",
        String::from_utf8_lossy(&done.stderr)
    );
    true
}

/// A connection string with `_<name>` added to the name of its database.
pub(crate) fn scratch_database(connection: &str, name: &str) -> String {
    let (address, options) = match connection.split_once('?') {
        Some((address, options)) => (address, Some(options)),
        None => (connection, None),
    };
    let named = format!("{address}_{name}");
    match options {
        Some(options) => format!("{named}?{options}"),
        None => named,
    }
}

/// A mail server for tests : it takes what is sent to it (no TLS), and keeps the messages.
pub(crate) struct MailServer {
    pub(crate) port: u16,
    /// The messages which arrived, each as the lines the client sent after `DATA`.
    pub(crate) received: Arc<parking_lot::Mutex<Vec<String>>>,
}

/// How a [`MailServer`] behaves.
#[derive(Debug, Clone, Default)]
pub(crate) struct MailOptions {
    /// The ways to sign in it offers (`"PLAIN LOGIN"`), none when empty.
    pub(crate) auth: &'static str,
    /// The password it takes (any when empty).
    pub(crate) password: &'static str,
    /// A recipient it refuses.
    pub(crate) refused_recipient: &'static str,
}

impl MailServer {
    pub(crate) async fn start(options: MailOptions) -> Self {
        use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let port = listener.local_addr().expect("an address").port();
        let received = Arc::new(parking_lot::Mutex::new(Vec::new()));
        let kept = Arc::clone(&received);
        tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else { return };
                let (options, kept) = (options.clone(), Arc::clone(&kept));
                tokio::spawn(async move {
                    let (read, mut write) = stream.into_split();
                    let mut lines = tokio::io::BufReader::new(read).lines();
                    let _ = write.write_all(b"220 mail.test ESMTP\r\n").await;
                    let decoded = |text: &str| {
                        String::from_utf8(am_value::base64::decode_like_node(text.trim())).unwrap_or_default()
                    };
                    while let Ok(Some(line)) = lines.next_line().await {
                        let upper = line.to_uppercase();
                        let answer: String = if upper.starts_with("EHLO") {
                            if options.auth.is_empty() {
                                "250 mail.test\r\n".to_owned()
                            } else {
                                format!("250-mail.test\r\n250 AUTH {}\r\n", options.auth)
                            }
                        } else if upper.starts_with("AUTH PLAIN") {
                            let given = decoded(line.get(11..).unwrap_or_default());
                            let password = given.rsplit('\0').next().unwrap_or_default().to_owned();
                            if options.password.is_empty() || password == options.password {
                                "235 2.7.0 accepted\r\n".to_owned()
                            } else {
                                "535 5.7.8 wrong user name or password\r\n".to_owned()
                            }
                        } else if upper.starts_with("AUTH LOGIN") {
                            let _ = write.write_all(b"334 VXNlcm5hbWU6\r\n").await;
                            let _username = lines.next_line().await;
                            let _ = write.write_all(b"334 UGFzc3dvcmQ6\r\n").await;
                            let password =
                                lines.next_line().await.ok().flatten().map(|sent| decoded(&sent)).unwrap_or_default();
                            if options.password.is_empty() || password == options.password {
                                "235 2.7.0 accepted\r\n".to_owned()
                            } else {
                                "535 5.7.8 wrong user name or password\r\n".to_owned()
                            }
                        } else if upper.starts_with("MAIL FROM") {
                            "250 2.1.0 sender ok\r\n".to_owned()
                        } else if upper.starts_with("RCPT TO") {
                            if !options.refused_recipient.is_empty() && line.contains(options.refused_recipient) {
                                "550 5.1.1 no such user here\r\n".to_owned()
                            } else {
                                "250 2.1.5 recipient ok\r\n".to_owned()
                            }
                        } else if upper.starts_with("DATA") {
                            let _ = write.write_all(b"354 end with a dot\r\n").await;
                            let mut message = String::new();
                            while let Ok(Some(line)) = lines.next_line().await {
                                if line == "." {
                                    break;
                                }
                                message.push_str(&line);
                                message.push('\n');
                            }
                            kept.lock().push(message);
                            "250 2.0.0 queued\r\n".to_owned()
                        } else if upper.starts_with("QUIT") {
                            let _ = write.write_all(b"221 2.0.0 bye\r\n").await;
                            return;
                        } else {
                            "502 5.5.2 not understood\r\n".to_owned()
                        };
                        if write.write_all(answer.as_bytes()).await.is_err() {
                            return;
                        }
                    }
                });
            }
        });
        Self { port, received }
    }

    /// The last message which arrived, as a person reads it : its headers, then the text of each of its parts (they
    /// travel as base64).
    pub(crate) fn last(&self) -> String {
        let message = self.received.lock().last().cloned().unwrap_or_default();
        let mut read = String::new();
        let mut lines = message.lines();
        while let Some(line) = lines.next() {
            read.push_str(line);
            read.push('\n');
            if line.trim() != "Content-Transfer-Encoding: base64" {
                continue;
            }
            // The part : an empty line, then base64 up to the next boundary.
            let encoded: String = lines
                .by_ref()
                .skip_while(|line| !line.is_empty())
                .skip(1)
                .take_while(|line| !line.starts_with("--"))
                .collect();
            read.push_str(&String::from_utf8_lossy(&am_value::base64::decode_like_node(&encoded)));
            read.push('\n');
        }
        read
    }
}

/// A request a [`mock_http`] server got.
#[derive(Debug, Clone, Default)]
pub(crate) struct MockAsked {
    /// `GET`, `POST`…
    pub method: String,
    /// The path, without the query.
    pub path: String,
    /// The query, without `?`.
    pub query: String,
    /// The headers, their names in small letters.
    pub headers: Vec<(String, String)>,
    /// The body.
    pub body: Vec<u8>,
}

impl MockAsked {
    /// A header by its name (small letters).
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(found, _)| found == name).map(|(_, value)| value.as_str())
    }

    /// The pairs of the query, or of a form body.
    pub(crate) fn pairs(text: &str) -> Vec<(String, String)> {
        url::form_urlencoded::parse(text.as_bytes())
            .map(|(name, value)| (name.into_owned(), value.into_owned()))
            .collect()
    }

    /// A pair of the query or of the form body by its name.
    pub(crate) fn value(&self, name: &str) -> Option<String> {
        Self::pairs(&self.query)
            .into_iter()
            .chain(Self::pairs(&String::from_utf8_lossy(&self.body)))
            .find(|(found, _)| found == name)
            .map(|(_, value)| value)
    }
}

/// What a [`mock_http`] server answers : the status, the headers, the body.
pub(crate) type MockAnswer = (u16, Vec<(String, String)>, Vec<u8>);

/// A JSON answer of a [`mock_http`] server.
pub(crate) fn mock_json(status: u16, body: &serde_json::Value) -> MockAnswer {
    (status, vec![("content-type".to_owned(), "application/json".to_owned())], body.to_string().into_bytes())
}

/// A small HTTP/1.1 server of the tests, on a free port of 127.0.0.1 : every request it gets is kept and answered by
/// `answer`. Gives its address (`http://127.0.0.1:port`) and the requests it got.
pub(crate) async fn mock_http<F>(answer: F) -> (String, Arc<parking_lot::Mutex<Vec<MockAsked>>>)
where
    F: Fn(&MockAsked) -> MockAnswer + Send + Sync + 'static,
{
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let address = socket.local_addr().expect("an address");
    let seen = Arc::new(parking_lot::Mutex::new(Vec::new()));
    let kept = Arc::clone(&seen);
    let answer = Arc::new(answer);
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = socket.accept().await {
            let kept = Arc::clone(&kept);
            let answer = Arc::clone(&answer);
            tokio::spawn(async move {
                let mut read = Vec::new();
                let mut buffer = [0_u8; 8192];
                loop {
                    let Ok(count) = stream.read(&mut buffer).await else { return };
                    if count == 0 {
                        return;
                    }
                    read.extend_from_slice(&buffer[..count]);
                    let Some(end) = read.windows(4).position(|window| window == b"\r\n\r\n") else { continue };
                    let head = String::from_utf8_lossy(&read[..end]).into_owned();
                    let mut lines = head.split("\r\n");
                    let first = lines.next().unwrap_or_default().to_owned();
                    let headers: Vec<(String, String)> = lines
                        .filter_map(|line| line.split_once(':'))
                        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
                        .collect();
                    let length = headers
                        .iter()
                        .find(|(name, _)| name == "content-length")
                        .and_then(|(_, value)| value.parse::<usize>().ok())
                        .unwrap_or(0);
                    if read.len() < end + 4 + length {
                        continue;
                    }
                    let mut words = first.split(' ');
                    let method = words.next().unwrap_or_default().to_owned();
                    let target = words.next().unwrap_or_default();
                    let (path, query) = target.split_once('?').unwrap_or((target, ""));
                    let asked = MockAsked {
                        method,
                        path: path.to_owned(),
                        query: query.to_owned(),
                        headers,
                        body: read[end + 4..end + 4 + length].to_vec(),
                    };
                    let (status, more, body) = answer(&asked);
                    kept.lock().push(asked);
                    let mut reply =
                        format!("HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n", body.len());
                    for (name, value) in more {
                        reply.push_str(&format!("{name}: {value}\r\n"));
                    }
                    reply.push_str("\r\n");
                    let mut bytes = reply.into_bytes();
                    bytes.extend_from_slice(&body);
                    let _ = stream.write_all(&bytes).await;
                    return;
                }
            });
        }
    });
    (format!("http://{address}"), seen)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_has_the_embedded_store_unless_a_mongodb_is_named() {
        // Read as the tests of the crate read it : whatever the variable, a store.
        let store = test_store("x");
        assert!(store == "sqlite::memory:" || store.starts_with("mongodb"), "{store}");
    }

    #[test]
    fn every_test_gets_a_scratch_database_of_its_own() {
        assert_eq!(
            scratch_database("mongodb://u:p@h:1/am_core_test?authSource=admin", "x"),
            "mongodb://u:p@h:1/am_core_test_x?authSource=admin"
        );
        assert_eq!(scratch_database("mongodb://h/am_core_test", "settings"), "mongodb://h/am_core_test_settings");
    }
}
