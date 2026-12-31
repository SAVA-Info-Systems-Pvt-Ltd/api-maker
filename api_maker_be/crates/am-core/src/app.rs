//! What every request works with : the settings, API Maker's own data and the connections of the process.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;

use am_meta::{Is, MetaStore};
use am_settings::Settings;
use am_shared::Shared;
use bson::{Bson, Document};
use parking_lot::RwLock;

use crate::background::Background;
use crate::cycle::Cycles;
use crate::engine::Engines;
use crate::error::{Outcome, Thrown};
use crate::request::{ApiRequest, Sender};

/// The state of the process, shared by all requests. Its parts are the fields of [`Parts`] and of [`More`], read as if they
/// were of this struct (`app.settings`, `app.restart`).
///
/// Three structs for one, because nearly the whole engine reads this one, and the compiler does again all that reads what
/// changed :
///
/// - A function which reads a field of a struct is compiled again once that struct has another field, or another size. So a
///   new part goes into [`More`], and a part in [`Parts`] is behind a pointer (`Box`, `Arc`), where it can grow alone.
/// - An `async fn` which holds this state while it waits is checked again once anything in it changed, for whether threads
///   may share it. [`Shared`] answers that, whatever is in it.
#[derive(Debug)]
pub struct App {
    parts: Shared<Parts>,
    /// This state itself, for what is handed a reference and has to start work which outlives it.
    me: std::sync::Weak<Self>,
}

/// The parts of [`App`] much of the engine reads.
#[derive(Debug)]
pub struct Parts {
    /// Settings of the process.
    pub settings: Arc<Settings>,
    /// This server, as it says itself to the other servers of the installation.
    pub server: crate::servers::Server,
    /// API Maker's own data.
    pub meta: Arc<MetaStore>,
    /// The kinds of database an instance can be, each with its connections to the servers of the instances.
    pub engines: Box<Engines>,
    /// The pools of connections of this process, by their owners.
    pub pool_owners: Box<crate::engine::PoolOwners>,
    /// What runs the code of the accounts : the runners of this machine, and the sandboxes of the accounts.
    pub sandboxes: Arc<am_sandbox::Sandboxes>,
    /// The answers which are kept for a while.
    pub answers: Box<crate::cache::Answers>,
    /// What this process tells the other processes of the installation.
    pub events: Box<crate::events::Publisher>,
    /// The API calls each request is in, to refuse a call which would never end.
    pub cycles: Box<Cycles>,
    /// The runners in whose agents the code of a request left a transaction open.
    pub(crate) open_there: Box<crate::agent::OpenThere>,
    /// Work which goes on after the answer of a request was written.
    pub background: Box<Background>,
    /// The keys of secrets, decrypted and parsed once per secret.
    pub secret_keys: Box<Memo<Result<Document, String>>>,
    /// The secret the tokens of API users are signed with, decrypted once per root settings document.
    pub jwt_secrets: Box<Memo<Option<String>>>,
    /// That secret, until the settings of the root user change : found without a read of them.
    pub jwt_secret_kept: Box<Derived<Option<String>>>,
    /// Tokens of API users whose signature was checked already.
    pub verified_tokens: Box<crate::instance::access::VerifiedTokens>,
    /// What is tried too often, counted by this process while the Redis of the installation can not be asked.
    pub throttles: Box<crate::throttle::Local>,
    /// The sessions of the panel this process wrote as used lately ([`crate::sites::users::sessions::seen`]).
    pub(crate) sessions: Box<crate::sites::users::sessions::Seen>,
    /// The tables with kept answers whose schemas refer to a table, by the account and the schema of that table.
    pub referring_tables: Box<Derived<[crate::instance::after::TableName]>>,
    /// How the tables of the databases of the instances hang together.
    pub links: Box<crate::links::Links>,
    /// What the accounts keep which goes by the rows of tables, and what a write of a table makes old of it.
    pub(crate) written: Box<crate::instance::written::Memory>,
    /// What the APIs of tables are made of (the account, the instance, the schema, the settings, the hooks), by
    /// the names a request gives : read again once one of the collections it is read from changes.
    pub contexts: Box<Derived<crate::instance::context::Context>>,
    /// The users which were read for the tokens of database token generators.
    pub db_tokens: Arc<crate::db_tokens::DbTokens>,
    /// The entries of the logs of the accounts which wait to be written, and where they go.
    pub logs: Box<crate::logs::store::Store>,
    /// What the code of the accounts printed, on its way to their consoles.
    pub console: Arc<crate::console::Console>,
    /// The shapes of the conditions of the clients of web socket events, as Redis holds them.
    pub ws_shapes: Box<crate::ws::Shapes>,
    /// The clients of web socket events connected to this process.
    pub ws_clients: Box<crate::ws::server::Clients>,
    /// The channels of Redis this process listens on for them.
    pub ws_hub: Box<crate::ws::hub::Hub>,
    /// The SSR websites of the accounts : the threads which render them, the websites as they are built, the kept
    /// answers of their pages ([`crate::ssr`]).
    pub ssr: Box<crate::ssr::State>,
    /// What this process is, when it is the agent of a sandbox : the core of API Maker inside a runner
    /// ([`crate::agent`]). `None` for a server.
    pub agent: Option<Arc<crate::agent::Agent>>,
    /// The Supabase-compatible endpoints of the project this server runs (`am__project`), once they started
    /// ([`crate::supabase`]).
    pub supabase: Box<crate::supabase::Holder>,
    /// The parts few functions read.
    more: Box<More>,
}

/// The parts of [`App`] few functions read, and every new one.
#[derive(Debug)]
pub struct More {
    /// What the builds of the images of the sandboxes said, for the admin panel.
    pub builds: Arc<crate::sandbox_env::Board>,
    /// The versions of the languages the admins install for their native code, on this server
    /// ([`crate::native_languages`]).
    pub native_languages: Arc<crate::native_languages::Languages>,
    /// Whether the process was asked to start again.
    pub restart: Box<crate::startup::Restart>,
    /// The runs of test cases going on in this process.
    pub test_runs: Box<crate::test_cases::Runs>,
    /// The code coverage the runs of test cases collect, by account.
    pub coverage: Box<crate::test_cases::coverage::Sessions>,
    /// The schedulers of the accounts which run in this process.
    pub schedulers: Box<crate::jobs::schedulers::Running>,
    /// The locks of the code of the accounts this process takes : the calls which wait for one, and the locks
    /// themselves when the installation has no Redis ([`crate::code_locks`]).
    pub code_locks: Box<crate::code_locks::Locks>,
    /// How much telling the clients of web socket events the process takes on at the same time.
    pub ws_flow: Box<crate::ws::Flow>,
    /// The oldest sandboxes of the accounts on every server of the installation (`x-am-run-in-sandbox`,
    /// [`crate::oldest`]).
    pub oldest: Box<crate::oldest::Oldest>,
    /// The variables of the environment the code of the accounts reads as secrets (`secretsFromEnvironment`), read
    /// once : the settings of a process do not change ([`crate::env_secrets::of_server`]).
    pub env_secrets: std::sync::OnceLock<Arc<Vec<crate::env_secrets::EnvSecret>>>,
}

impl std::ops::Deref for App {
    type Target = Parts;

    #[inline]
    fn deref(&self) -> &Parts {
        &self.parts
    }
}

impl std::ops::Deref for Parts {
    type Target = More;

    #[inline]
    fn deref(&self) -> &More {
        &self.more
    }
}

