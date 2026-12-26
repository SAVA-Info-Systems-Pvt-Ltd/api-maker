//! Where the sandboxes of the accounts run : what makes their images ready, starts them and removes them.
//!
//! The backend uses the engine of Docker ([`crate::docker::DockerHost`]). [`LocalHost`] runs every sandbox as an agent
//! on a thread of this process, with the runners of this machine : the pools of sandboxes are tested with it without
//! Docker, and it serves a machine where the runtimes are installed and Docker is not.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use futures_util::future::BoxFuture;

use crate::environment::Environment;
use crate::{Error, Runtimes};

/// How a sandbox is started.
#[derive(Debug, Clone)]
pub struct Start {
    /// The name of the sandbox (of its container).
    pub name: String,
    /// The image.
    pub image: String,
    /// Folders of this machine the sandbox sees : `this machine:container`.
    pub binds: Vec<String>,
    /// Variables of the environment of the sandbox.
    pub env: Vec<String>,
    /// The port of this machine the sandbox answers on. One the host chooses when absent.
    pub port: Option<u16>,
    /// How long the sandbox may take until it answers.
    pub patience: Duration,
    /// What a connection to the sandbox has to carry : only who started it can open runners in it.
    pub token: String,
    /// The most it may take of the machine, for a host which can hold it to that (a container).
    pub limits: crate::house::Limits,
}

/// A sandbox which started : what removes it, and the port of this machine it answers on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Started {
    /// What the host removes it by.
    pub id: String,
    /// The port of this machine its agent answers on.
    pub port: u16,
    /// The address the sandbox has of its own, when this machine reaches its agent there : a connection to it does
    /// not pass through what publishes the port of a container on this machine (a proxy : a process of its own
    /// between the two ends of every frame). `None` : the published port is the way.
    pub address: Option<std::net::IpAddr>,
    /// The Unix socket of this machine its agent answers at, when the sandbox was given a folder of this machine for
    /// it and its agent answered there : a connection to it passes through no network at all. `None` : the address,
    /// or the port, is the way.
    pub socket: Option<PathBuf>,
}

/// Takes what the builds of images say, for whoever wants to show them (the admin panel shows the state of the image
/// of each environment and its log).
pub trait Builds: Send + Sync + std::fmt::Debug {
    /// The image of an environment of an account is being built.
    fn started(&self, account: &str, environment: &Environment, image: &str);
    /// The build ended : `failed` says why when it did not work, `log` is what the build printed (its end).
    fn finished(&self, account: &str, environment: &Environment, image: &str, failed: Option<&str>, log: &str);

    /// The image of an environment of an account was on the machine already (another account has the same
    /// environment, or it was built before) : nothing was built. What a build said before is kept.
    fn present(&self, account: &str, environment: &Environment, image: &str) {
        let _ = (account, environment, image);
    }
}

/// Where the sandboxes run.
pub trait Host: Send + Sync + std::fmt::Debug {
    /// The image of an environment, built when it is not there yet, for `account` (who is told of the build). Gives
    /// its name.
    fn image<'a>(&'a self, environment: &'a Environment, account: &'a str) -> BoxFuture<'a, Result<String, Error>>;

    /// The name the image of an environment has, without building it.
    fn image_name<'a>(&'a self, environment: &'a Environment) -> BoxFuture<'a, Result<String, Error>>;

    /// Starts a sandbox and waits until it answers.
    fn start<'a>(&'a self, start: &'a Start) -> BoxFuture<'a, Result<Started, Error>>;

    /// Removes a sandbox, running or not. A sandbox which is not there is no error.
    fn remove<'a>(&'a self, id: &'a str) -> BoxFuture<'a, ()>;

    /// The names of the sandboxes, running or not, whose names start with `prefix`.
    fn names<'a>(&'a self, prefix: &'a str) -> BoxFuture<'a, Vec<String>>;

    /// Removes the images of sandboxes which are not in `kept`, as far as no sandbox uses them. Gives the ones
    /// removed.
    fn keep_images<'a>(&'a self, kept: &'a [String]) -> BoxFuture<'a, Vec<String>>;

    /// Removes a volume of sandboxes ([`crate::house::Plan::volume`]) : `false` when there is none of that name, or a
    /// sandbox uses it. A host without volumes has none.
    fn remove_volume<'a>(&'a self, name: &'a str) -> BoxFuture<'a, bool> {
        let _ = name;
        Box::pin(async { false })
    }

    /// The library of the core of API Maker the image of an environment is built with, when the host has one for its
    /// runtime : the Dockerfile of that image has the steps of it ([`Environment::dockerfile_with`]). `None` for a
    /// host which builds its images without one.
    fn core_kind<'a>(&'a self, environment: &'a Environment) -> BoxFuture<'a, Option<crate::agent::CoreKind>> {
        let _ = environment;
        Box::pin(async { None })
    }

    /// Whether the sandboxes of this host see the files of this machine where they are : their runners are processes
    /// of this machine ([`LocalHost`]). A host whose sandboxes see only the folders they are given ([`Start::binds`],
    /// where each is bound : a container) says no, and so does a host which can not tell.
    fn sees_this_machine(&self) -> bool {
        false
    }

    /// Whether the sandboxes of this host get a folder of this machine for their sockets (the one of their agent). A
    /// host which can not tell says no.
    fn gives_sockets(&self) -> bool {
        false
    }

    /// What a sandbox printed last, to say why it did not start.
    fn logs<'a>(&'a self, id: &'a str) -> BoxFuture<'a, String> {
        let _ = id;
        Box::pin(async { String::new() })
    }
}

