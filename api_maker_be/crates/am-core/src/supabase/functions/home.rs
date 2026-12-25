//! Where the functions of a project run : in a sandbox of Deno of the project's account ([`am_sandbox::house`]), or as
//! processes of this machine. The account says it in its Sandbox Settings ([`crate::sandbox_functions`]), and
//! `[edge_runtime] run_in` of `config.toml` over it.
//!
//! When nothing is said the functions run in a sandbox where there can be one. Where there is none (no Docker, an image
//! which can not be built) they run as processes, the log and the page Edge Functions say why, and a sandbox is tried
//! again a few minutes later : a function which runs moves there once it is ready. An account which says `sandbox` has its
//! functions there and nowhere else.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, OnceLock, Weak};
use std::time::{Duration, Instant};

use am_sandbox::house::House;
use bson::{Document, doc};
use parking_lot::Mutex;
use serde_json::{Value, json};

use crate::app::{App, collection};
use crate::sandbox_functions::{self, RunIn, Settings};
use crate::supabase::Context;

/// How long the account of the project is waited for as the engine starts.
const ACCOUNT_WITHIN: Duration = Duration::from_secs(20);
/// How long a sandbox is waited for by who calls a function : its image may have to be downloaded and built first.
const SANDBOX_WITHIN: Duration = Duration::from_secs(180);
/// When a sandbox is tried again, after there was none.
const AGAIN: Duration = Duration::from_secs(5 * 60);

/// What a function is started in.
#[derive(Debug, Clone)]
pub enum Home {
    /// A process of this machine.
    Machine,
    /// The sandbox of the functions.
    Sandbox(House),
}

/// What the account of a project says of its functions now.
#[derive(Debug, Clone)]
pub struct Said {
    /// The server and the account, when there is one.
    of: Option<(Arc<App>, Arc<Document>)>,
    /// The settings.
    pub settings: Settings,
}

/// Why there is no sandbox, and when it is tried again.
#[derive(Debug, Clone)]
struct Without {
    why: String,
    until: Instant,
}

/// Where the functions of a project run.
#[derive(Default)]
pub struct Homes {
    /// The server : its sandboxes, the accounts. A context without one (a command which starts no server) has processes.
    app: OnceLock<Weak<App>>,
    /// The sandbox of the functions, as it was last asked for.
    ready: Mutex<Option<House>>,
    without: Mutex<Option<Without>>,
    /// One is being looked for in the background.
    looking: AtomicBool,
}

impl std::fmt::Debug for Homes {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Homes").field("ready", &self.ready).finish_non_exhaustive()
    }
}

impl Homes {
    /// The server the project is of.
    pub fn attach(&self, app: &Arc<App>) {
        let _ = self.app.set(Arc::downgrade(app));
    }

    /// The port the server of the project listens on : the one of the project, but for an engine in the process of an app,
    /// which took one itself. `None` where no server is (a command).
    pub fn port(&self) -> Option<u16> {
        self.app.get().and_then(Weak::upgrade).map(|app| app.settings.am.port).filter(|port| *port > 0)
    }

    /// What the account of the project says of its functions now.
    pub async fn said(&self, context: &Context) -> Said {
        let Some(app) = self.app.get().and_then(Weak::upgrade) else {
            return Said { of: None, settings: Settings { run_in: RunIn::Process, ..Settings::default() } };
        };
        let user = match context.wait_for_account(ACCOUNT_WITHIN).await {
            Some(id) => app.find_one(collection::USERS, doc! { "_id": id }).await.ok().flatten(),
            None => None,
        };
        let settings = Settings::of_project(user.as_deref(), context);
        Said { of: user.map(|user| (app, user)), settings }
    }

    /// Where a function is started now. The sandbox is made when there is none.
    ///
    /// # Errors
    ///
    /// Why there is no sandbox, for functions which run in one and nowhere else.
    pub async fn now(self: &Arc<Self>, context: &Context, said: &Said) -> Result<Home, String> {
        let is_sure = match said.settings.run_in {
            RunIn::Process => {
                self.close(said);
                return Ok(Home::Machine);
            }
            RunIn::Sandbox => true,
            RunIn::Automatic => false,
        };
        if !is_sure && self.is_without() {
            return Ok(Home::Machine);
        }
        let asked = self.asks(context, said);
        let found = match asked {
            // The task goes on when it takes longer than who calls the function waits : an image is built.
            Some(asked) => match tokio::time::timeout(SANDBOX_WITHIN, asked).await {
                Ok(Ok(found)) => found,
                Ok(Err(error)) => Err(error.to_string()),
                Err(_) => Err("it is still being made".to_owned()),
            },
            None => Err("the account of the project is not there".to_owned()),
        };
        match found {
            Ok(house) => Ok(Home::Sandbox(house)),
            Err(why) if is_sure => Err(format!("the sandbox of the Edge Functions is not there : {why}")),
            Err(_) => Ok(Home::Machine),
        }
    }

