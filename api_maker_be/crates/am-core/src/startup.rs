//! What the Node.js backend does to the data of an installation when it starts, done the same way here : the users
//! an installation comes with (`FillDataInDB`), and the migrations of API Maker's own data
//! (`MigrationUtils.migrate` of `0_MigrationList`). An installation the Node.js backend never started can be
//! signed in to.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use bson::{Bson, Document, doc};

use am_value::js::value::to_text;

use crate::app::App;
use crate::sites::generic;
use crate::sites::models::Model;

/// Whether the process was asked to start again (`RESTART_ALL_PROCESSES`, or `RESTART_TARGETED_PROCESSES` for it) :
/// it stops as it stops for a signal, then starts again as it was started. The Node.js backend leaves the
/// starting again to its cluster module; this process is its own.
#[derive(Debug, Default)]
pub struct Restart {
    asked: std::sync::atomic::AtomicBool,
    told: tokio::sync::Notify,
}

impl Restart {
    /// Asks the process to start again.
    pub fn ask(&self) {
        self.asked.store(true, std::sync::atomic::Ordering::SeqCst);
        self.told.notify_waiters();
    }

    /// Whether the process was asked to start again.
    #[must_use]
    pub fn is_asked(&self) -> bool {
        self.asked.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Completes when the process is asked to start again.
    pub async fn wait(&self) {
        loop {
            let told = self.told.notified();
            if self.is_asked() {
                return;
            }
            told.await;
        }
    }
}

/// The fewest bytes of a secret tokens are signed with : what HMAC with SHA-256 asks of its key (RFC 7518, 3.2). A
/// shorter one is found by trying, from one token, by whoever holds it.
const FEWEST_BYTES_OF_A_TOKEN_SECRET: usize = 32;

/// What a server says when it starts about settings which are right for a machine of development and wrong for one
/// people rely on : each a line of its log. Nothing keeps the server from starting.
#[must_use]
pub fn warnings_of(settings: &am_settings::Settings) -> Vec<String> {
    let mut warnings = Vec::new();
    if !settings.access_token.is_empty() {
        warnings.push(
            "This server was started with an access token (--ACCESS_TOKEN) : whoever sends it is let in as the \
             installation itself, without signing in, and it is taken in place of the captcha of the sign in. It is for \
             the API test sheets and for development : start a server people rely on without it."
                .to_owned(),
        );
    }
    let secret = settings.am.pass_jwt.len();
    if secret < FEWEST_BYTES_OF_A_TOKEN_SECRET {
        warnings.push(format!(
            "The secret the tokens of the admin panel are signed with (passJWT) is {secret} bytes long : a secret of \
             fewer than {FEWEST_BYTES_OF_A_TOKEN_SECRET} bytes can be found by trying, from one token. Set a long \
             random one (a new value signs everybody out of the admin panel)."
        ));
    }
    if let Some(host) = reached_without_tls(&settings.am.be_host_port) {
        warnings.push(format!(
            "The admin panel and the APIs are reached at '{host}' without TLS (BE_HOST_PORT begins with http://). The \
             encrypted channel of the admin panel keeps what it sends from who only listens ; it does not prove who \
             answers, and the APIs have no such channel at all. Put a proxy with a certificate in front of the server \
             and name its https:// address."
        ));
    }
    let env_file = settings.env_path.as_ref().and_then(|path| std::fs::read_to_string(path).ok());
    for name in env_file.iter().flat_map(|source| am_settings::names_with_escaped_quotes(source)) {
        warnings.push(format!(
            "The value of {name} in the .env file stands between \" and holds \\\" : a .env file has no escape for a quote, so \
             the backslashes are a part of the value. Put a value with \" in it between ' instead, like {name}='{{\"a\":1}}'."
        ));
    }
    warnings
}

/// The host of an address which is reached without TLS by other machines : `http://` and a host which is not this
/// machine. `None` for `https://`, for this machine (`localhost`, an address of the loopback), and for the address
/// which stands for whatever host the browser opened the admin panel with (`__ip_address__` : nothing says here
/// which one it will be).
fn reached_without_tls(address: &str) -> Option<&str> {
    let rest = address.trim().strip_prefix("http://").or_else(|| {
        // The scheme of an address is read in any case.
        let (scheme, rest) = address.trim().split_once("://")?;
        scheme.eq_ignore_ascii_case("http").then_some(rest)
    })?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let authority = authority.rsplit('@').next().unwrap_or_default();
    // An address of IPv6 stands between brackets, its port after them.
    let host = match authority.strip_prefix('[') {
        Some(bracketed) => bracketed.split(']').next().unwrap_or_default(),
        None => authority.rsplit_once(':').map_or(authority, |(host, _)| host),
    };
    let of_this_machine = host.eq_ignore_ascii_case("localhost")
        || host.to_ascii_lowercase().ends_with(".localhost")
        || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback());
    (!host.is_empty() && !of_this_machine && host != "__ip_address__").then_some(host)
}