/// Sandboxes which are agents of this process, with the runners of this machine.
///
/// Each sandbox works in a folder of its own below the home of the host ([`LocalHost::folder_of`] :
/// `work/<the name of the sandbox>`), as a container works in its own `/opt/am/work` : nothing is written in the
/// folder this process works in. What the folder of a container has of the machine, the folder of a sandbox has as
/// links : the folders bound below `/opt/am/work` ([`Start::binds`] : `uploads`), and the packages installed in the
/// folder this process works in (`node_modules`). A folder goes with its sandbox ([`Host::remove`]), and so do the
/// folders an earlier process left : [`Host::names`] lists them as sandboxes which do not run.
#[derive(Debug)]
pub struct LocalHost {
    runtimes: Runtimes,
    home: PathBuf,
    /// The folder whose packages the code of the sandboxes finds : the one this process works in.
    packages: Option<PathBuf>,
    /// Whether each agent listens on a Unix socket beside its port ([`LocalHost::without_sockets`] says no).
    sockets: bool,
    /// The running agents, by the names of their sandboxes : what stops each.
    running: parking_lot::Mutex<HashMap<String, am_agent::Stopper>>,
    /// The environments whose images were asked for, by their names.
    images: parking_lot::Mutex<HashMap<String, usize>>,
}

/// The folder of the folders the sandboxes of a [`LocalHost`] work in, below its home.
const WORK_FOLDERS: &str = "work";
/// How long a sandbox of a [`LocalHost`] which is removed waits for its runners to be gone, at most, before its
/// folder goes. (They are killed within a moment.)
const RUNNERS_GONE: Duration = Duration::from_secs(5);
/// How many times the folder of a removed sandbox is tried to be taken away, a tenth of a second apart : something
/// which outlived its runners may still write in it.
const REMOVALS: usize = 20;

impl LocalHost {
    /// A host whose runners are written below `home`, as are the folders its sandboxes work in. The code of the
    /// sandboxes finds the packages of the folder this process works in.
    ///
    /// # Errors
    ///
    /// When the files of the runners can not be written.
    pub fn new(runtimes: Runtimes, home: PathBuf) -> std::io::Result<Self> {
        runtimes.install(&home)?;
        Ok(Self {
            runtimes,
            home,
            packages: std::env::current_dir().ok(),
            sockets: true,
            running: parking_lot::Mutex::default(),
            images: parking_lot::Mutex::default(),
        })
    }

    /// The folder a sandbox of this host works in, by the name of the sandbox. `None` for a name which can be the
    /// name of none : one a container could not have either (letters, digits, `_`, `.` and `-`, a letter or a digit
    /// first).
    #[must_use]
    pub fn folder_of(&self, sandbox: &str) -> Option<PathBuf> {
        is_name(sandbox).then(|| self.home.join(WORK_FOLDERS).join(sandbox))
    }