    /// Whether a function which runs (`house` : its sandbox) belongs elsewhere now, and that place is there for it. One
    /// which is not there yet is made in the background : the function goes on where it is meanwhile.
    pub fn is_elsewhere(self: &Arc<Self>, context: &Context, said: &Said, house: Option<&House>) -> bool {
        let wants_sandbox = said.settings.run_in != RunIn::Process;
        // A sandbox which may take what the account says now.
        let is_the_one = |house: &House| !house.is_over() && house.limits() == said.settings.limits;
        match house {
            Some(house) if wants_sandbox && is_the_one(house) => return false,
            None if !wants_sandbox => return false,
            _ if !wants_sandbox => return true,
            _ => {}
        }
        if self.ready.lock().as_ref().is_some_and(is_the_one) {
            return true;
        }
        if !self.is_without() && !self.looking.swap(true, Ordering::AcqRel) {
            let asked = self.asks(context, said);
            let me = Arc::clone(self);
            tokio::spawn(async move {
                if let Some(asked) = asked {
                    let _ = asked.await;
                }
                me.looking.store(false, Ordering::Release);
            });
        }
        false
    }

    /// Whether there was no sandbox a moment ago.
    fn is_without(&self) -> bool {
        self.without.lock().as_ref().is_some_and(|without| without.until > Instant::now())
    }

    /// Asks for the sandbox of the functions, in a task of its own.
    fn asks(
        self: &Arc<Self>,
        context: &Context,
        said: &Said,
    ) -> Option<tokio::task::JoinHandle<Result<House, String>>> {
        let (app, user) = said.of.clone()?;
        let account = sandbox_functions::account(&app, &user)?;
        let ports = ports(context, &app);
        let me = Arc::clone(self);
        Some(tokio::spawn(async move {
            match app.sandboxes.house(&account).await {
                Ok(house) => {
                    for port in ports {
                        house.forward(port);
                    }
                    *me.ready.lock() = Some(house.clone());
                    if me.without.lock().take().is_some() {
                        tracing::info!(sandbox = %house.name(), "functions : they have a sandbox now");
                    }
                    Ok(house)
                }
                Err(error) => {
                    let why = error.to_string();
                    let before = me.without.lock().replace(Without { why: why.clone(), until: Instant::now() + AGAIN });
                    if before.is_none_or(|before| before.why != why) {
                        tracing::warn!(
                            "functions : there is no sandbox for them : {why}. (Where [Sandbox Settings > Edge Functions] says « automatic » they run as processes of this machine meanwhile, and a sandbox is tried again every {} minutes.)",
                            AGAIN.as_secs() / 60
                        );
                    }
                    Err(why)
                }
            }
        }))
    }

    /// The functions run as processes of this machine : their sandbox is not kept for them, and goes once the last one left.
    fn close(&self, said: &Said) {
        let Some(house) = self.ready.lock().take() else { return };
        let Some((app, user)) = said.of.clone() else { return };
        if let Some(account) = sandbox_functions::account(&app, &user) {
            tokio::spawn(async move { app.sandboxes.close(&account, &house).await });
        }
    }

    /// A sandbox does not answer any more : the next function which is started gets another one.
    pub async fn leave(&self, said: &Said, house: &House) {
        if let Some((app, user)) = &said.of
            && let Some(account) = sandbox_functions::account(app, user)
        {
            app.sandboxes.leave(&account, house).await;
        }
        self.ready.lock().take_if(|ready| ready.name() == house.name());
    }

    /// What the panel shows : what the account says, whether the functions run in a sandbox now, why not.
    pub async fn describe(&self, context: &Context) -> Value {
        let said = self.said(context).await;
        let ready = self
            .ready
            .lock()
            .as_ref()
            .filter(|ready| !ready.is_over())
            .map(|ready| json!({ "name": ready.name(), "image": ready.image() }));
        let without = self.without.lock().as_ref().map(|without| without.why.clone());
        let wants_sandbox = said.settings.run_in != RunIn::Process;
        let is_sandbox = wants_sandbox && (without.is_none() || said.settings.run_in == RunIn::Sandbox);
        let environment = said.of.as_ref().and_then(|(app, user)| sandbox_functions::environment(app, user));
        json!({
            "runIn": said.settings.run_in.name(),
            // Whether `config.toml` says it, over the account.
            "fromConfig": sandbox_functions::said_by_project(context).is_some(),
            "in": if is_sandbox { RunIn::Sandbox.name() } else { RunIn::Process.name() },
            "sandbox": ready,
            "version": environment.filter(|_| is_sandbox).map(|environment| environment.version().to_owned()),
            "why": without.filter(|_| wants_sandbox),
        })
    }
}