/// The longest path of an account (`apiPath`) which is looked for, in bytes. The panel takes 45 characters.
const LONGEST_ACCOUNT_PATH: usize = 255;

/// Whether a text can be the path of an account (`apiPath`) : no longer than a path is, and without the characters
/// no path is written with (the ones which control a terminal, a line, a text). What a caller writes into a URL
/// where a path stands is looked for only when it can be one.
#[must_use]
pub fn is_account_path(text: &str) -> bool {
    text.len() <= LONGEST_ACCOUNT_PATH && !text.chars().any(char::is_control)
}

/// [`App::encrypt_for_database`], for what has the secret and the setting without an [`App`].
///
/// # Errors
///
/// When the secret is not 32 bytes long, for the format of the Node.js backend.
pub fn encrypted_for_database(plain: &str, key: &str, sealed: bool) -> Result<String, am_crypto::fixed_iv::Error> {
    if sealed {
        // Nothing of the library fails here in practice ; what would is told as a value which can not be made.
        return am_crypto::v2::seal_same(plain, key, am_crypto::v2::STORED)
            .map_err(|_| am_crypto::fixed_iv::Error::BadDecrypt);
    }
    am_crypto::fixed_iv::encrypt(plain, key)
}

impl App {
    /// A request was answered, or one of the calls its code made (`cycles`). What its code left open goes with the request.
    pub(crate) fn release(&self, request: &ApiRequest) {
        let id = request.cycle_id();
        let is_last = self.cycles.release(&id);
        let is_request = matches!(id, std::borrow::Cow::Borrowed(_)) && self.agent.is_none();
        if is_last && is_request && self.is_anything_open() {
            self.request_is_over(Sender::number_of(&request.request_id));
        }
    }

    /// Whether code of anybody left a transaction open on a database (`BEGIN`), here or in the agent of its runner.
    pub(crate) fn is_anything_open(&self) -> bool {
        crate::engine::anybody_in_a_transaction() || self.open_there.any()
    }

    /// Nothing runs any more for the request with this number ([`Sender::request`]) : a transaction its code left open is
    /// rolled back.
    pub(crate) fn request_is_over(&self, number: u64) {
        self.engines.request_is_over(number);
        self.open_there.request_is_over(number);
    }

    /// The state for a process with these settings, with the kinds of database API Maker is delivered with.
    #[must_use]
    pub fn new(settings: Arc<Settings>, meta: Arc<MetaStore>) -> Arc<Self> {
        let engines = Engines::built_in(&settings);
        Self::with_engines(settings, meta, engines)
    }

    /// The state for a process with these settings, for instances of these kinds of database.
    #[must_use]
    pub fn with_engines(settings: Arc<Settings>, meta: Arc<MetaStore>, engines: Engines) -> Arc<Self> {
        Self::made(settings, meta, engines, None)
    }

    /// The state of the agent of a sandbox : the core of API Maker inside a runner, with the settings of the server
    /// which started the sandbox. Its code runs in its own runner, and it has no sandboxes.
    #[must_use]
    pub fn for_agent(settings: Arc<Settings>, meta: Arc<MetaStore>, agent: Arc<crate::agent::Agent>) -> Arc<Self> {
        let engines = Engines::built_in(&settings);
        Self::made(settings, meta, engines, Some(agent))
    }

    /// A value encrypted for API Maker's own database with `passDBEncryptDecrypt` : a password, a secret, a second
    /// factor. Sealed where the settings say so (`sealedSecrets`, [`am_crypto::v2`]), else as the Node.js backend
    /// writes it ([`am_crypto::fixed_iv`]). Either way the same value gives the same text, so a value which is saved
    /// again unchanged stays what it was ; and [`am_crypto::fixed_iv::decrypt`] reads both.
    ///
    /// # Errors
    ///
    /// When the secret is not 32 bytes long, for the format of the Node.js backend.
    pub fn encrypt_for_database(&self, plain: &str) -> Result<String, am_crypto::fixed_iv::Error> {
        encrypted_for_database(plain, &self.settings.am.pass_db_encrypt_decrypt, self.settings.am.sealed_secrets)
    }

    /// Whether `given` is the token this process was started with (`--ACCESS_TOKEN`) : never for a process which
    /// was started without one, and never for no token. The two are compared in a time which says nothing about
    /// the token ([`am_crypto::hash::same_secret`]).
    #[must_use]
    pub fn is_access_token(&self, given: &str) -> bool {
        let token = self.settings.access_token.as_str();
        !token.is_empty() && !given.is_empty() && am_crypto::hash::same_secret(given.as_bytes(), token.as_bytes())
    }

    /// What is asked of a token this installation signed, beyond its signature and its time : the issuer, the
    /// subject and the audience its tokens are signed with (`jwtOptions`). A token signed for another audience
    /// with the same secret is not one of this installation.
    #[must_use]
    pub fn token_checks(&self) -> am_crypto::jwt::VerifyOptions {
        let options = &self.settings.am.jwt_options;
        am_crypto::jwt::VerifyOptions {
            issuer: (!options.issuer.is_empty()).then(|| vec![options.issuer.clone()]),
            subject: options.subject.clone(),
            audience: options.audience.as_ref().map(|audience| match audience {
                serde_json::Value::Array(list) => {
                    list.iter().map(|item| item.as_str().unwrap_or_default().to_owned()).collect()
                }
                other => vec![other.as_str().map_or_else(|| other.to_string(), str::to_owned)],
            }),
            ..am_crypto::jwt::VerifyOptions::default()
        }
    }