    /// The host whose sandboxes are reached by their ports alone. (Each has a Unix socket of its own beside its port
    /// otherwise, below the folder of the runners : this process and its agents share every folder.)
    #[must_use]
    pub fn without_sockets(mut self) -> Self {
        self.sockets = false;
        self
    }

    /// How many times the image of each environment was asked for, by its name : the images a test made.
    #[must_use]
    pub fn images_asked(&self) -> HashMap<String, usize> {
        self.images.lock().clone()
    }

    /// The names of the sandboxes which run.
    #[must_use]
    pub fn running(&self) -> Vec<String> {
        let mut names: Vec<String> = self.running.lock().keys().cloned().collect();
        names.sort_unstable();
        names
    }
}

impl Host for LocalHost {
    /// Its runners are processes of this machine : a file of the folder of the uploads is where the server wrote it,
    /// and also below the folder of the sandbox, through its link.
    fn sees_this_machine(&self) -> bool {
        true
    }

    fn image<'a>(&'a self, environment: &'a Environment, _account: &'a str) -> BoxFuture<'a, Result<String, Error>> {
        Box::pin(async move {
            if self.runtimes.get(environment.runtime.name()).is_none() {
                return Err(Error::Language(environment.runtime.name().to_owned()));
            }
            let name = local_image(environment);
            *self.images.lock().entry(name.clone()).or_default() += 1;
            Ok(name)
        })
    }

    fn image_name<'a>(&'a self, environment: &'a Environment) -> BoxFuture<'a, Result<String, Error>> {
        Box::pin(async move { Ok(local_image(environment)) })
    }

    fn start<'a>(&'a self, start: &'a Start) -> BoxFuture<'a, Result<Started, Error>> {
        Box::pin(async move {
            let work = self
                .folder_of(&start.name)
                .ok_or_else(|| Error::Sandbox(format!("'{}' can not be the name of a sandbox", start.name)))?;
            // A socket of its own, when its path is short enough to be one : the frames of its runners then pass
            // through no network, as with a container of the same machine.
            let socket = self.home.join(format!("{}.s", crate::docker::folder_name(&start.name)));
            let socket =
                (self.sockets && cfg!(unix) && socket.as_os_str().len() <= crate::docker::MOST_OF_A_SOCKET_PATH)
                    .then_some(socket);
            // What its runners write is in its folder, and goes with it : a runner which is ended takes nothing away itself.
            let mut env = of_runners(&start.env);
            env.push(("AM_RUNNER_TEMP_IN".to_owned(), work.display().to_string()));
            let options = am_agent::Options {
                address: std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, start.port.unwrap_or(0))),
                socket,
                home: self.home.clone(),
                work: Some(work.clone()),
                token: Some(start.token.clone()),
                wait_for_first: start.patience.max(Duration::from_secs(30)),
                linger: Duration::from_secs(2),
                // No container holds its runners : only what each may take is watched, not what they take together.
                runner_memory: said_mb(&start.env, am_agent::RUNNER_MEMORY_VARIABLE),
                in_container: false,
                env,
            };
            let agent = am_agent::Agent::bind(options).map_err(|error| match (error.kind(), start.port) {
                (std::io::ErrorKind::AddrInUse, Some(port)) => Error::PortTaken(port),
                _ => Error::Sandbox(format!("no agent : {error}")),
            })?;
            let port = agent.local_addr().map_err(|error| Error::Sandbox(error.to_string()))?.port();
            // (The agent says whether it listens there : a socket it could not make is none.)
            #[cfg(unix)]
            let socket = agent.socket().map(std::path::Path::to_path_buf);
            #[cfg(not(unix))]
            let socket = None;
            // The sandbox is one of the running ones before its folder is made : one which is removed meanwhile has
            // its agent stopped before its folder goes. (An agent starts a runner whose folder is not there in the
            // folder of this process.)
            let stopper = agent.stopper();
            self.running.lock().insert(start.name.clone(), stopper.clone());
            let (binds, packages) = (start.binds.clone(), self.packages.clone());
            let made = tokio::task::spawn_blocking(move || make_folder(&work, &binds, packages.as_deref()))
                .await
                .unwrap_or_else(|error| Err(std::io::Error::other(error)));
            if let Err(error) = made {
                self.running.lock().remove(&start.name);
                stopper.stop();
                return Err(Error::Sandbox(format!("no folder for a sandbox : {error}")));
            }
            let name = start.name.clone();
            std::thread::Builder::new()
                .name("am-local-sandbox".to_owned())
                .spawn(move || agent.serve())
                .map_err(|error| Error::Sandbox(format!("no thread for a sandbox : {error}")))?;
            Ok(Started { id: name, port, address: None, socket })
        })
    }

    fn remove<'a>(&'a self, id: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            let stopper = self.running.lock().remove(id);
            if let Some(stopper) = stopper {
                stopper.stop();
                // Its folder goes once its runners are gone : a runner which was starting meanwhile still finds it, and
                // does not work in the folder of this process.
                let deadline = tokio::time::Instant::now() + RUNNERS_GONE;
                while !stopper.serves_none() && tokio::time::Instant::now() < deadline {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            }
            // Its folder goes with it : found by its name, also the folder of a sandbox an earlier process left.
            if let Some(folder) = self.folder_of(id) {
                let _ = tokio::task::spawn_blocking(move || remove_folder(&folder)).await;
            }
        })
    }

    fn names<'a>(&'a self, prefix: &'a str) -> BoxFuture<'a, Vec<String>> {
        Box::pin(async move {
            let mut names = self.running();
            // The folder of a sandbox which does not run is what an earlier process left of one of its sandboxes.
            if let Ok(folders) = std::fs::read_dir(self.home.join(WORK_FOLDERS)) {
                let found = folders.flatten().filter_map(|folder| folder.file_name().into_string().ok());
                names.extend(found.filter(|name| is_name(name)));
            }
            names.retain(|name| name.starts_with(prefix));
            names.sort_unstable();
            names.dedup();
            names
        })
    }

    fn keep_images<'a>(&'a self, kept: &'a [String]) -> BoxFuture<'a, Vec<String>> {
        Box::pin(async move {
            let mut images = self.images.lock();
            let removed: Vec<String> = images.keys().filter(|image| !kept.contains(image)).cloned().collect();
            images.retain(|image, _| kept.contains(image));
            removed
        })
    }
}