/// What the functions of a project can run in on this machine, as `doctor` says it : what, whether that is fine, what to do.
/// (No server is asked : what the account of the project says of its functions is not known here.)
pub async fn checked(context: &Context, functions: usize) -> (String, bool, &'static str) {
    let run_in = sandbox_functions::said_by_project(context);
    let has_docker = run_in != Some(RunIn::Process) && am_sandbox::docker::Docker::local().is_there().await;
    if has_docker {
        let said = format!("Docker runs the sandbox of the {functions} Edge Functions (Deno)");
        return (said, true, "");
    }
    if run_in == Some(RunIn::Sandbox) {
        return (
            format!("the {functions} Edge Functions run in a sandbox of Docker, which does not answer"),
            false,
            "start Docker, or set run_in = \"automatic\" below [edge_runtime] of config.toml",
        );
    }
    let deno = super::deno::find(&context.folder).await;
    let (said, fine) = match &deno {
        Ok(deno) => match deno.program() {
            Some(program) => (program.display().to_string(), true),
            None => ("downloaded when the engine starts, once for this machine".to_owned(), true),
        },
        Err(why) => (why.clone(), false),
    };
    (
        format!("Deno runs the {functions} Edge Functions as processes of this machine : {said}"),
        fine,
        "set AM_DENO_PATH to the program of a Deno 2 (https://deno.com), or unset it",
    )
}

/// The names a machine has for itself, as an address of one of its services says them.
fn is_itself(host: &str) -> bool {
    matches!(host.trim_matches(['[', ']']), "127.0.0.1" | "localhost" | "::1" | "0.0.0.0")
}

/// `localhost:6379`, wherever it stands in a text (`redis://localhost:6379`, `Server=127.0.0.1:1433`).
static AT_ITSELF: LazyLock<regex::Regex> = LazyLock::new(|| {
    #[expect(clippy::expect_used, reason = "a pattern which is written here")]
    regex::Regex::new(r"(?:^|[^A-Za-z0-9.\-])(?:127\.0\.0\.1|localhost|\[::1\]|0\.0\.0\.0):([0-9]{1,5})\b")
        .expect("a pattern")
});

/// The ports of the services an address says without a port.
fn port_of(scheme: &str) -> Option<u16> {
    Some(match scheme {
        "http" | "ws" => 80,
        "https" | "wss" => 443,
        "postgres" | "postgresql" => 5432,
        "redis" | "rediss" => 6379,
        "mysql" | "mariadb" => 3306,
        "mongodb" => 27017,
        "amqp" => 5672,
        "amqps" => 5671,
        "smtp" => 25,
        "smtps" => 465,
        "nats" => 4222,
        "sqlserver" => 1433,
        _ => return None,
    })
}

/// The ports of this machine what the functions are given names : `http://localhost:11434` in a secret, the database at
/// `127.0.0.1`, `REDIS_HOST=localhost` with `REDIS_PORT=6379`.
fn named_ports(values: &[(&str, &str)]) -> BTreeSet<u16> {
    let mut ports = BTreeSet::new();
    for (name, value) in values {
        if value.len() > 10_000 {
            continue;
        }
        ports.extend(AT_ITSELF.captures_iter(value).filter_map(|found| found.get(1)?.as_str().parse::<u16>().ok()));
        if let Some((scheme, rest)) = value.split_once("://") {
            let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
            let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
            if is_itself(host) {
                ports.extend(port_of(&scheme.to_ascii_lowercase()));
            }
        }
        if is_itself(value)
            && let Some(of) = name.strip_suffix("HOST").or_else(|| name.strip_suffix("HOSTNAME"))
        {
            let port = format!("{of}PORT");
            let named = values.iter().filter(|(name, _)| *name == port);
            ports.extend(named.filter_map(|(_, port)| port.trim().parse::<u16>().ok()));
        }
    }
    ports.remove(&0);
    ports
}