/// The migrations of API Maker's own data, by version, with the name of their file (`0_MigrationList.getList`).
/// The one there is does nothing : it marks the data as the data of this version.
const MIGRATIONS: [(f64, &str); 1] = [(1.1, "1.1___init.js")];

/// The collection the migrations which ran are noted in.
const MIGRATIONS_COLLECTION: &str = "am_migrations";

/// The lock one process of the installation runs the migrations under (`migrationLockKey`), for two minutes.
const MIGRATION_LOCK: &str = "AM:important:lock:migration";
const MIGRATION_LOCK_HOLD: Duration = Duration::from_secs(2 * 60);

/// The lock the users an installation comes with, and the default secrets of its accounts, are made under, by one
/// process of the installation at a time : two servers of a new installation which start at the same moment would
/// each find no root user and make one. The one which waited finds what the other made.
pub(crate) const DEFAULT_USERS_LOCK: &str = "AM:important:lock:default-users";
/// How long it is held at most : the users, then what a new account gets (its sample data too), while the program of
/// the tools may still be starting.
pub(crate) const DEFAULT_USERS_LOCK_HOLD: Duration = Duration::from_secs(2 * 60);

/// The users of an installation, created when the installation has none of their kind (`FillDataInDB.loadData`) :
/// the root user and the first administrator, each with a password of the file the settings name
/// (`importDefaultUsers`). An administrator gets what every new account gets.
pub fn default_users(app: &Arc<App>) {
    let app = Arc::clone(app);
    // Said before the task starts : the project's account is read after them ([`crate::supabase::Holder`]).
    app.supabase.users_making();
    tokio::spawn(async move {
        if let Err(error) = create_default_users(&app).await {
            tracing::error!(%error, "the default users could not be created");
        }
        app.supabase.users_made();
        default_secrets(&app).await;
    });
}

/// Whether a new administrator gets the sample data (custom APIs, a WebSocket event, a utility class…) : not on a
/// server started for the project of an app (`am__project`), whose account's items are the files of the app : the
/// samples would be written into its folder.
#[must_use]
pub fn samples_for_new_admins(settings: &am_settings::AmSettings) -> bool {
    settings.project.trim().is_empty()
}

/// How many times the default secrets are tried, and how long apart : the code of a secret is compiled by the
/// program of the tools, which may not answer yet when the server has just started.
const DEFAULT_SECRET_TRIES: u32 = 24;
const BETWEEN_DEFAULT_SECRET_TRIES: Duration = Duration::from_secs(5);

/// Every account has a default secret (`isDefault`) : the very first start makes the one of the first administrator,
/// and a start makes the ones an earlier start could not make. Tried again for a while : what still fails is logged.
async fn default_secrets(app: &Arc<App>) {
    for attempt in 1..=DEFAULT_SECRET_TRIES {
        let not_made = match crate::sites::hooks::default_secrets(app).await {
            Ok(not_made) if not_made.is_empty() => return,
            Ok(not_made) => not_made.into_iter().map(|(name, thrown)| format!("{name} : {thrown:?}")).collect(),
            Err(error) => vec![error],
        };
        if attempt == DEFAULT_SECRET_TRIES {
            for failure in not_made {
                tracing::error!(%failure, "the default secret of an account could not be made");
            }
            return;
        }
        if attempt == 1 {
            tracing::warn!(
                failures = not_made.join(" ; "),
                "the default secret of an account could not be made yet : tried again every {} s",
                BETWEEN_DEFAULT_SECRET_TRIES.as_secs()
            );
        }
        tokio::time::sleep(BETWEEN_DEFAULT_SECRET_TRIES).await;
    }
}