/// No sandboxes at all : the host of a backend which is the agent of a sandbox itself ([`crate::Sandboxes::inside`]).
/// Its code runs in its own runner, and nothing is ever started.
#[derive(Debug, Clone, Copy, Default)]
pub struct Nowhere;

impl Nowhere {
    fn refused() -> Error {
        Error::Sandbox("the agent of a sandbox starts no sandboxes".to_owned())
    }
}

impl Host for Nowhere {
    fn image<'a>(&'a self, _environment: &'a Environment, _account: &'a str) -> BoxFuture<'a, Result<String, Error>> {
        Box::pin(async { Err(Self::refused()) })
    }

    fn image_name<'a>(&'a self, _environment: &'a Environment) -> BoxFuture<'a, Result<String, Error>> {
        Box::pin(async { Err(Self::refused()) })
    }

    fn start<'a>(&'a self, _start: &'a Start) -> BoxFuture<'a, Result<Started, Error>> {
        Box::pin(async { Err(Self::refused()) })
    }

    fn remove<'a>(&'a self, _id: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async {})
    }

    fn names<'a>(&'a self, _prefix: &'a str) -> BoxFuture<'a, Vec<String>> {
        Box::pin(async { Vec::new() })
    }

    fn keep_images<'a>(&'a self, _kept: &'a [String]) -> BoxFuture<'a, Vec<String>> {
        Box::pin(async { Vec::new() })
    }
}

/// The variables of a sandbox as the runners of this machine get them : without the one which says that they are in a
/// container, where the address of this machine is another one.
fn of_runners(env: &[String]) -> Vec<(String, String)> {
    env.iter()
        .filter_map(|one| one.split_once('='))
        .filter(|(name, _)| *name != "IS_INSIDE_SANDBOX")
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect()
}

/// A number of MB a variable of a sandbox says (`AM_RUNNER_MEMORY_MB=256`), in bytes.
fn said_mb(env: &[String], name: &str) -> Option<u64> {
    let said = env.iter().find_map(|one| one.strip_prefix(name)?.strip_prefix('='))?;
    said.parse::<u64>().ok().filter(|mb| *mb > 0).map(|mb| mb.saturating_mul(1024 * 1024))
}

