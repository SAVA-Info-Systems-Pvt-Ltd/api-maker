//! Starting the whole server : API Maker's own database, the listener of the APIs and of the web sockets, the admin
//! panel, and the work which goes on next to the requests (schedulers, the numbers of the dashboard).
//!
//! The program (`api_maker_be`) calls [`serve`] with the settings it loaded and the signal which stops it. Tests
//! call it too : the server then runs inside the process of the tests, with the code they are compiled from.

use std::future::Future;
use std::sync::Arc;

use am_core::configuration::NotRead;
use am_meta::{MetaStore, events};
use am_settings::{Layers, LoadOptions, Settings};

use crate::{AppState, Server};

/// The settings of the process : its files, its environment and its command line, with the settings the root user
/// keeps in the main database (the page Deployment settings, [`am_core::configuration`]) when the settings can be used
/// with them. Read before the runtime of the process is built.
///
/// A server whose settings could not be used with the settings of the root user starts without them, and says why : in
/// its log, and on the page Deployment settings ([`Settings::configured_refused`]). So a value the root user saved never
/// keeps a server from starting, and a server is set right from the admin panel again.
///
/// # Errors
///
/// When a file can not be read, when the settings can not be used without the settings of the root user either (what is
/// missing is said), and when the main database can not be reached.
pub fn load_settings(options: LoadOptions) -> Result<Settings, Box<dyn std::error::Error>> {
    let layers = Arc::new(Layers::read(options)?);
    // Without its database or its key nothing can be read : the check of the settings says what is missing.
    let Some((connection, key)) = layers.bootstrap() else { return Ok(Settings::assemble(layers, None)?) };
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let read = runtime.block_on(am_core::configuration::read_at_start(&connection, &key, &layers.app_root));
    drop(runtime);
    let configured = match read {
        Ok(configured) => configured,
        Err(NotRead::Unreachable(error)) => return Err(error.into()),
        Err(NotRead::Unusable(problem)) => {
            let mut settings = Settings::assemble(layers, None)?;
            tracing::warn!("⚠️ The deployment settings of the root user are not used : {problem}");
            settings.configured_refused = vec![problem];
            return Ok(settings);
        }
    };
    if configured.is_empty() {
        return Ok(Settings::assemble(layers, None)?);
    }
    let count = configured.values.len();
    match Settings::assemble(Arc::clone(&layers), Some(configured)) {
        Ok(settings) => {
            tracing::info!(
                "🔧 Deployment settings of the root user : {count} value{} read from the main database",
                if count == 1 { "" } else { "s" }
            );
            Ok(settings)
        }
        Err(error) => {
            let mut settings = Settings::assemble(layers, None)?;
            let problems = am_core::configuration::problems_of(&error);
            tracing::warn!(
                "⚠️ The deployment settings of the root user are not used, the settings could not be used with it :\n  - {}",
                problems.join("\n  - ")
            );
            settings.configured_refused = problems;
            Ok(settings)
        }
    }
}

/// How a server stopped.
#[derive(Debug, Default)]
pub struct Stopped {
    /// A restart was asked (the admin panel, a deployment) : the process starts the program again.
    pub restart: bool,
    /// The listening sockets kept for the next program of a restart, by port ([`am_edge::handoff`]) : the clients which
    /// come meanwhile wait in the queue of the kernel, none is refused.
    pub listeners: Vec<(u16, std::net::TcpListener)>,
}

/// How a process serves : the program of the server, or an app which loaded the engine into its own process (crate
/// `am-library`).
#[derive(Default)]
pub struct Serving {
    /// A socket of 127.0.0.1 the process bound itself, which the server listens on instead of the ports of its
    /// settings : the APIs are reached there by what the engine starts itself (the Edge Functions of a project), and
    /// no port of the settings is opened (the APIs, the admin panel, the built-in web server, the mail catcher, the
    /// local socket of a project). Its port is the port of the settings (`am__port`) : the sandboxes, the folders and
    /// the name of the server among the servers of the installation are told apart by it, as for any server.
    pub private: Option<std::net::TcpListener>,
    /// The process is an app which loaded the engine : it is the app's, and stays so (no version a deployment staged
    /// takes its place).
    pub in_app: bool,
    /// Handed the state of the server once it answers requests : an app sends its own requests to it, in its process.
    #[allow(clippy::type_complexity, reason = "a function called once, with the state")]
    pub started: Option<Box<dyn FnOnce(Arc<AppState>) + Send>>,
}

impl std::fmt::Debug for Serving {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Serving")
            .field("private", &self.private)
            .field("in_app", &self.in_app)
            .finish_non_exhaustive()
    }
}

/// Serves until `stop` completes, or a restart is asked from the admin panel : whether a restart was asked, and the
/// listening sockets a restart keeps.
///
/// # Errors
///
/// When the server can not start : the main database or Redis is not reached, the port is taken, a migration of
/// API Maker's own data fails.
pub async fn serve(
    settings: Arc<Settings>,
    stop: impl Future<Output = ()> + Send,
) -> Result<Stopped, Box<dyn std::error::Error>> {
    serve_with(settings, stop, Serving::default()).await
}