/// The users of the file the settings name which the installation lacks, made under [`DEFAULT_USERS_LOCK`].
async fn create_default_users(app: &Arc<App>) -> Result<(), String> {
    crate::locks::holding(&app.events, DEFAULT_USERS_LOCK, DEFAULT_USERS_LOCK_HOLD, make_default_users(app)).await
}

async fn make_default_users(app: &Arc<App>) -> Result<(), String> {
    // Read from the database every time : not what is kept of it (a process which waited for the lock finds what the
    // other one made).
    let people = app.meta.database().collection::<Document>(crate::app::collection::USERS);
    let failed = |error: am_internal_db::Error| error.to_string();
    let root = people.find_one(doc! { "userType": "ROOT" }).await.map_err(failed)?;
    let admin = people.find_one(doc! { "userType": "ADMIN" }).await.map_err(failed)?;
    // An installation which has both has nothing to create : the file is not needed then.
    if root.is_some() && admin.is_some() {
        return Ok(());
    }
    // The file the settings name, else the users built into the program (an installation of a release names none). A path which is not whole is one of the folder of the installation.
    let file = app.settings.am.import_default_users.trim();
    let text = if file.is_empty() {
        crate::standalone::DEFAULT_USERS.to_owned()
    } else {
        let path = if Path::new(file).is_absolute() {
            Path::new(file).to_path_buf()
        } else {
            app.settings.app_root.join(file)
        };
        tokio::fs::read_to_string(&path).await.map_err(|error| format!("{error} : {}", path.display()))?
    };
    let users = if text.is_empty() {
        Bson::Array(Vec::new())
    } else {
        am_value::json::parse(&text).map_err(|error| error.to_string())?
    };
    let Bson::Array(users) = users else { return Err("the default users are no list".to_owned()) };
    for user in users {
        let Bson::Document(mut user) = user else { continue };
        let name = user.get("name").map(to_text).unwrap_or_default();
        let kind = user.get_str("userType").unwrap_or_default().to_owned();
        // The root user or an administrator may have been renamed : one of the kind is enough.
        if kind == "ROOT" && root.is_some() {
            tracing::info!("✅ Root user exists, skipping {name}.");
            continue;
        }
        if kind == "ADMIN" && admin.is_some() {
            tracing::info!("✅ Admin user exists, skipping {name}.");
            continue;
        }
        let email = user.get("email").cloned().unwrap_or(Bson::Undefined);
        let filter =
            generic::cast_filter(Model::Users, &doc! { "email": email }).map_err(|thrown| format!("{thrown:?}"))?;
        if people.find_one(filter).await.map_err(failed)?.is_some() {
            tracing::info!("{name} user exists.");
            continue;
        }
        // `getEncryptedStringAESConstant` : a text, or the JSON of an object; anything else is no password.
        let plain = match user.get("password") {
            Some(Bson::String(password)) => Some(password.clone()),
            Some(value @ (Bson::Document(_) | Bson::Array(_))) => Some(am_value::json::to_string(value)),
            _ => None,
        };
        match plain.and_then(|plain| app.encrypt_for_database(&plain).ok()) {
            Some(encrypted) => user.insert("password", encrypted),
            None => user.remove("password"),
        };
        // `MR.create` : a guid when there is none (`generateGUIDIfNotPresent`).
        let mut user = Bson::Document(user);
        crate::sites::hooks::common::guid_if_missing(&mut user);
        let stored = generic::new_document(Model::Users, &user).map_err(|thrown| format!("{thrown:?}"))?;
        people.insert_one(&stored).await.map_err(failed)?;
        generic::written(app, Model::Users).await;
        // What was saved is not printed : it carries the password.
        tracing::info!("{name} user created.");
        let person = am_models::model(crate::app::collection::USERS)
            .map_or_else(|| stored.clone(), |model| am_models::json_of(&model, &stored));
        if kind == "ADMIN" || kind == "DEVELOPER" {
            // What every new account gets (`userCreated`) : what fails is logged, the user stays.
            let samples = samples_for_new_admins(&app.settings.am);
            if let Err(thrown) = crate::sites::hooks::users_created(app, &person, samples).await {
                tracing::error!(?thrown, "the defaults of {name} could not be made");
            }
        }
    }
    Ok(())
}