/// The name of the image of an environment on a [`LocalHost`] : there is no image, only the name.
fn local_image(environment: &Environment) -> String {
    environment.image_name("local", &crate::agent::Program::Image("local".to_owned()))
}

/// Whether a text can be the name of a sandbox of a [`LocalHost`], and so the name of its folder : a name a
/// container could have too.
fn is_name(name: &str) -> bool {
    name.len() <= 255
        && name.chars().next().is_some_and(|first| first.is_ascii_alphanumeric())
        && name.chars().all(|letter| letter.is_ascii_alphanumeric() || "_.-".contains(letter))
}

/// Makes the folder a sandbox of a [`LocalHost`] works in, anew. It has links to the folders bound below the folder
/// the runners of a container work in, and to the packages installed in `packages`, where the runners of Node.js and
/// Bun look for them in the folder they work in : `node_modules`. A link which can not be made is left out : the
/// sandbox goes without what it leads to.
fn make_folder(folder: &Path, binds: &[String], packages: Option<&Path>) -> std::io::Result<()> {
    // What an earlier sandbox of the same name left goes first.
    match std::fs::remove_dir_all(folder) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    std::fs::create_dir_all(folder)?;
    let mut links: Vec<(PathBuf, PathBuf)> = binds.iter().filter_map(|bind| bound_below_work(bind)).collect();
    if let Some(packages) = packages
        && packages.join("node_modules").is_dir()
    {
        links.push((packages.join("node_modules"), PathBuf::from("node_modules")));
    }
    for (to, inside) in links {
        let at = folder.join(inside);
        let linked = at.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| link(&to, &at));
        if let Err(error) = linked {
            tracing::debug!(link = %at.display(), to = %to.display(), %error, "a sandbox of this machine goes without a folder it shares with the server");
        }
    }
    Ok(())
}

/// A folder of this machine a sandbox is given ([`Start::binds`] : `this machine:the sandbox`, and how it is bound
/// after one more `:`) : where it is on this machine, and where it is in the sandbox, without a `/` at its end.
/// `None` for what names no folder of the sandbox : the place in the sandbox starts with `/`, and is no root.
#[must_use]
pub fn bound(bind: &str) -> Option<(PathBuf, String)> {
    // A folder of this machine may hold a `:` itself (`C:\…` on Windows) : the place in the sandbox, which starts with
    // `/`, follows the last `:/`.
    let at = bind.rfind(":/")?;
    let (outside, inside) = (&bind[..at], &bind[at + 1..]);
    let inside = inside.split(':').next().unwrap_or_default().trim_end_matches('/');
    (!outside.is_empty() && !inside.is_empty()).then(|| (PathBuf::from(outside), inside.to_owned()))
}

/// The part of a folder of this machine which is an account's own ([`crate::Config::own_binds`]), bound where the folder is :
/// `/srv/uploads:/opt/am/work/uploads` is `/srv/uploads/a1:/opt/am/work/uploads` for the account `a1`. `None` for an id
/// which is no name of a folder : it could lead to the part of another account, or out of the folder.
#[must_use]
pub fn own_bind(bind: &str, account: &str) -> Option<String> {
    let at = bind.rfind(":/")?;
    let (outside, inside) = (&bind[..at], &bind[at..]);
    let is_name = !account.is_empty()
        && account.len() <= 100
        && account.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '-' || letter == '_');
    (is_name && !outside.is_empty()).then(|| format!("{}{inside}", Path::new(outside).join(account).to_string_lossy()))
}

/// The folders bound below the folder the runners of a container work in ([`Start::binds`]) : each folder of this
/// machine with its place in that folder (`uploads`). A runner which works in a folder of its own finds them there as
/// links : the one of a sandbox of a [`LocalHost`], and one of this machine ([`crate::native::Options::shared`]).
#[must_use]
pub fn below_work(binds: &[String]) -> Vec<(PathBuf, PathBuf)> {
    binds.iter().filter_map(|bind| bound_below_work(bind)).collect()
}