/// [`serve`], the way `serving` says.
///
/// # Errors
///
/// See [`serve`].
#[allow(clippy::too_many_lines, reason = "the start of the server, step after step, as it was in one function")]
pub async fn serve_with(
    settings: Arc<Settings>,
    stop: impl Future<Output = ()> + Send,
    serving: Serving,
) -> Result<Stopped, Box<dyn std::error::Error>> {
    let Serving { private, in_app, started } = serving;
    // The ports of the settings are opened unless the server listens on a private socket.
    let public = private.is_none();
    // The sources this program was built from : the core of its sandboxes has to be built from the same.
    am_core::agent::built_from(am_build::BUILD);
    let meta = connect_meta(&settings).await?;

    // Every connection is an open file : the process takes as many as it is allowed, before it listens.
    let open_files = crate::raise_open_files_limit();
    let port = settings.am.port;
    let workers = am_settings::machine_cores();
    // The admin panel, on a port of its own, when the settings name its folder.
    let panel_port = settings.am.admin_panel.port;
    let panel = if public {
        crate::panel::Panel::bind(&settings)
            .map_err(|error| format!("unable to serve the admin panel on port {panel_port}: {error}"))?
    } else {
        None
    };
    let state = Arc::new(AppState::new(settings, meta));
    let server = match private {
        Some(listener) => Server::private(Arc::clone(&state), listener)
            .map_err(|error| format!("unable to listen on the private port {port}: {error}"))?,
        None => {
            let mut waiting = crate::own_port::Waiting::new(port);
            loop {
                match Server::bind(Arc::clone(&state)) {
                    Ok(server) => break server,
                    Err(error) if waiting.again(&error).await => {}
                    Err(error) => return Err(format!("unable to listen on port {port}: {error}").into()),
                }
            }
        }
    };
    if public {
        crate::own_port::keep(port);
    }
    // The panel stops accepting when the server does : its socket is kept for the next program of a restart.
    let (panel_stop, panel_stopped) = tokio::sync::oneshot::channel::<()>();
    let panel = panel.map(|panel| {
        tracing::info!("✅ Admin panel served on port : http://0.0.0.0:{panel_port}");
        tokio::spawn(panel.serve(async move {
            let _ = panel_stopped.await;
        }))
    });
    // The sandboxes of Node.js whose image has the core of API Maker answer requests whole, as agents.
    am_core::agent::enable(&state.core);
    // The sandboxes an earlier process of this worker left behind are of no use to this one.
    let sandboxes = Arc::clone(&state.core.sandboxes);
    {
        let sandboxes = Arc::clone(&sandboxes);
        tokio::spawn(async move { sandboxes.remove_leftovers().await });
    }
    // The settings of the root user are made when there are none, with a secret for the tokens of the API users.
    if let Err(error) = am_core::sites::settings::ensure(&state.core).await {
        tracing::warn!(
            error = am_core::system::indexes::said(&error),
            "the settings of the root user could not be made"
        );
    }
    // The Redis of the cached answers and of the keys of the code : the one of the deployment settings, else the one
    // of the settings of the server.
    am_core::cache::follow_root_settings(&state.core).await;
    // The indexes of API Maker's own collections, as the models of the Node.js backend make them.
    am_core::model_indexes::start(&state.core);
    // The migrations of API Maker's own data, then the users an installation comes with.
    if let Err(error) = am_core::startup::migrate(&state.core).await {
        return Err(format!("Migration script execution failed : {error}").into());
    }
    am_core::startup::default_users(&state.core);
    // The Supabase-compatible endpoints of the project folder this server runs (`am__project`) : a server on a private
    // port describes nothing, the engine of the project another process runs keeps its description.
    if let Err(error) = am_core::supabase::start(&state.core, public).await {
        return Err(format!("the project : {error}").into());
    }
    if public {
        crate::supabase::serve_mail(&state, server.stop_signal().subscribe());
        #[cfg(unix)]
        crate::supabase::serve_local(&state, server.stop_signal().subscribe());
    }
    // The work on clocks : the schedulers of the accounts.
    am_core::jobs::start(&state.core);
    if public {
        tracing::info!("✅ Server started on port : http://0.0.0.0:{port} ({workers} worker threads)");
        tracing::info!("✅ WebSocket server started on the same port : ws://0.0.0.0:{port}");
    } else {
        tracing::info!(
            "✅ Engine started in the process of the app ({workers} worker threads) : its own port only, http://127.0.0.1:{port}"
        );
    }
    match (open_files, state.intake.most_connections()) {
        (Some(limit), Some(most)) => {
            let web_sockets = state.intake.most_web_sockets().unwrap_or(most);
            tracing::info!(
                "up to {most} connections at the same time, of {limit} open files (ulimit -n) : {web_sockets} of them \
                 for web sockets at the most, the others are kept for the calls of the APIs"
            );
        }
        (Some(limit), None) => tracing::info!("up to {limit} open files : one for every connection (ulimit -n)"),
        (None, Some(most)) => tracing::info!("up to {most} connections at the same time"),
        (None, None) => tracing::info!("no limit on open files"),
    }
    // The firewall of the machine tracks every connection (Docker makes it) : its table can be what ends first. Only a
    // server whose ports are open takes clients.
    match public
        .then(|| {
            crate::server::tracked_connections_said(
                crate::server::tracked_connections_limit(),
                state.intake.most_connections(),
                crate::server::memory_of_the_machine(),
            )
        })
        .flatten()
    {
        Some((true, said)) => tracing::warn!("⚠️ {said}"),
        Some((false, said)) => tracing::info!("{said}"),
        None => {}
    }
    // The memory the kernel gives its TCP connections : raised as the connections of this server come.
    if public
        && let Some(said) =
            crate::tcp_memory::said_at_the_start(&crate::tcp_memory::Linux, state.settings.am.tcp_memory_percent)
    {
        tracing::info!("{said}");
    }
    // What is set as on a machine of development : said every time, so it is not left that way by mistake.
    for warning in am_core::startup::warnings_of(&state.settings) {
        tracing::warn!("⚠️ {warning}");
    }
    // A version a deployment just put in place serves : it stays. (An app is never replaced by a version.)
    if !in_app {
        am_core::self_update::serving();
    }
    // The app which loaded the engine sends its requests from now on.
    if let Some(started) = started {
        started(Arc::clone(&state));
    }

    let restart = Arc::clone(&state.core);
    let kept = server
        .serve_and_keep(async move {
            tokio::select! {
                () = stop => {}
                () = restart.restart.wait() => tracing::info!("restart asked, stopping"),
            }
        })
        .await;
    let restarting = state.core.restart.is_asked();
    let mut listeners = Vec::new();
    if let Some(kept) = kept {
        listeners.push((port, kept));
    }
    let _ = panel_stop.send(());
    if let Some(panel) = panel
        && let Ok(Some(kept)) = panel.await
        && restarting
    {
        listeners.push((panel_port, kept));
    }
    // What the requests left to be done behind their answers is done before the process goes : the entries of
    // the logs which wait are written. A database which does not answer does not keep the process.
    let behind = async {
        state.core.sandboxes.settle(BEHIND_PATIENCE).await;
        state.core.background.wait_for_all().await;
        state.core.logs.write_all(&state.core).await;
    };
    if tokio::time::timeout(BEHIND_PATIENCE, behind).await.is_err() {
        tracing::warn!("the work behind the answers was not over in time");
    }
    // The other servers take the schedulers of this one at once, and stop counting it ; the feed of the database of
    // a project too (Realtime, the WebSocket events of its tables, its webhooks).
    am_core::supabase::stop(&state.core).await;
    am_core::jobs::schedulers::release_all(&state.core).await;
    am_core::servers::leave(&state.core).await;
    sandboxes.shutdown().await;
    // An embedded store is closed : its threads stop, its WAL is folded into its file.
    state.core.logs.close().await;
    state.core.meta.database().close().await;
    tracing::info!("Server stopped");
    if !restarting {
        listeners.clear();
    }
    Ok(Stopped { restart: restarting, listeners })
}