/// The migrations of API Maker's own data which did not run yet, run by one process of the installation under a
/// lock of Redis : each is noted once it ran. A migration which fails stops the process, as it stops the Node.js
/// backend.
///
/// # Errors
///
/// A migration which failed : the process can not go on with data in between two versions.
#[am_boxed::boxed]
pub async fn migrate(app: &Arc<App>) -> Result<(), String> {
    let Some(held) = crate::locks::try_take(&app.events, MIGRATION_LOCK, MIGRATION_LOCK_HOLD, 2).await else {
        // Another process runs them.
        return Ok(());
    };
    let done = run_migrations(app).await;
    crate::locks::release(&app.events, held).await;
    done
}

async fn run_migrations(app: &Arc<App>) -> Result<(), String> {
    let noted = app.meta.database().collection::<Document>(MIGRATIONS_COLLECTION);
    for (version, file) in MIGRATIONS {
        let found = match noted.find_one(doc! { "version": version }).await {
            Ok(found) => found,
            Err(error) => {
                // What can not be read is logged, as the Node.js backend logs it, and the process goes on.
                tracing::error!(%error, "the migrations which ran could not be read");
                return Ok(());
            }
        };
        let ran = match found {
            Some(found) if found.get_str("status").ok() == Some("FAILED") => {
                // Run again : noted anew once it succeeds.
                let _ = noted.delete_one(doc! { "version": version }).await;
                true
            }
            Some(_) => continue,
            None => true,
        };
        if ran {
            // The migration of the version : nothing to change.
            tracing::info!("Start.");
            tracing::info!("End.");
            let note = doc! { "fileName": file, "version": version, "status": "SUCCESS", "__v": 0 };
            if let Err(error) = noted.insert_one(note).await {
                tracing::error!(%error, "a migration could not be noted");
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_started_for_a_project_gives_new_admins_no_sample_data() {
        let mut am = am_settings::AmSettings::default();
        assert!(samples_for_new_admins(&am), "a server of its own : the samples, as always");
        am.project = "/apps/shop/api_maker".to_owned();
        assert!(!samples_for_new_admins(&am), "the items of the project's account are the files of the app");
        am.project = "  ".to_owned();
        assert!(samples_for_new_admins(&am));
    }

    #[tokio::test]
    async fn the_account_of_a_project_is_read_after_the_users_of_the_server() {
        use std::time::Instant;
        // A server which makes no users : nobody waits.
        let none = crate::supabase::Holder::default();
        let started = Instant::now();
        none.wait_for_users(Duration::from_secs(5)).await;
        assert!(started.elapsed() < Duration::from_secs(1));
        // While they are made, the project waits ; it goes on once they are.
        let holder = Arc::new(crate::supabase::Holder::default());
        holder.users_making();
        let waiter = {
            let holder = Arc::clone(&holder);
            tokio::spawn(async move {
                holder.wait_for_users(Duration::from_secs(30)).await;
                Instant::now()
            })
        };
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert!(!waiter.is_finished(), "the users are not made yet");
        let made = Instant::now();
        holder.users_made();
        let went_on = tokio::time::timeout(Duration::from_secs(5), waiter).await.expect("in time").expect("joined");
        assert!(went_on >= made);
        // Made already : at once ; and a second `making` does not undo it.
        holder.users_making();
        let started = Instant::now();
        holder.wait_for_users(Duration::from_secs(5)).await;
        assert!(started.elapsed() < Duration::from_secs(1));
        // Never made : the wait ends after its time.
        let stuck = crate::supabase::Holder::default();
        stuck.users_making();
        let started = Instant::now();
        stuck.wait_for_users(Duration::from_millis(200)).await;
        assert!(started.elapsed() >= Duration::from_millis(200) && started.elapsed() < Duration::from_secs(3));
    }

    #[tokio::test]
    async fn a_server_says_at_its_start_what_is_right_for_development_only() {
        // The settings of the tests : a secret of three letters, no access token.
        let (plain, _root) = crate::testing::app().await;
        let said = warnings_of(&plain.settings);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("passJWT") && said[0].contains("3 bytes"), "{said:?}");
        // A long secret, and nothing is said.
        let long = "a secret of the tokens which is long enough";
        let (well, _root) = crate::testing::app_with(&[("am__passJWT", long)]).await;
        assert_eq!(warnings_of(&well.settings), Vec::<String>::new());
        // An access token is said.
        let development = [("am__passJWT", long), ("--ACCESS_TOKEN", "abcd")];
        let (open, _root) = crate::testing::app_with(&development).await;
        let said = warnings_of(&open.settings);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("--ACCESS_TOKEN"), "{said:?}");
        // The token itself is never written.
        assert!(said.iter().all(|line| !line.contains("abcd")), "{said:?}");
        // An address other machines reach without TLS is said too, with its host.
        let plain_http = [("am__passJWT", long), ("am__BE_HOST_PORT", "http://api.example.com:48246")];
        let (reached, _root) = crate::testing::app_with(&plain_http).await;
        let said = warnings_of(&reached.settings);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("'api.example.com' without TLS"), "{said:?}");
    }

    #[test]
    fn an_address_other_machines_reach_without_tls_is_found() {
        for (address, host) in [
            ("http://api.example.com", "api.example.com"),
            ("http://api.example.com:48246", "api.example.com"),
            ("HTTP://Api.Example.com:80/", "Api.Example.com"),
            ("http://192.168.1.20:48246", "192.168.1.20"),
            ("http://10.0.0.5", "10.0.0.5"),
            ("http://[2001:db8::1]:48246", "2001:db8::1"),
            ("http://user:pass@server.lan:1/x?y#z", "server.lan"),
            (" http://server ", "server"),
        ] {
            assert_eq!(reached_without_tls(address), Some(host), "{address}");
        }
        for address in [
            "https://api.example.com",
            "HTTPS://api.example.com:443",
            "http://localhost:48246",
            "http://LOCALHOST",
            "http://panel.localhost:48246",
            "http://127.0.0.1:48246",
            "http://127.8.9.10",
            "http://[::1]:48246",
            "http://__ip_address__:48246",
            "",
            "api.example.com",
            "http://",
            "http://:48246",
            "ws://api.example.com",
        ] {
            assert_eq!(reached_without_tls(address), None, "{address}");
        }
    }

    /// The default users a file names (`importDefaultUsers`, with a first password) are created as the file says : the password encrypted for the
    /// database, and the mark of a first password which they change at their first sign in.
    #[tokio::test]
    async fn the_default_users_of_a_file_keep_the_mark_of_their_first_password() {
        let folder = tempfile::tempdir().expect("a folder");
        let file = folder.path().join("default-users.json");
        let users = r#"[{ "email": "root@root.com", "name": "Root", "password": "i-0123456789abcdef0", "userType": "ROOT",
            "apiPath": "root", "active": true, "mustChangePassword": true }]"#;
        std::fs::write(&file, users).expect("written");
        let path = file.to_string_lossy().into_owned();
        let settings =
            [("am__importDefaultUsers", path.as_str()), ("am__passDBEncryptDecrypt", crate::testing::DB_KEY)];
        let (app, _root) = crate::testing::app_on_store_with("default_users_file", &settings).await.expect("a store");
        create_default_users(&app).await.expect("created");
        let people = app.meta.database().collection::<Document>(crate::app::collection::USERS);
        let root = people.find_one(doc! { "userType": "ROOT" }).await.expect("read").expect("the root user");
        assert_eq!(root.get_bool(crate::sites::users::MUST_CHANGE_PASSWORD).ok(), Some(true), "{root}");
        let stored = root.get_str("password").expect("a password");
        assert_ne!(stored, "i-0123456789abcdef0", "the password is kept encrypted");
        let plain = am_crypto::fixed_iv::decrypt(stored, &app.settings.am.pass_db_encrypt_decrypt).expect("decrypted");
        assert_eq!(plain, "i-0123456789abcdef0");
        // The users built into the program (an installation which names no file) have no such mark.
        assert!(!crate::standalone::DEFAULT_USERS.contains(crate::sites::users::MUST_CHANGE_PASSWORD));
        crate::testing::drop_database(&app).await;
    }

    /// Two servers of a new installation which start at the same moment make its users once : the second one waits
    /// while the first one makes them, then finds them made. (Each used to find none and make its own : two root
    /// users, two administrators, and the unique index of the emails could not be made then.)
    #[tokio::test]
    async fn a_server_which_waits_for_another_finds_the_default_users_it_made() {
        let Some((app, _root)) = crate::testing::installation("default_users_of_two_servers").await else { return };
        let people = app.meta.database().collection::<Document>(crate::app::collection::USERS);
        // The first server holds the lock while it makes the users.
        let held = crate::locks::take(&app.events, DEFAULT_USERS_LOCK).await.expect("the lock");
        let (second, _folder) = crate::testing::another_server(&app, &[("uniqueServerId", "second")]).await;
        let waiting = tokio::spawn(async move { create_default_users(&second).await });
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(!waiting.is_finished(), "the second server waits for the first one");
        assert_eq!(people.count_documents(doc! {}).await.expect("counted"), 0, "the second server made nobody");
        crate::testing::person(&app, "ROOT", "root@root.com", "first").await;
        crate::testing::person(&app, "ADMIN", "admin@admin.com", "first").await;
        crate::locks::release(&app.events, held).await;
        waiting.await.expect("the second server").expect("its users");
        for kind in ["ROOT", "ADMIN"] {
            assert_eq!(people.count_documents(doc! { "userType": kind }).await.expect("counted"), 1, "{kind}");
        }
        crate::testing::drop_database(&app).await;
    }

    /// The default secret of an account is made once by the servers of a new installation which start together : the
    /// second one waits while the first one makes it, then finds it made.
    #[tokio::test]
    async fn a_server_which_waits_for_another_finds_the_default_secret_it_made() {
        let Some((app, _root)) = crate::testing::installation("default_secrets_of_two_servers").await else { return };
        let admin = crate::testing::person(&app, "ADMIN", "admin@admin.com", "first").await;
        let id = bson::oid::ObjectId::parse_str(admin.get_str("_id").expect("an id")).expect("an object id");
        let secrets = app.meta.database().collection::<Document>(Model::Secrets.spec().collection);
        // The first server holds the lock while it makes the secret.
        let held = crate::locks::take(&app.events, DEFAULT_USERS_LOCK).await.expect("the lock");
        let (second, _folder) = crate::testing::another_server(&app, &[("uniqueServerId", "second")]).await;
        let waiting = tokio::spawn(async move { crate::sites::hooks::default_secrets(&second).await });
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(!waiting.is_finished(), "the second server waits for the first one");
        let secret = doc! { "user": id, "name": "Default", "isDefault": true, "active": true };
        secrets.insert_one(secret).await.expect("stored");
        crate::sites::written(&app, Model::Secrets.spec().collection).await;
        crate::locks::release(&app.events, held).await;
        let not_made = waiting.await.expect("the second server").expect("the accounts and their secrets");
        assert!(not_made.is_empty(), "{not_made:?}");
        assert_eq!(secrets.count_documents(doc! { "user": id }).await.expect("counted"), 1);
        crate::testing::drop_database(&app).await;
    }

    #[test]
    fn the_migrations_are_the_ones_of_the_node_backend() {
        assert_eq!(MIGRATIONS, [(1.1, "1.1___init.js")]);
        assert_eq!(MIGRATION_LOCK, "AM:important:lock:migration");
    }
}