/// Makes a link in `folder` to each of the folders of this machine `shared` names, at its place there, unless
/// something is there already (a link made before, a folder of its own). A link which can not be made is left out :
/// the runner goes without what it leads to.
pub(crate) fn link_shared(folder: &Path, shared: &[(PathBuf, PathBuf)]) {
    for (to, inside) in shared {
        let at = folder.join(inside);
        if std::fs::symlink_metadata(&at).is_ok() {
            continue;
        }
        let linked = at.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| link(to, &at));
        if let Err(error) = linked {
            tracing::debug!(link = %at.display(), to = %to.display(), %error, "a runner goes without a folder it shares with the server");
        }
    }
}

/// What a folder bound below the folder the runners of a container work in is in that folder : `<folder>` of this
/// machine and `uploads` for `<folder>:/opt/am/work/uploads`. `None` for a folder bound anywhere else.
fn bound_below_work(bind: &str) -> Option<(PathBuf, PathBuf)> {
    let (outside, inside) = bind.split_once(&format!(":{}/", am_agent::WORK))?;
    // (What follows a second `:` says how the folder is bound : `ro`.)
    let inside = Path::new(inside.split(':').next().unwrap_or_default());
    let plain = inside.components().all(|part| matches!(part, std::path::Component::Normal(_)));
    (!outside.is_empty() && plain && inside.components().next().is_some())
        .then(|| (PathBuf::from(outside), inside.to_path_buf()))
}

/// A link at `at` to the folder `to`.
#[cfg(unix)]
fn link(to: &Path, at: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(to, at)
}

/// A link at `at` to the folder `to` : Windows makes one for who may (its developer mode).
#[cfg(windows)]
fn link(to: &Path, at: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_dir(to, at)
}