/// The ports of this machine the functions reach from their sandbox at the same address : the engine's (`SUPABASE_URL` is
/// `http://127.0.0.1:<port>`), and the ones their environment names ([`named_ports`]).
pub(super) fn ports(context: &Context, app: &App) -> BTreeSet<u16> {
    let secrets = context.secrets();
    let of_engine = super::worker::of_network();
    let mut values: Vec<(&str, &str)> =
        secrets.iter().map(|secret| (secret.name.as_str(), secret.value.as_str())).collect();
    values.extend(of_engine.iter().map(|(name, value)| (*name, value.as_str())));
    let mut ports = named_ports(&values);
    ports.insert(context.project.port);
    ports.insert(app.settings.am.port);
    ports
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Functioning, Way};
    use super::*;

    /// A server whose sandboxes can not be made : functions run as processes, said why, and move into a sandbox once there
    /// is one. An account which says that they run in a sandbox has them nowhere else.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn functions_run_as_processes_where_there_is_no_sandbox_and_move_once_there_is_one() {
        if !Way::Sandbox.is_there().await {
            return;
        }
        let counts = "let asked = 0\nDeno.serve(() => new Response(String(++asked)))\n";
        let project = Functioning::new(Way::Sandbox, "", &[("counts/index.ts", counts)]).await;
        let server = project.server.as_ref().expect("a server");
        // The folder its sandboxes work in is a file.
        let folder = std::env::temp_dir().join("api-maker").join(format!("sandboxes-{}", server.port));
        let aside = folder.with_extension("aside");
        std::fs::rename(&folder, &aside).expect("moved");
        std::fs::write(&folder, "in the way").expect("written");

        // Nowhere else : the function does not start.
        assert_eq!(project.ask("counts").await.0, 503);
        let (_, why) = project.context.functions.state("counts");
        assert!(
            why.as_ref().is_some_and(|why| why.starts_with("the sandbox of the Edge Functions is not there")),
            "{why:?}"
        );
        // Where there can be one : a process meanwhile.
        server.says(doc! { "runIn": "automatic" }).await;
        assert_eq!(project.ask("counts").await, (200, "1".to_owned()));
        let homes = &project.context.functions.homes;
        let shown = homes.describe(&project.context).await;
        assert_eq!((&shown["runIn"], &shown["in"]), (&json!("automatic"), &json!("process")), "{shown}");
        assert!(shown["why"].as_str().is_some_and(|why| !why.is_empty()), "{shown}");
        assert_eq!(project.ask("counts").await, (200, "2".to_owned()), "no sandbox is tried at each call");

        // There is one now, and it is time to try again : the process answers until the sandbox is ready.
        std::fs::remove_file(&folder).expect("removed");
        std::fs::rename(&aside, &folder).expect("moved back");
        if let Some(without) = homes.without.lock().as_mut() {
            without.until = Instant::now();
        }
        let mut asked = 2;
        loop {
            let (status, said) = project.ask("counts").await;
            assert_eq!(status, 200);
            if said == "1" {
                break;
            }
            asked += 1;
            assert_eq!(said, asked.to_string(), "one process answers");
            assert!(asked < 2000, "it did not move");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let shown = homes.describe(&project.context).await;
        assert_eq!((&shown["in"], &shown["why"]), (&json!("sandbox"), &Value::Null), "{shown}");
        assert_eq!(server.sandboxes().await.len(), 1);
        // The project says it over its account.
        server.says(doc! { "runIn": "process" }).await;
        assert_eq!(project.ask("counts").await, (200, "1".to_owned()), "a process again");
        assert_eq!(homes.describe(&project.context).await["in"], "process");
        project.end().await;
    }

    #[test]
    fn the_services_of_this_machine_a_secret_names_are_found() {
        let of = |values: &[(&str, &str)]| {
            let found: Vec<u16> = named_ports(values).into_iter().collect();
            found
        };
        assert_eq!(of(&[("SUPABASE_DB_URL", "postgresql://postgres:postgres@127.0.0.1:54322/postgres")]), [54322]);
        assert_eq!(of(&[("OLLAMA", "http://localhost:11434"), ("CACHE", "redis://[::1]:6390/0")]), [6390, 11434]);
        assert_eq!(of(&[("DB", "postgres://a:b@localhost/x"), ("QUEUE", "amqp://127.0.0.1")]), [5432, 5672]);
        assert_eq!(
            of(&[("MSSQL", "Server=127.0.0.1:1433;User=sa"), ("LIST", "10.0.0.1:1,localhost:9092")]),
            [1433, 9092]
        );
        assert_eq!(of(&[("SMTP_HOST", "localhost"), ("SMTP_PORT", "1025"), ("HTTP_PORT", "8000")]), [1025]);
        // What is elsewhere is reached there ; a name which only ends like one is another machine.
        for elsewhere in [
            "https://api.stripe.com",
            "postgres://db.example.com:5432/x",
            "http://notlocalhost:9/",
            "a.localhost:80",
            "sk_test_127.0.0.1",
            "localhost",
        ] {
            assert!(of(&[("KEY", elsewhere)]).is_empty(), "{elsewhere}");
        }
        assert!(of(&[("A", "localhost:0"), ("B", "localhost:99999")]).is_empty());
    }
}