/// Opens the store of API Maker's own data (`dataStore`, else `mongo_db_connection`) and starts listening to the
/// cache events of the other processes.
///
/// The cache of the store stays off until the events are heard : a process which can not hear what the others
/// write reads from the store every time.
async fn connect_meta(settings: &Settings) -> Result<Arc<MetaStore>, Box<dyn std::error::Error>> {
    let store = am_core::data_store::open_main(settings)
        .await
        .map_err(|error| format!("the store of API Maker's data : {error}"))?;
    let meta = Arc::new(MetaStore::new(store));
    meta.ping().await.map_err(|error| format!("unable to reach the main database: {error}"))?;
    match meta.database().kind() {
        am_internal_db::Kind::Embedded => tracing::info!(
            file = %meta.database().file().map(|file| file.display().to_string()).unwrap_or_default(),
            "✅ Embedded store (SQLite) opened for API Maker's data."
        ),
        am_internal_db::Kind::MongoDb => tracing::info!("✅ MongoDB connected of type main database."),
        am_internal_db::Kind::Remote => {
            tracing::info!("✅ The store of API Maker's data is reached through its server.");
        }
    }

    meta.cache().set_enabled(false);
    let nodes = &settings.am.redis_internal.nodes;
    let node = nodes.first().ok_or("'redisInternal' has no nodes")?;
    if nodes.len() > 1 {
        tracing::info!(
            "cache events are subscribed on the first of the {} Redis nodes ({}:{})",
            nodes.len(),
            node.host,
            node.port
        );
    }
    let redis = events::client(&node.host, node.port, &node.pass)?;
    tokio::spawn(events::listen(redis, Arc::clone(meta.cache()), settings.identity.unique_process_id.clone()));
    Ok(meta)
}

/// How long a process which stops waits for the work behind the answers it gave.
const BEHIND_PATIENCE: std::time::Duration = std::time::Duration::from_secs(10);