    fn made(
        settings: Arc<Settings>,
        meta: Arc<MetaStore>,
        engines: Engines,
        agent: Option<Arc<crate::agent::Agent>>,
    ) -> Arc<Self> {
        // A connection to a database of an instance which nothing uses is closed after these minutes.
        let unused = Duration::from_secs(settings.am.db.common.clean_pool_in_minutes.max(1) * 60);
        let answers = crate::cache::Answers::new(settings.am.redis_external.clone());
        let events = crate::events::Publisher::new(&settings);
        let db_tokens = Arc::new(crate::db_tokens::DbTokens::new(&settings.am.db_token_cache));
        let console = Arc::new(crate::console::Console::default());
        let builds = Arc::new(crate::sandbox_env::Board::default());
        let native_languages = Arc::new(crate::native_languages::Languages::new(
            crate::native_languages::folder_of(&settings),
            crate::native_languages::endpoints_of(&settings),
        ));
        let ssr = crate::ssr::State::new(&settings);
        let mut of_sandboxes = sandbox_config(&settings, Arc::clone(&builds) as Arc<dyn am_sandbox::Builds>);
        of_sandboxes.output = Some(Arc::clone(&console) as Arc<dyn am_sandbox::Output>);
        // The compilers and the libraries the server starts when it needs them (the program `am_tools`) ; an agent
        // asks its server for them.
        match &agent {
            Some(agent) => crate::tools::of_agent(agent.tools_of_the_server()),
            None => crate::tools::of_server(&settings),
        }
        let (sandboxes, server) = match &agent {
            // An agent runs code in the runner it is in, and counts what it does for the server which started it.
            Some(agent) => {
                of_sandboxes.host = Arc::new(am_sandbox::Nowhere);
                let inside = Arc::new(crate::agent::Local::of(Arc::clone(agent)));
                (am_sandbox::Sandboxes::inside(of_sandboxes, inside), agent.server.clone())
            }
            None => (am_sandbox::Sandboxes::shared(of_sandboxes), crate::servers::Server::this(&settings)),
        };
        let app = Arc::new_cyclic(|me| Self {
            parts: Shared::new(Parts {
                server,
                settings,
                meta,
                engines: Box::new(engines),
                pool_owners: Box::default(),
                sandboxes,
                answers: Box::new(answers),
                events: Box::new(events),
                cycles: Box::default(),
                open_there: Box::default(),
                background: Box::default(),
                secret_keys: Box::default(),
                jwt_secrets: Box::default(),
                jwt_secret_kept: Box::default(),
                verified_tokens: Box::default(),
                throttles: Box::default(),
                sessions: Box::default(),
                referring_tables: Box::default(),
                links: Box::default(),
                written: Box::default(),
                contexts: Box::default(),
                db_tokens,
                logs: Box::default(),
                console,
                ws_shapes: Box::default(),
                ws_clients: Box::default(),
                ws_hub: Box::default(),
                ssr: Box::new(ssr),
                supabase: Box::default(),
                agent,
                more: Box::new(More {
                    builds,
                    native_languages,
                    restart: Box::default(),
                    test_runs: Box::default(),
                    coverage: Box::default(),
                    schedulers: Box::default(),
                    code_locks: Box::default(),
                    ws_flow: Box::default(),
                    oldest: Box::default(),
                    env_secrets: std::sync::OnceLock::new(),
                }),
            }),
            me: me.clone(),
        });
        // An instance or a secret which changed can mean other servers, users and passwords : the connections
        // made so far are not kept (`destroyAllDatabaseConnectionsIfSecretChangedOrFlushAll`).
        app.console.serve(&app);
        app.builds.attach(&app);
        app.native_languages.attach(&app);
        // The runners of the native code are started with the version of its language the admin of the code chose.
        if app.agent.is_none() {
            app.sandboxes
                .native()
                .with_toolchains(Arc::clone(&app.native_languages) as Arc<dyn am_sandbox::native::Toolchains>);
        }
        let listener = Arc::downgrade(&app);
        app.meta.cache().on_invalidate(move |changed| {
            let Some(app) = listener.upgrade() else { return };
            // The agents of the sandboxes read what changed again, before the next request they are handed.
            app.sandboxes.changed(changed);
            if matches!(changed, None | Some(collection::INSTANCES | collection::SECRETS)) {
                app.retire_pools();
            }
            // Which tables refer to which follows from the schemas (and from the kind of the instance, which says what a
            // name without a schema means), and whose answers are kept from the settings.
            if matches!(
                changed,
                None | Some(collection::SCHEMAS | collection::INSTANCE_API_SETTINGS | collection::INSTANCES)
            ) {
                app.referring_tables.clear();
            }
            // An instance can be on another server now.
            if matches!(changed, None | Some(collection::INSTANCES | collection::SECRETS)) {
                app.links.forget_servers();
            }
            if changed.is_none_or(|changed| crate::instance::written::READ_FROM.contains(&changed)) {
                app.written.forget();
            }
            if changed.is_none_or(|changed| crate::instance::context::READ_FROM.contains(&changed)) {
                app.contexts.clear();
            }
            if changed.is_none_or(|changed| crate::supabase::kept_answers::READ_FROM.contains(&changed))
                && let Some(project) = app.supabase.get()
            {
                project.kept_answers.clear();
            }
            // Everything goes : what the other servers said to drop of the pages of the websites can have been missed.
            if changed.is_none() {
                app.ssr.pages.forget_all();
            }
            if matches!(changed, None | Some(collection::ROOT_USER_SETTINGS)) {
                app.jwt_secret_kept.clear();
                // The Redis of the cached answers may be another one (`ROOT_SETTINGS_UPDATED`).
                if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                    let app = Arc::clone(&app);
                    runtime.spawn(async move {
                        crate::cache::follow_root_settings(&app).await;
                    });
                }
            }
            // The user of a token is found with all of these (`onAMCollectionChanged`).
            if changed.is_none_or(|changed| crate::db_tokens::TAKES_PART.contains(&changed)) {
                app.db_tokens.clear();
            }
        });
        // What runs in a sandbox of an account when it started : its process initializers.
        app.sandboxes.when_started(Arc::new(crate::code::Initializers { app: Arc::downgrade(&app) }));
        // A server says that the sandboxes of an account are to be made anew (its environments, its settings or its
        // process initializers changed) : the ones of this server go too, and the images of its environments are made
        // ready, so that its next runs do not wait for a build.
        let listener = Arc::downgrade(&app);
        app.meta.cache().on_sandboxes_removed(move |account| {
            let Some(app) = listener.upgrade() else { return };
            // The agent of a sandbox has no sandboxes of its own : its server removes them, this one among them.
            if app.agent.is_some() {
                return;
            }
            let account = account.to_owned();
            if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                runtime.spawn(async move {
                    app.sandboxes.remove_account(&account).await;
                    crate::sandbox_env::prepare_account(&app, &account);
                });
            }
        });
        // The code of a website wrote what kept pages of it show, on another server.
        let listener = Arc::downgrade(&app);
        app.meta.cache().on_pages_dropped(move |website, tags| {
            if let Some(app) = listener.upgrade() {
                match website {
                    Some(website) => _ = app.ssr.pages.revalidate(website, tags),
                    None => app.ssr.pages.forget_all(),
                }
            }
        });
        // Another process wrote the table the users of tokens are read from.
        let (memory, listener) = (Arc::downgrade(&app.db_tokens), Arc::downgrade(&app));
        app.meta.cache().on_table_changed(move |table| {
            if let Some(memory) = memory.upgrade() {
                memory.remove_table(table);
            }
            // Or it changed the tables of a database.
            if let Some(app) = listener.upgrade() {
                app.links.heard(&app, table);
            }
        });
        // Inside a runtime (not in a test which only builds the state) the unused connections are looked for
        // every minute, for as long as the state lives.
        if tokio::runtime::Handle::try_current().is_ok() {
            let state = Arc::downgrade(&app);
            crate::background::forever("the look for connections and sandboxes nothing uses", move || {
                let state = state.clone();
                async move {
                    let mut every_minute = tokio::time::interval(Duration::from_secs(60));
                    let mut minutes = crate::quiet::Minutes::default();
                    loop {
                        every_minute.tick().await;
                        let Some(app) = state.upgrade() else { break };
                        app.engines.sweep(unused);
                        app.pool_owners.sweep(unused);
                        app.links.sweep(unused);
                        app.links.look_again(&app);
                        app.ssr.tell_untold(&app).await;
                        // The threads of the runtime let go of the engines of lean code nothing used for a while, each
                        // the next time it has nothing to do (`crate::thread_parked`).
                        am_jslib::lean::time_to_look();
                        // Each account keeps its idle sandboxes for as long as its Sandbox settings say.
                        let idle = crate::sandbox_env::idle_of_accounts(&app).await;
                        app.sandboxes.sweep_with(&idle).await;
                        // What the pages of the admin panel read goes when nothing asked for it for a while, and a
                        // minute with almost no work gives back what the process holds and does not use.
                        crate::kept::forget_unused();
                        crate::stored_code::forget_gone();
                        minutes.look();
                    }
                }
            });
        }
        app
    }

    /// Forgets the connections to the databases of the instances : idle ones are closed now, the others when
    /// their statements are done, and the next request connects again.
    pub fn retire_pools(&self) {
        self.engines.retire();
        self.pool_owners.clear();
    }

    /// This state as what owns it holds it. `None` while the process stops.
    #[must_use]
    pub fn me(&self) -> Option<Arc<Self>> {
        self.me.upgrade()
    }

    /// The first document of one of API Maker's collections matching `filter`, from the cache when it was read
    /// before (`MR.findOneCacheOriginal`). The document is shared : it is never changed.
    ///
    /// # Errors
    ///
    /// When MongoDB fails.
    #[am_boxed::boxed]
    pub async fn find_one(&self, collection: &str, filter: Document) -> Outcome<Option<Arc<Document>>> {
        if crate::db::session().is_some() {
            return self.read_in_transaction(collection, filter, None, true).await.map(|found| found.first().cloned());
        }
        self.meta.find_one(collection, filter).await.map_err(Thrown::from)
    }

    /// [`App::find_one`] for the reads every request makes : `fields` are the ones of the filter, in the order of their names.
    /// Nothing is made for a document which was read before.
    ///
    /// # Errors
    ///
    /// When MongoDB fails.
    pub async fn find_one_by(&self, collection: &str, fields: &[(&str, Is<'_>)]) -> Outcome<Option<Arc<Document>>> {
        if crate::db::session().is_some() {
            return self.find_one(collection, am_meta::store::filter_of(fields)).await;
        }
        self.meta.find_one_by(collection, fields).await.map_err(Thrown::from)
    }

    /// The account of a path (`apiPath`), when it is in use (`findOneCacheOriginal(Users, { apiPath, active: true })`).
    ///
    /// A path is what a caller wrote into a URL. One which can be the path of no account ([`is_account_path`]) finds
    /// none, and nothing is asked for it : neither the database, nor a place in what is kept of the people.
    ///
    /// # Errors
    ///
    /// When MongoDB fails.
    pub async fn account_of_path(&self, api_path: &str) -> Outcome<Option<Arc<Document>>> {
        if !is_account_path(api_path) {
            return Ok(None);
        }
        self.find_one_by(collection::USERS, &[("active", Is::Flag(true)), ("apiPath", Is::Text(api_path))]).await
    }

    /// [`App::account_of_path`], whether or not the person is in use (`findOneCacheOriginal(Users, { apiPath })`).
    ///
    /// # Errors
    ///
    /// When MongoDB fails.
    pub async fn person_of_path(&self, api_path: &str) -> Outcome<Option<Arc<Document>>> {
        if !is_account_path(api_path) {
            return Ok(None);
        }
        self.find_one(collection::USERS, bson::doc! { "apiPath": api_path }).await
    }

    /// A read of a transaction (`crate::db`) : from the database, which holds what the transaction wrote; the
    /// cache is not used then.
    async fn read_in_transaction(
        &self,
        collection: &str,
        filter: Document,
        projection: Option<Document>,
        one: bool,
    ) -> Outcome<Arc<[Arc<Document>]>> {
        // What the transaction asked the same way before, and did not write since, is not asked again.
        let asked = format!("{filter}|{}|{one}", projection.as_ref().map(ToString::to_string).unwrap_or_default());
        if let Some(found) = crate::db::remembered(collection, &asked) {
            return Ok(found);
        }
        let documents = self.meta.database().collection::<Document>(collection);
        let mut find = documents.find(filter);
        if let Some(projection) = projection {
            find = find.projection(projection);
        }
        if one {
            find = find.limit(1);
        }
        let found = crate::db::all(find).await.map_err(crate::engine::mongo::exception)?;
        let found: Arc<[Arc<Document>]> = found.into_iter().map(Arc::new).collect();
        crate::db::remember(collection, asked, &found);
        Ok(found)
    }

    /// Every document of one of API Maker's collections matching `filter` (`MR.findCacheOriginal`).
    ///
    /// # Errors
    ///
    /// When MongoDB fails.
    #[am_boxed::boxed]
    pub async fn find(&self, collection: &str, filter: Document) -> Outcome<Arc<[Arc<Document>]>> {
        if crate::db::session().is_some() {
            return self.read_in_transaction(collection, filter, None, false).await;
        }
        self.meta.find(collection, filter).await.map_err(Thrown::from)
    }

    /// [`App::find`] for the reads every request makes, as [`App::find_one_by`].
    ///
    /// # Errors
    ///
    /// When MongoDB fails.
    pub async fn find_by(&self, collection: &str, fields: &[(&str, Is<'_>)]) -> Outcome<Arc<[Arc<Document>]>> {
        if crate::db::session().is_some() {
            return self.find(collection, am_meta::store::filter_of(fields)).await;
        }
        self.meta.find_by(collection, fields).await.map_err(Thrown::from)
    }

    /// [`App::find`] with a projection of MongoDB (`MR.findCacheOriginal` with a `select`).
    ///
    /// # Errors
    ///
    /// When MongoDB fails.
    pub async fn find_projected(
        &self,
        collection: &str,
        filter: Document,
        projection: Document,
    ) -> Outcome<Arc<[Arc<Document>]>> {
        if crate::db::session().is_some() {
            return self.read_in_transaction(collection, filter, Some(projection), false).await;
        }
        self.meta.find_projected(collection, filter, projection).await.map_err(Thrown::from)
    }

    /// [`App::find_one`] with a projection of MongoDB (`MR.findOneCacheOriginal` with a `select`).
    ///
    /// # Errors
    ///
    /// When MongoDB fails.
    pub async fn find_one_projected(
        &self,
        collection: &str,
        filter: Document,
        projection: Document,
    ) -> Outcome<Option<Arc<Document>>> {
        if crate::db::session().is_some() {
            return self
                .read_in_transaction(collection, filter, Some(projection), true)
                .await
                .map(|found| found.first().cloned());
        }
        self.meta.find_one_projected(collection, filter, projection).await.map_err(Thrown::from)
    }

    /// The parsed keys of a secret : what its code exported when it was saved.
    ///
    /// # Errors
    ///
    /// When the stored keys can not be decrypted with the `passDBEncryptDecrypt` of this installation.
    pub fn keys_of_secret(&self, secret: &Arc<Document>) -> Outcome<Arc<Result<Document, String>>> {
        let key = &self.settings.am.pass_db_encrypt_decrypt;
        let parsed = self.secret_keys.get_or_make(secret, |secret| {
            let stored = secret.get_str("keys").unwrap_or_default();
            let text = am_crypto::fixed_iv::decrypt(stored, key).unwrap_or_default();
            if text.is_empty() {
                return Err("Unable to read secret data.".to_owned());
            }
            match am_value::json::parse(&text) {
                Ok(Bson::Document(keys)) => Ok(keys),
                Ok(_) => Ok(Document::new()),
                Err(error) => Err(error.to_string()),
            }
        });
        match parsed.as_ref() {
            Ok(_) => Ok(parsed),
            Err(message) => Err(Thrown::exception(message.clone())),
        }
    }
}

/// How the code of the accounts is run by a process with these settings.
///
/// The agent in the containers is the program `AM_SANDBOX_AGENT` (or `--sandboxAgent`) names, else `am_agent`
/// next to this program, else one this machine builds for the machine of the containers
/// (`am_sandbox::agent::Supply`). `AM_SANDBOX_AGENT_BUILDER` names the image it is compiled in inside Docker.
///
/// The core of API Maker for the runners (the agent of a runner : an addon of Node-API for Node.js, Bun and Deno, and
/// the library of functions of C it loads : `am_sandbox::agent::CoreKind`) is looked for where `AM_SANDBOX_CORE` (or
/// `--sandboxCore`) says : the file of the addon of Node-API, with the other library next to it, or the folder which
/// holds both. Else next to this program (`am_agent.node`, `libam_agent.so`), as the releases deliver them, else where a developer built them for the machine of the containers
/// (`target/sandbox/`, `scripts/dev/sandbox-core.sh`). Every server looks for it : no setting turns that off. A
/// runtime whose library is not found has sandboxes without an agent, and the server says so in its log : their
/// runners ask the server for everything until the library is there.
///
/// The runners of this machine (`runOnNativeProcess`) load the same libraries, built for this machine
/// (`am_sandbox::native::Cores`) : where `AM_NATIVE_CORE` (or `--nativeCore`) says, else in the places above when a
/// library there is one for this machine (the libraries a release delivers are built for the machine it runs on), else
/// next to this program under the names cargo builds them with (`libam_napi.dylib` on a Mac, `am_napi.dll` on Windows,
/// as the releases for those deliver them). A debug build of this program takes an optimized build of them first
/// (`cargo build --profile fast -p am-napi -p am-ffi` : [`native_places`]). Of other sources than
/// the server, or for another machine, a library is left out, and the runners of its kind ask the server for everything.
fn sandbox_config(settings: &Settings, builds: Arc<dyn am_sandbox::Builds>) -> am_sandbox::Config {
    use am_sandbox::docker::{Docker, DockerHost};

    let am = &settings.am;
    // The servers of this machine share this folder. A server of a test of this crate has what is its own in the folder of the
    // test, which goes with the test : nothing of it meets a server which runs on this machine.
    let shared = std::env::temp_dir().join("api-maker");
    let scratch = if cfg!(test) { settings.app_root.clone() } else { shared.clone() };
    // The port tells the servers of one machine apart : each has its own containers and its own folders.
    let port = settings.am.port;
    let named = settings
        .args
        .get_string("sandboxAgent")
        .or_else(|| settings.env.get("AM_SANDBOX_AGENT").cloned())
        .filter(|path| !path.is_empty())
        .map(std::path::PathBuf::from);
    let agent = am_sandbox::agent::Supply {
        named,
        beside: crate::program::path().map(|program| program.with_file_name("am_agent")),
        cache: shared.join("agent"),
        builder: settings.env.get("AM_SANDBOX_AGENT_BUILDER").cloned().unwrap_or_default(),
    };
    // The packages code which runs on this machine asks for are found from the folder the backend runs in. (The runners
    // of the compiled languages work in folders of their own : see `temp` below.)
    let has_packages = settings.app_root.join("node_modules").is_dir();
    // A sandbox nothing used goes after the minutes of the installation (0 : never), unless its account says otherwise
    // (`settings.sandbox` : the sweep of every minute below).
    let idle = crate::sandbox_env::idle_of_minutes(am.sandbox.remove_sandbox_inactive_since_minutes);
    let docker = Docker::local();
    let repository = image_name_of(&am.sandbox.image_name.sandbox_node);
    let mut cores: Vec<std::path::PathBuf> = Vec::new();
    let named = settings.args.get_string("sandboxCore").or_else(|| settings.env.get("AM_SANDBOX_CORE").cloned());
    cores.extend(named.filter(|path| !path.is_empty()).map(std::path::PathBuf::from));
    if let Some(program) = crate::program::path() {
        cores.push(program.with_file_name("am_agent.node"));
        // A program built in the folder of its sources : `target/<profile>/api_maker_be`.
        if let Some(target) = program.parent().and_then(std::path::Path::parent) {
            cores.push(target.join("sandbox").join("am_agent.node"));
        }
    }
    // The runners of this machine load the same libraries built for this machine : where `AM_NATIVE_CORE` (or
    // `--nativeCore`) says, else where the ones of the sandboxes are when they are for this machine (a release on
    // Linux), else next to this program as cargo builds them beside it ; a debug build of it takes an optimized build
    // first (`target/fast/libam_napi.dylib`, …).
    let named = settings.args.get_string("nativeCore").or_else(|| settings.env.get("AM_NATIVE_CORE").cloned());
    let named = named.filter(|path| !path.is_empty()).map(std::path::PathBuf::from);
    let native_cores = am_sandbox::native::Cores::new(
        native_places(named, &cores, crate::program::path().as_deref()),
        crate::agent::wanted_build(settings),
        scratch.join(format!("server-{port}")).join("cores"),
    );
    let sockets = folder_of_sockets(settings, &docker, &scratch).map(|folder| folder.join(format!("links-{port}")));
    let host = DockerHost::new(docker, &repository, agent, Some(builds))
        .with_core(cores, crate::agent::wanted_build(settings));
    // The sandboxes are reached through a Unix socket each, where this server and their containers see the same
    // folder : nothing of the network is in the way of the frames then.
    let host = match sockets {
        // Whoever named the folder knows that the containers see it : no port of a sandbox is published then.
        Some(sockets) if named_folder_of_sockets(settings).is_some() => host.with_sockets(sockets).without_ports(),
        Some(sockets) => host.with_sockets(sockets),
        None => host,
    };
    // A machine without Docker runs the sandboxes as processes of its own (`AM_SANDBOX_HOST=local`) : the runtimes of
    // the code have to be installed on it, and nothing keeps the code of an account apart from the machine. For
    // development, and for a machine of one account.
    let local = settings.env.get("AM_SANDBOX_HOST").is_some_and(|host| host == "local");
    let host: Arc<dyn am_sandbox::Host> = match local.then(|| {
        am_sandbox::LocalHost::new(am_sandbox::Runtimes::built_in(), scratch.join(format!("sandboxes-{port}")))
    }) {
        Some(Ok(local)) if no_sockets(settings) => Arc::new(local.without_sockets()),
        Some(Ok(local)) => Arc::new(local),
        Some(Err(error)) => {
            tracing::warn!(%error, "the sandboxes can not run on this machine itself : they run in Docker");
            Arc::new(host)
        }
        None => Arc::new(host),
    };
    let uploads = uploads_binds(&settings.app_root);
    am_sandbox::Config {
        runtimes: am_sandbox::Runtimes::built_in(),
        home: scratch.join("runners"),
        native: am_sandbox::native::Options {
            // What the runners of this machine write : the server's own.
            temp: Some(scratch.join(format!("server-{port}"))),
            working_folder: has_packages.then(|| settings.app_root.clone()),
            patience: Duration::from_secs(20),
            cores: Some(Arc::new(native_cores)),
            // A runner which works in a folder of its own finds the uploads there, as the code of a sandbox does : the
            // folder of the server, because it runs the code of every account.
            shared: am_sandbox::host::below_work(&uploads),
        },
        host,
        container_prefix: format!("AM____{port}____user____"),
        binds: Vec::new(),
        // The code of an account sees the files of its account, and none of another one ([`crate::files::own_folder`]).
        own_binds: uploads,
        // What code can ask the environment : that it runs in a sandbox, and the heap Node.js and Deno may take. Nothing of the
        // backend is in it.
        env: [
            Some("IS_INSIDE_SANDBOX=true".to_owned()),
            Some(format!(
                "NODE_OPTIONS=--max-old-space-size={}",
                crate::machine::sandbox_max_old_space_mb(am.sandbox.sandbox_max_old_space_mb)
            )),
            // The same for Deno, which reads the options of its engine under a name of its own.
            Some(format!(
                "DENO_V8_FLAGS=--max-old-space-size={}",
                crate::machine::sandbox_max_old_space_mb(am.sandbox.sandbox_max_old_space_mb)
            )),
            // How many threads the agent of a sandbox works with, when who starts the server says so (`AM_AGENT_THREADS`).
            std::env::var("AM_AGENT_THREADS")
                .ok()
                .filter(|threads| threads.parse::<usize>().is_ok())
                .map(|threads| format!("AM_AGENT_THREADS={threads}")),
        ]
        .into_iter()
        .flatten()
        .collect(),
        start_patience: Duration::from_secs(60),
        idle,
        output: None,
        // A runner of some languages serves one piece of code at a time : as many runners per sandbox as the machine
        // has cores, so that a sandbox keeps every processor busy.
        runners: am_settings::machine_cores(),
    }
}

/// The places the runners of this machine look for the libraries of their agents in, the first first
/// ([`am_sandbox::native::Cores`]) : the one who starts the server names (`named`), the places of the libraries of
/// the sandboxes (`sandboxes` : taken when they are built for this machine, as a release on Linux has them), then the
/// folder of the server (`program`), where cargo builds them beside it. A debug build of the server
/// (`target/debug/api_maker_be`) looks for an optimized build of them first, after the named one : the profiles `fast`,
/// then `release`. (The places of the sandboxes next to it would give it the debug build cargo made there.)
///
/// An agent built with the profile `dev` answers what the code asks of `g.sys` with nearly twice the processor time of
/// an optimized one (the benchmark of a custom API on Bun : its runner used 0.36 ms of processor time a request with a
/// debug build, 0.19 ms with an optimized one). The sandboxes have optimized libraries (`scripts/dev/sandbox-core.sh`) :
/// a server an editor builds and runs in `target/debug` would leave its own runners slower than its sandboxes, which
/// the code marked `runOnNativeProcess` is meant to be faster than.
fn native_places(
    named: Option<std::path::PathBuf>,
    sandboxes: &[std::path::PathBuf],
    program: Option<&std::path::Path>,
) -> Vec<std::path::PathBuf> {
    let mut places: Vec<std::path::PathBuf> = named.into_iter().collect();
    let folder = program.and_then(std::path::Path::parent);
    if let Some(folder) = folder
        && folder.file_name().is_some_and(|profile| profile == "debug")
        && let Some(target) = folder.parent()
    {
        places.extend(["fast", "release"].map(|profile| target.join(profile)));
    }
    places.extend(sandboxes.iter().cloned());
    places.extend(folder.map(std::path::Path::to_path_buf));
    places
}

/// What a variable says, in the settings of the server or in its environment : nothing when it is not set.
fn said(settings: &Settings, name: &str) -> Option<String> {
    settings.env.get(name).cloned().or_else(|| std::env::var(name).ok()).filter(|value| !value.is_empty())
}

/// Whether who starts the server said that its sandboxes are reached by their ports alone : `AM_SANDBOX_UNIX=0`, or
/// `AM_SANDBOX_DIRECT=0` (every sandbox on its published port).
fn no_sockets(settings: &Settings) -> bool {
    said(settings, "AM_SANDBOX_UNIX").as_deref() == Some("0")
        || said(settings, "AM_SANDBOX_DIRECT").as_deref() == Some("0")
}

/// The folder of the sockets of the sandboxes which whoever starts the server named (`AM_SANDBOX_UNIX`).
fn named_folder_of_sockets(settings: &Settings) -> Option<std::path::PathBuf> {
    said(settings, "AM_SANDBOX_UNIX").map(std::path::PathBuf::from).filter(|folder| folder.is_absolute())
}

/// The folder of this machine the sandboxes get their Unix sockets in, when a folder this server makes is the same
/// folder for the containers of its engine : the server is a process of the machine of the engine. So on Linux, with
/// the engine asked at a socket of this machine, and the server not in a container of its own (a folder of a
/// container is no folder of the machine) : the scratch folder of the server. Elsewhere the engine runs in a machine
/// of its own (macOS, Windows) or on another one, and there is none.
///
/// `AM_SANDBOX_UNIX` has the last word : `0` says no (and so does `AM_SANDBOX_DIRECT=0` : every sandbox on its
/// published port) ; the path of a folder says yes, there : for a server in a container which has that folder of the
/// machine at the same path (the engine is handed the path as it is), and for one whose engine publishes no ports (a Docker
/// without root). A sandbox has no port of this machine then : its socket is the way.
fn folder_of_sockets(
    settings: &Settings,
    docker: &am_sandbox::docker::Docker,
    scratch: &std::path::Path,
) -> Option<std::path::PathBuf> {
    if no_sockets(settings) {
        return None;
    }
    if let Some(folder) = named_folder_of_sockets(settings) {
        return Some(folder);
    }
    #[cfg(unix)]
    let at_a_socket = matches!(docker.endpoint(), am_sandbox::docker::Endpoint::Socket(_));
    #[cfg(not(unix))]
    let at_a_socket = {
        let _ = docker;
        false
    };
    (cfg!(target_os = "linux") && at_a_socket && !std::path::Path::new("/.dockerenv").exists())
        .then(|| scratch.to_owned())
}

/// The folder of the files which were sent to the APIs (`uploads` in the folder the backend runs in), as the
/// sandboxes see it : `uploads` in the folder their code works in, and where a sandbox of the Node.js backend
/// has it. Each account has a part of it for itself, which its sandboxes see in its place
/// ([`am_sandbox::Config::own_binds`]). The folder is made when it is not there : a container can not be started with a
/// folder which is missing.
fn uploads_binds(app_root: &std::path::Path) -> Vec<String> {
    let uploads = crate::files::folder_of(app_root);
    if let Err(error) = std::fs::create_dir_all(&uploads) {
        tracing::warn!(folder = %uploads.display(), %error, "the folder of the uploads can not be made : the sandboxes go without it");
        return Vec::new();
    }
    let host = uploads.display();
    vec![format!("{host}:{}/uploads", am_sandbox::agent::WORK), format!("{host}:/usr/src/app/uploads")]
}

/// The name of the images of the sandboxes, from the name the settings give the images of the Node.js backend
/// (`am/sandbox-node`) : `am/sandbox-rs`. The Node.js backend removes every image without a container whose name
/// holds the name of its own images, so the name of these never does.
/// The repository of the images of the sandboxes of this server (`am/sandbox-rs`), from the name api_maker_be gives
/// its own (`sandbox.imageName.sandboxNode`).
pub(crate) fn image_name_of(sandbox_node: &str) -> String {
    let base = sandbox_node.trim_end_matches('/');
    let base = base.strip_suffix("-node").unwrap_or(base);
    if base.is_empty() { "am/sandbox-rs".to_owned() } else { format!("{base}-rs") }
}

/// The names of API Maker's own collections.
pub mod collection {
    #![allow(missing_docs, reason = "the names say what they are")]
    pub const USERS: &str = "am_users";
    pub const INSTANCES: &str = "am_instances";
    pub const SCHEMAS: &str = "am_schemas";
    pub const GROUPS: &str = "am_groups";
    pub const API_USERS: &str = "am_api_users";
    pub const SECRETS: &str = "am_secrets";
    pub const CUSTOM_APIS: &str = "am_custom_apis";
    pub const AUTH_PROVIDERS: &str = "am_auth_providers";
    pub const EVENTS: &str = "am_events";
    pub const WEB_SOCKET_EVENTS: &str = "am_web_socket_events";
    pub const INSTANCE_API_SETTINGS: &str = "am_instance_api_settings";
    pub const INSTANCE_API_HOOKS: &str = "am_instance_api_hooks";
    pub const INSTANCE_HOOKS: &str = "am_instance_hooks";
    pub const DATABASE_HOOKS: &str = "am_database_hooks";
    pub const COLLECTION_HOOKS: &str = "am_collection_hooks";
    pub const SYSTEM_API_SETTINGS: &str = "am_system_api_settings";
    pub const SYSTEM_API_HOOKS: &str = "am_system_api_hooks";
    pub const ROOT_USER_SETTINGS: &str = "am_root_user_settings";
    pub const LOG_PROFILES: &str = "am_log_profiles";
    pub const INDEX_CREATE_LOGS: &str = "am_index_create_logs";
    pub const UTILITY_CLASSES: &str = "am_utility_classes";
    pub const TEST_CASES: &str = "am_test_cases";
    pub const DATABASE_MIGRATIONS: &str = "am_database_migrations";
    pub const DEPLOYMENT_HOOKS: &str = "am_deployment_hooks";
    pub const ENGINE_HOOKS: &str = "am_engine_hooks";
    pub const PROCESS_INITIALIZERS: &str = "am_process_initializers";
    pub const SCHEDULERS: &str = "am_schedulers";
    /// The sessions of the people of the admin panel, one for every sign in (`sites::users::sessions`).
    pub const USER_SESSIONS: &str = "am_user_sessions";
}

/// Something worked out from several documents of API Maker's own collections, kept under a key until one of
/// those collections changes.
///
/// What is worked out while the collections change is not kept : it could be made of what was read before the
/// change.
#[derive(Debug)]
pub struct Derived<T: ?Sized, K = String> {
    generation: AtomicU64,
    /// Read by every request, written once per key : the readers never wait for each other.
    entries: RwLock<crate::FastMap<K, Arc<T>>>,
}

impl<T: ?Sized, K> Default for Derived<T, K> {
    fn default() -> Self {
        Self { generation: AtomicU64::new(0), entries: RwLock::new(crate::FastMap::default()) }
    }
}

impl<T: ?Sized, K: Eq + std::hash::Hash> Derived<T, K> {
    /// What is kept under a key.
    #[must_use]
    pub fn get<Q: Eq + std::hash::Hash + ?Sized>(&self, key: &Q) -> Option<Arc<T>>
    where
        K: std::borrow::Borrow<Q>,
    {
        self.entries.read().get(key).cloned()
    }

    /// The state of the collections, to hand to [`Derived::put`] : taken before they are read.
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    /// Keeps a value under a key, unless the collections changed since `generation` was taken. The keys come
    /// from requests : past [`Derived::MOST`] of them, what was kept goes, and is worked out again as needed.
    pub fn put(&self, key: K, value: Arc<T>, generation: u64) {
        let mut entries = self.entries.write();
        if self.generation.load(Ordering::Acquire) == generation {
            if entries.len() >= Self::MOST && !entries.contains_key(&key) {
                entries.clear();
            }
            entries.insert(key, value);
        }
    }

    /// The most keys something is kept under.
    pub const MOST: usize = 10_000;

    /// Drops everything : a collection changed.
    pub fn clear(&self) {
        let mut entries = self.entries.write();
        self.generation.fetch_add(1, Ordering::AcqRel);
        entries.clear();
    }

    /// Number of keys something is kept under.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.read().len()
    }

    /// `true` when nothing is kept.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Something worked out from a cached document, kept as long as that very document is the cached one.
///
/// The Node.js backend stores such things on the cached object itself (the parsed keys on a secret). Here the
/// documents are shared and never changed, so what is derived from one is filed under the document it came from.
#[derive(Debug)]
pub struct Memo<T> {
    /// Read by every request which needs it, written once per document : the readers never wait for each other.
    entries: RwLock<HashMap<usize, MemoEntry<T>>>,
}

/// The document something was made from, and what was made.
type MemoEntry<T> = (Weak<Document>, Arc<T>);

impl<T> Default for Memo<T> {
    fn default() -> Self {
        Self { entries: RwLock::new(HashMap::new()) }
    }
}

impl<T> Memo<T> {
    /// What was made from `source` before, or what `make` makes from it now.
    pub fn get_or_make(&self, source: &Arc<Document>, make: impl FnOnce(&Document) -> T) -> Arc<T> {
        let address = Arc::as_ptr(source) as usize;
        // The entry of the very document : a weak reference keeps the memory of its document, so no other document
        // is ever at that address while the entry is there (and no count shared by every request is touched).
        let made = |entries: &HashMap<usize, MemoEntry<T>>| {
            entries
                .get(&address)
                .filter(|(owner, _)| std::ptr::eq(owner.as_ptr(), Arc::as_ptr(source)))
                .map(|(_, value)| Arc::clone(value))
        };
        if let Some(value) = made(&self.entries.read()) {
            return value;
        }
        let mut entries = self.entries.write();
        // Made by another thread meanwhile.
        if let Some(value) = made(&entries) {
            return value;
        }
        // Documents which are gone leave their entries behind : they go when the map has grown.
        if entries.len() >= 256 {
            entries.retain(|_, (owner, _)| owner.strong_count() > 0);
        }
        let value = Arc::new(make(source));
        entries.insert(address, (Arc::downgrade(source), Arc::clone(&value)));
        value
    }

    /// Number of documents something is kept for.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.read().len()
    }

    /// `true` when nothing is kept.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use bson::doc;

    use super::*;

    #[tokio::test]
    async fn what_is_encrypted_for_the_database_is_sealed_where_the_settings_say_so_and_read_either_way() {
        const KEY: &str = "0123456789abcdef0123456789abcdef";
        let read = |text: &str| am_crypto::fixed_iv::decrypt(text, KEY);
        // As the Node.js backend writes it, unless the settings say otherwise.
        let (as_node, _root) = crate::testing::app_with(&[("am__passDBEncryptDecrypt", KEY)]).await;
        assert!(!as_node.settings.am.sealed_secrets);
        let kept = as_node.encrypt_for_database("hello world").expect("encrypted");
        assert_eq!(kept, "uX9jqNKPxVIJK6{g2afnPnp8/QQn6Or6");
        // Sealed : another text, which says what it is, and the same one for the same value every time.
        let sealing = [("am__passDBEncryptDecrypt", KEY), ("am__sealedSecrets", "true")];
        let (sealed, _root) = crate::testing::app_with(&sealing).await;
        assert!(sealed.settings.am.sealed_secrets);
        let anew = sealed.encrypt_for_database("hello world").expect("sealed");
        assert!(am_crypto::v2::is(&anew), "{anew}");
        assert_eq!(sealed.encrypt_for_database("hello world").as_deref(), Ok(anew.as_str()));
        assert_ne!(sealed.encrypt_for_database("hello worle").as_deref(), Ok(anew.as_str()));
        // A server reads what either of them wrote, whatever it writes itself : a setting which is turned on, or
        // off again, leaves nothing which can not be read.
        for text in [&kept, &anew] {
            assert_eq!(read(text).as_deref(), Ok("hello world"));
        }
        // A secret of another length than the Node.js backend takes : sealed all the same.
        assert!(encrypted_for_database("x", "short", false).is_err());
        let short = encrypted_for_database("x", "short", true).expect("sealed");
        assert_eq!(am_crypto::fixed_iv::decrypt(&short, "short").as_deref(), Ok("x"));
    }

    #[test]
    fn the_images_of_the_sandboxes_are_named_after_the_setting_without_its_name_in_theirs() {
        assert_eq!(image_name_of("am/sandbox-node"), "am/sandbox-rs");
        assert_eq!(image_name_of("registry.example/team/sandbox-node/"), "registry.example/team/sandbox-rs");
        assert_eq!(image_name_of("my-images"), "my-images-rs");
        assert_eq!(image_name_of(""), "am/sandbox-rs");
        assert!(!image_name_of("am/sandbox-node").contains("am/sandbox-node"));
    }

    #[test]
    fn what_is_made_from_a_document_is_made_once() {
        let memo: Memo<String> = Memo::default();
        let made = AtomicUsize::new(0);
        let make = |document: &Document| {
            made.fetch_add(1, Ordering::Relaxed);
            document.get_str("name").unwrap_or_default().to_uppercase()
        };

        let first = Arc::new(doc! { "name": "a" });
        assert_eq!(*memo.get_or_make(&first, make), "A");
        assert_eq!(*memo.get_or_make(&first, make), "A");
        assert_eq!(made.load(Ordering::Relaxed), 1);

        // The same content in another document is another document.
        let second = Arc::new(doc! { "name": "a" });
        assert_eq!(*memo.get_or_make(&second, make), "A");
        assert_eq!(made.load(Ordering::Relaxed), 2);
        assert_eq!(memo.len(), 2);
    }

    #[test]
    fn what_is_derived_while_the_collections_change_is_not_kept() {
        let derived: Derived<[u8]> = Derived::default();
        let before = derived.generation();
        derived.put("a".to_owned(), Arc::from(vec![1_u8]), before);
        assert_eq!(derived.get("a").as_deref(), Some(&[1_u8][..]));

        // Read before a change, kept after it : that would be stale for ever.
        derived.clear();
        assert!(derived.is_empty());
        derived.put("a".to_owned(), Arc::from(vec![2_u8]), before);
        assert_eq!(derived.get("a"), None);
        derived.put("a".to_owned(), Arc::from(vec![3_u8]), derived.generation());
        assert_eq!(derived.len(), 1);
    }

    #[test]
    fn what_can_be_the_path_of_no_account_is_not_one() {
        for path in ["shop", "my-shop_2", "Shop.Of.Maria", "a b", "दुकान", "", &"p".repeat(255)] {
            assert!(is_account_path(path), "{path}");
        }
        for path in [
            "shop\n",
            "sh\u{0}op",
            "\u{1b}[31mshop",
            "shop\r\nx-header: 1",
            "\u{7f}",
            &"p".repeat(256),
            &"p".repeat(1 << 20),
        ] {
            assert!(!is_account_path(path), "{} bytes", path.len());
        }
    }

    /// What a caller writes where the path of an account stands was looked for whatever it was : a megabyte of it,
    /// or a line of a log.
    #[tokio::test]
    async fn an_account_is_looked_for_only_by_what_can_be_its_path() {
        // The database of this application is not there : what is asked of it fails, what is not asked does not.
        let (app, _root) = crate::testing::app().await;
        for path in ["shop\n", "\u{0}", &"p".repeat(4096)] {
            assert_eq!(app.account_of_path(path).await.ok(), Some(None), "{} bytes", path.len());
            assert_eq!(app.person_of_path(path).await.ok(), Some(None), "{} bytes", path.len());
        }
        assert!(app.meta.cache().is_empty(), "and nothing is kept of it");
    }

    #[tokio::test]
    async fn the_token_of_the_process_is_the_whole_token_and_never_no_token() {
        let (app, _root) = crate::testing::app_with(&[("--ACCESS_TOKEN", "abcd_6666666666")]).await;
        assert!(app.is_access_token("abcd_6666666666"));
        for given in ["", "abcd_666666666", "abcd_66666666666", "ABCD_6666666666", " abcd_6666666666", "abcd"] {
            assert!(!app.is_access_token(given), "{given}");
        }
        // A process which was started without one takes none : no token is not the token of such a process.
        let (plain, _root) = crate::testing::app().await;
        for given in ["", "abcd_6666666666"] {
            assert!(!plain.is_access_token(given), "{given}");
        }
    }

    /// A server starts with every kind of database it knows and none of their drivers. An instance or a secret which
    /// changed (the pools are retired then) and the look for connections nothing uses (every minute, the first time at
    /// once) load none : the first instance of a kind which is worked with loads its driver, and no other.
    #[tokio::test]
    async fn a_server_starts_without_the_driver_of_any_database() {
        let (app, _root) = crate::testing::app().await;
        let kinds = ["MARIA_DB", "MONGO_DB", "MYSQL_DB", "POSTGRE_SQL_DB"];
        assert_eq!(app.engines.names(), kinds);
        assert!(app.engines.loaded().is_empty());
        app.meta.cache().invalidate(collection::INSTANCES);
        app.meta.cache().invalidate(collection::SECRETS);
        app.retire_pools();
        app.engines.sweep(Duration::ZERO);
        // The look of every minute has its first turn.
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(app.engines.loaded().is_empty());
        assert_eq!(
            app.engines.kind_of(&doc! { "type": "POSTGRE_SQL_DB" }).and_then(|kind| kind.default_schema),
            Some("public")
        );
        assert!(app.engines.loaded().is_empty(), "what is known of a kind loads nothing");

        assert!(app.engines.of_instance(&doc! { "name": "shop", "type": "MARIA_DB" }).is_some());
        assert_eq!(app.engines.loaded(), ["MARIA_DB"]);
        app.retire_pools();
        assert_eq!(app.engines.loaded(), ["MARIA_DB"]);
        // A kind of database an instance can not be has no driver.
        assert!(app.engines.of_instance(&doc! { "name": "shop", "type": "CASSANDRA_DB" }).is_none());
        assert_eq!(app.engines.loaded(), ["MARIA_DB"]);
    }

    #[test]
    fn the_runners_of_this_machine_take_an_optimized_build_of_their_libraries_first() {
        let path = std::path::PathBuf::from;
        let sandboxes = [path("/src/target/debug/am_agent.node"), path("/src/target/sandbox/am_agent.node")];
        // A server an editor built and runs : the libraries cargo builds with the profiles `fast` and `release` come
        // right after what is named, before the places of the libraries of the sandboxes, of which the one next to the
        // server would give the debug build cargo made there.
        let places = native_places(
            Some(path("/named")),
            &sandboxes,
            Some(std::path::Path::new("/src/target/debug/api_maker_be")),
        );
        let expected = [
            "/named",
            "/src/target/fast",
            "/src/target/release",
            "/src/target/debug/am_agent.node",
            "/src/target/sandbox/am_agent.node",
            "/src/target/debug",
        ];
        assert_eq!(places, expected.map(path));
        // The same for a debug build for another machine, which cargo puts below its triple.
        let places = native_places(
            None,
            &[],
            Some(std::path::Path::new("/src/target/x86_64-unknown-linux-gnu/debug/api_maker_be")),
        );
        let triple = "/src/target/x86_64-unknown-linux-gnu";
        assert_eq!(places, ["fast", "release", "debug"].map(|profile| path(triple).join(profile)));
        // An optimized server, and one which was installed (a release), look next to themselves only, as they always did.
        for (program, folder) in [
            ("/src/target/fast/api_maker_be", "/src/target/fast"),
            ("/src/target/release/api_maker_be", "/src/target/release"),
            ("/opt/api-maker/api_maker_be", "/opt/api-maker"),
        ] {
            assert_eq!(native_places(None, &[], Some(std::path::Path::new(program))), [path(folder)], "{program}");
        }
        assert_eq!(native_places(None, &[], None), Vec::<std::path::PathBuf>::new());
    }

    #[test]
    fn entries_of_documents_which_are_gone_are_dropped() {
        let memo: Memo<usize> = Memo::default();
        for index in 0..300 {
            let document = Arc::new(doc! { "index": index });
            memo.get_or_make(&document, |_| 1);
        }
        assert!(memo.len() < 256);
        assert!(!memo.is_empty());
    }
}