#[cfg(not(any(unix, windows)))]
fn link(_to: &Path, _at: &Path) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// Takes the folder a removed sandbox worked in away, with the links in it but not what they lead to. What its
/// runners started may outlive them and still write in it for a moment (a build of cargo goes on once the runner
/// which started it is gone), and a folder which is written in meanwhile can not be taken away : it is tried again.
fn remove_folder(folder: &Path) {
    for _ in 0..REMOVALS {
        match std::fs::remove_dir_all(folder) {
            Ok(()) => return,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

/// A host which is shared.
pub type SharedHost = Arc<dyn Host>;

#[cfg(test)]
mod tests {
    use super::*;

    const PREFIX: &str = "AM____unit____user____";

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("am-sandbox-host-{name}-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&folder).expect("a folder");
        folder
    }

    fn write(file: &Path, text: &str) {
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("a folder");
        std::fs::write(file, text).expect("a file");
    }

    fn entries(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(folder)
            .expect("the folder")
            .map(|entry| entry.expect("an entry").file_name().to_string_lossy().into_owned())
            .collect();
        names.sort_unstable();
        names
    }

    fn start(name: &str, binds: Vec<String>) -> Start {
        Start {
            name: name.to_owned(),
            image: "local".to_owned(),
            binds,
            env: Vec::new(),
            port: None,
            patience: Duration::from_secs(5),
            token: "a token".to_owned(),
            limits: crate::house::Limits::default(),
        }
    }

    #[tokio::test]
    async fn a_local_sandbox_works_in_a_folder_of_its_own_which_goes_with_it() {
        let root = folder("own");
        // The folder this process works in, with the packages of Node.js and a file of its own ; and the folder of the
        // uploads, bound into the sandboxes.
        let app = root.join("app");
        write(&app.join("node_modules").join("shared").join("index.js"), "module.exports = 'shared';\n");
        write(&app.join("package.json"), "{}\n");
        let uploads = root.join("uploads");
        write(&uploads.join("kept.txt"), "kept");
        let host = LocalHost::new(Runtimes::of([]), root.join("home")).expect("a host");
        let host = LocalHost { packages: Some(app.clone()), ..host };
        let binds = vec![
            format!("{}:{}/uploads", uploads.display(), am_agent::WORK),
            format!("{}:/usr/src/app/uploads", uploads.display()),
        ];
        let name = format!("{PREFIX}4100____608ea15e890e0c4d20101a4d");
        host.start(&start(&name, binds)).await.expect("a sandbox");

        // Its folder is below the home of the host, with what it shares as links : the folder bound below the folder
        // of the runners of a container, and the packages. Nothing for the folder bound elsewhere.
        let work = host.folder_of(&name).expect("a folder");
        assert_eq!(work, root.join("home").join("work").join(&name));
        assert_eq!(entries(&work), ["node_modules", "uploads"]);
        assert_eq!(std::fs::read_link(work.join("uploads")).expect("a link"), uploads);
        assert_eq!(std::fs::read_link(work.join("node_modules")).expect("a link"), app.join("node_modules"));
        assert_eq!(std::fs::read_to_string(work.join("uploads").join("kept.txt")).expect("through the link"), "kept");
        assert_eq!(host.names(PREFIX).await, std::slice::from_ref(&name));

        // The folder goes with the sandbox, and only the folder : what its links lead to stays.
        host.remove(&name).await;
        assert!(!work.exists());
        assert!(host.names(PREFIX).await.is_empty());
        assert_eq!(std::fs::read_to_string(uploads.join("kept.txt")).expect("the uploads"), "kept");
        assert!(app.join("node_modules").join("shared").join("index.js").is_file());
        assert_eq!(entries(&app), ["node_modules", "package.json"]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn the_folders_an_earlier_process_left_are_sandboxes_which_do_not_run() {
        let root = folder("left");
        let host = LocalHost::new(Runtimes::of([]), root.clone()).expect("a host");
        // What an earlier process left : the folder of one of its sandboxes, in the middle of a build. And the
        // folder of a sandbox of another server, and what is no folder of a sandbox at all.
        let left = format!("{PREFIX}4101____608ea15e890e0c4d20101a4d");
        write(&root.join("work").join(&left).join("target").join("release").join("amrunner"), "built");
        let other = "AM____other____user____4102____608ea15e890e0c4d20101a4d";
        std::fs::create_dir_all(root.join("work").join(other)).expect("a folder");
        write(&root.join("work").join(".DS_Store"), "");
        // A sandbox of this process which runs.
        let running = format!("{PREFIX}4103____608ea15e890e0c4d20101a4d");
        host.start(&start(&running, Vec::new())).await.expect("a sandbox");
        assert_eq!(host.names(PREFIX).await, [left.clone(), running.clone()]);
        assert_eq!(host.running(), std::slice::from_ref(&running));
        // Removed as a sandbox which does not run : its folder goes.
        host.remove(&left).await;
        assert_eq!(host.names(PREFIX).await, std::slice::from_ref(&running));
        assert_eq!(entries(&root.join("work")), [".DS_Store", other, running.as_str()]);
        host.remove(&running).await;
        assert_eq!(entries(&root.join("work")), [".DS_Store", other]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn a_sandbox_of_a_name_no_folder_can_have_does_not_start() {
        let root = folder("names");
        let host = LocalHost::new(Runtimes::of([]), root.clone()).expect("a host");
        for name in ["", "..", "../AM____x", "AM____x/y", "_AM", "AM x", "AM____é"] {
            assert!(host.folder_of(name).is_none(), "{name}");
            assert!(matches!(host.start(&start(name, Vec::new())).await, Err(Error::Sandbox(_))), "{name}");
        }
        assert!(host.running().is_empty());
        assert!(!root.join("work").exists());
        assert!(is_name("AM____48246____user____41003____608ea15e890e0c4d20101a4d"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_folder_bound_below_the_folder_of_the_runners_is_found_in_the_folder_of_a_sandbox() {
        let found = |bind: &str| bound_below_work(bind);
        let pair = |outside: &str, inside: &str| Some((PathBuf::from(outside), PathBuf::from(inside)));
        assert_eq!(found("/srv/app/uploads:/opt/am/work/uploads"), pair("/srv/app/uploads", "uploads"));
        assert_eq!(found("/srv/app/uploads:/opt/am/work/uploads:ro"), pair("/srv/app/uploads", "uploads"));
        assert_eq!(found("/srv/data:/opt/am/work/files/data"), pair("/srv/data", "files/data"));
        // Anywhere else, or nowhere below it, it is none of the folder of a sandbox.
        for elsewhere in [
            "/srv/app/uploads:/usr/src/app/uploads",
            "/srv/app:/opt/am/work",
            "/srv/app:/opt/am/work/",
            "/srv/app:/opt/am/workshop/uploads",
            "/srv/app:/opt/am/work/../etc",
            "/srv/app:/opt/am/work/./uploads",
            ":/opt/am/work/uploads",
            "/srv/app/uploads",
        ] {
            assert_eq!(found(elsewhere), None, "{elsewhere}");
        }
    }

    #[test]
    fn a_bind_names_a_folder_of_this_machine_and_its_place_in_the_sandbox() {
        let pair = |outside: &str, inside: &str| Some((PathBuf::from(outside), inside.to_owned()));
        assert_eq!(bound("/srv/app/uploads:/opt/am/work/uploads"), pair("/srv/app/uploads", "/opt/am/work/uploads"));
        assert_eq!(bound("/srv/app/uploads:/usr/src/app/uploads:ro"), pair("/srv/app/uploads", "/usr/src/app/uploads"));
        assert_eq!(bound("/srv/app/uploads:/opt/am/work/uploads/"), pair("/srv/app/uploads", "/opt/am/work/uploads"));
        // A folder of Windows holds a `:` of its own, written with either slash.
        assert_eq!(
            bound(r"C:\api maker\uploads:/opt/am/work/uploads"),
            pair(r"C:\api maker\uploads", "/opt/am/work/uploads")
        );
        assert_eq!(bound("C:/api/uploads:/opt/am/work/uploads:rw"), pair("C:/api/uploads", "/opt/am/work/uploads"));
        // No folder of this machine, no place in the sandbox, or the root of it.
        for nothing in [":/opt/am/work/uploads", "/srv/app/uploads", "/srv/app:/", "/srv/app:", "", "named-volume:data"]
        {
            assert_eq!(bound(nothing), None, "{nothing}");
        }
    }

    #[test]
    fn the_folders_a_runner_shares_are_links_in_the_folder_it_works_in() {
        let root = folder("shared");
        let (uploads, other, work) = (root.join("app/uploads"), root.join("data"), root.join("work"));
        for made in [&uploads, &other, &work.join("kept")] {
            std::fs::create_dir_all(made).expect("a folder");
        }
        write(&uploads.join("a.txt"), "a");
        let shared = below_work(&[
            format!("{}:/opt/am/work/uploads", uploads.display()),
            format!("{}:/opt/am/work/files/data:ro", other.display()),
            format!("{}:/usr/src/app/uploads", uploads.display()),
            format!("{}:/opt/am/work/kept", other.display()),
        ]);
        assert_eq!(
            shared,
            [
                (uploads.clone(), PathBuf::from("uploads")),
                (other.clone(), PathBuf::from("files/data")),
                (other.clone(), PathBuf::from("kept")),
            ]
        );
        link_shared(&work, &shared);
        assert_eq!(std::fs::read_link(work.join("uploads")).expect("a link"), uploads);
        assert_eq!(std::fs::read_to_string(work.join("uploads/a.txt")).expect("through the link"), "a");
        assert_eq!(std::fs::read_link(work.join("files/data")).expect("a link"), other);
        // What is there already stays : a folder of its own, a link made before.
        assert!(work.join("kept").is_dir() && !work.join("kept").is_symlink());
        link_shared(&work, &shared);
        assert_eq!(std::fs::read_link(work.join("uploads")).expect("a link"), uploads);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_runners_of_this_machine_get_the_variables_of_their_sandbox_but_are_in_no_container() {
        let env = ["IS_INSIDE_SANDBOX=true", "NODE_OPTIONS=--a=1 --b", "AM_RUNNER_MEMORY_MB=256", "nothing"];
        let env: Vec<String> = env.map(str::to_owned).to_vec();
        let pair = |name: &str, value: &str| (name.to_owned(), value.to_owned());
        assert_eq!(of_runners(&env), [pair("NODE_OPTIONS", "--a=1 --b"), pair("AM_RUNNER_MEMORY_MB", "256")]);
        assert_eq!(said_mb(&env, "AM_RUNNER_MEMORY_MB"), Some(256 << 20));
        assert_eq!((said_mb(&env, "AM_RUNNER"), said_mb(&[], "AM_RUNNER_MEMORY_MB")), (None, None));
    }

    #[test]
    fn a_host_of_this_machine_sees_its_files_where_they_are() {
        let root = folder("sees");
        let local = LocalHost::new(Runtimes::of([]), root.clone()).expect("a host");
        assert!(local.sees_this_machine());
        assert!(!Nowhere.sees_this_machine(), "a host which can not tell says no");
        let _ = std::fs::remove_dir_all(root);
    }
}
