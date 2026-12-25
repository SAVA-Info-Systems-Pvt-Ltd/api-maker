//! A running sandbox : its agent, and the runners the backend opened in it.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use crate::host::{Host, Start};
use crate::runtime::Runtime;
use crate::sandboxes::Agents;
use crate::{Error, Link, Printed};

/// How often a sandbox which waits until nothing waits for its runners looks ([`Sandbox::until_idle`]).
const IDLE_LOOK: Duration = Duration::from_millis(25);

/// A running sandbox : the container of an account (or the agent of a [`crate::LocalHost`]), and the pipes to its
/// runners.
#[derive(Debug)]
pub struct Sandbox {
    host: Arc<dyn Host>,
    /// What the host removes the sandbox by.
    pub id: String,
    /// The name of the sandbox.
    pub name: String,
    /// The port of this machine the sandbox answers on.
    pub port: u16,
    /// The address of its own the sandbox answers on, when this machine reaches it there ([`crate::Started::address`]).
    pub address: Option<std::net::IpAddr>,
    /// The Unix socket of this machine the sandbox answers at, when it has one ([`crate::Started::socket`]).
    pub socket: Option<std::path::PathBuf>,
    /// The process of its last runner which said it, in the container ([`crate::link::Hello::pid`]).
    runner_pid: parking_lot::Mutex<Option<u32>>,
    /// What a connection to the sandbox carries.
    token: String,
    /// The runners of each runtime, the oldest first.
    links: tokio::sync::Mutex<HashMap<&'static str, Vec<Arc<Link>>>>,
    /// The runners set aside : they hold code which did not end in time, take no more runs, and are let go once the
    /// runs on them are over ([`Sandbox::set_aside`]).
    aside: parking_lot::Mutex<Vec<Arc<Link>>>,
    /// Runners which are being opened, of any runtime.
    opening: AtomicUsize,
    /// The runners numbered so far ([`Sandbox::number_runner`]).
    numbered: AtomicUsize,
    /// How the agents of the runners of this sandbox are started, and the account and the environment they are told
    /// they run for. Without it no agent is started.
    agents: Option<(Arc<Agents>, String, String)>,
    /// The runners whose agent started : they are told what changes ([`Sandbox::changed`]).
    natives: parking_lot::Mutex<Vec<std::sync::Weak<Link>>>,
}

impl Sandbox {
    /// Starts a sandbox on a host and waits until it answers.
    ///
    /// # Errors
    ///
    /// What the host says when it can not start it.
    pub async fn start(host: &Arc<dyn Host>, start: &Start) -> Result<Self, Error> {
        let started = host.start(start).await?;
        Ok(Self {
            host: Arc::clone(host),
            id: started.id,
            name: start.name.clone(),
            port: started.port,
            address: started.address,
            socket: started.socket,
            runner_pid: parking_lot::Mutex::new(None),
            token: start.token.clone(),
            links: tokio::sync::Mutex::default(),
            aside: parking_lot::Mutex::default(),
            opening: AtomicUsize::new(0),
            numbered: AtomicUsize::new(0),
            agents: None,
            natives: parking_lot::Mutex::default(),
        })
    }

    /// The sandbox with agents : the runners which have one start it before they take anything ([`Agents`]). `account`
    /// and `environment` are what the sandbox runs code for.
    #[must_use]
    pub fn with_agents(mut self, agents: Arc<Agents>, account: &str, environment: &str) -> Self {
        self.agents = Some((agents, account.to_owned(), environment.to_owned()));
        self
    }

    /// Opens one more pipe to the runner of a runtime in this sandbox, which is not counted among its runners.
    ///
    /// # Errors
    ///
    /// See [`crate::docker::connect`].
    pub async fn connect(&self, runtime: &str, patience: Duration, printed: Option<Printed>) -> Result<Link, Error> {
        let link = match self.opened(runtime, patience, printed).await {
            Ok(link) => link,
            // The runner ended at once : the log of the container has what it said on its way out (the agent of the
            // sandbox writes there what its runners print on their error output).
            Err(error) if crate::link::ended_at_once(&error) => {
                let said = crate::link::runner_lines(&self.host.logs(&self.id).await, runtime);
                return Err(crate::link::ended_with(None, &said));
            }
            Err(error) => return Err(error),
        };
        // The agent of the runner starts before anything else goes over the pipe : it reads the pipe itself from then on.
        if let Some((agents, account, environment)) = &self.agents {
            agents.start(&link, account, environment, runtime, self.port).await;
        }
        Ok(link)
    }

    /// The pipe to a new runner of a runtime in this sandbox ([`Sandbox::connect`]), its agent not started.
    async fn opened(&self, runtime: &str, patience: Duration, printed: Option<Printed>) -> Result<Link, Error> {
        // Through its socket when it has one : no network stands between the two ends then, only the kernel. What
        // the agent says there is what opening the pipe gives ; only a socket nothing answers at leaves the way to
        // the addresses below.
        #[cfg(unix)]
        let through_socket = match &self.socket {
            Some(socket) => {
                crate::docker::connect_at(socket, runtime, Some(&self.token), patience, printed.clone()).await
            }
            None => None,
        };
        #[cfg(not(unix))]
        let through_socket: Option<Result<Link, Error>> = None;
        let link = match through_socket {
            Some(opened) => opened?,
            None => {
                // At its own address when this machine reaches it there : nothing stands between the two ends
                // then. Else, and when that address does not answer after all, through the port of this machine.
                let direct = match self.address {
                    Some(address) => crate::docker::connect(
                        (address, crate::agent::PORT),
                        runtime,
                        Some(&self.token),
                        patience,
                        printed.clone(),
                    )
                    .await
                    .ok(),
                    None => None,
                };
                match direct {
                    Some(link) => link,
                    None => {
                        crate::docker::connect(("127.0.0.1", self.port), runtime, Some(&self.token), patience, printed)
                            .await?
                    }
                }
            }
        };
        Ok(link)
    }

    /// Notes a runner whose agent started.
    fn note(&self, link: &Arc<Link>) {
        if link.is_native() {
            let mut natives = self.natives.lock();
            natives.retain(|kept| kept.strong_count() > 0);
            natives.push(Arc::downgrade(link));
        }
    }

    /// The runners of this sandbox whose agent started.
    #[must_use]
    pub fn natives(&self) -> Vec<Arc<Link>> {
        self.natives.lock().iter().filter_map(std::sync::Weak::upgrade).filter(|link| !link.is_gone()).collect()
    }

    /// API Maker's own data changed : the agents of this sandbox are told, in the line of what they are sent.
    pub fn changed(&self, collection: Option<&str>) {
        for link in self.natives() {
            link.changed(collection);
        }
    }

    /// The pipe to the runner of a runtime in this sandbox, opened when there is none.
    ///
    /// # Errors
    ///
    /// When the sandbox can not be reached, or has no runner for the runtime.
    pub async fn link(
        &self,
        runtime: &dyn Runtime,
        patience: Duration,
        printed: Option<Printed>,
    ) -> Result<Arc<Link>, Error> {
        let mut links = self.links.lock().await;
        let of_runtime = links.entry(runtime.name()).or_default();
        of_runtime.retain(|link| !link.is_gone());
        self.held_aside(of_runtime);
        if let Some(link) = of_runtime.first() {
            return Ok(Arc::clone(link));
        }
        let link = Arc::new(self.connect(runtime.name(), patience, printed).await?);
        self.note(&link);
        // The process of the first runner.
        self.heard(&link);
        of_runtime.push(Arc::clone(&link));
        Ok(link)
    }

    /// The runner of a runtime with the fewest runs, among the `most` oldest ones : `None` when there is none. With
    /// it, whether one more runner is to be opened, which is counted as opening from then on ([`Opening`]) :
    /// every runner is busy, and there are fewer than `most`, counting the ones being opened.
    pub async fn pick(&self, runtime: &str, most: usize) -> (Option<Arc<Link>>, bool) {
        let mut links = self.links.lock().await;
        let Some(of_runtime) = links.get_mut(runtime) else { return (None, false) };
        of_runtime.retain(|link| !link.is_gone());
        self.held_aside(of_runtime);
        let picked = of_runtime.iter().take(most.max(1)).min_by_key(|link| link.running()).cloned();
        let Some(picked) = picked else { return (None, false) };
        let opening = self.opening.load(Ordering::Acquire);
        let grow = picked.is_busy() && of_runtime.len() + opening < most;
        if grow {
            self.opening.fetch_add(1, Ordering::AcqRel);
        }
        (Some(picked), grow)
    }

    /// Counts as opening the runners of a runtime this sandbox lacks to have `most` of them : the ones which are there
    /// and take runs, and the ones being opened, are counted. Gives how many it counted : each is opened, or is said
    /// not to be ([`Sandbox::not_opening`], what an [`Opening`] does when it goes).
    pub async fn reserve_runners(&self, runtime: &str, most: usize) -> usize {
        let mut links = self.links.lock().await;
        let open = match links.get_mut(runtime) {
            Some(of_runtime) => {
                of_runtime.retain(|link| !link.is_gone());
                self.held_aside(of_runtime);
                of_runtime.len()
            }
            None => 0,
        };
        let missing = most.saturating_sub(open + self.opening.load(Ordering::Acquire));
        self.opening.fetch_add(missing, Ordering::AcqRel);
        missing
    }

    /// The runners of a runtime which take runs, the oldest first.
    pub async fn runners_of(&self, runtime: &str) -> Vec<Arc<Link>> {
        let mut links = self.links.lock().await;
        let Some(of_runtime) = links.get_mut(runtime) else { return Vec::new() };
        of_runtime.retain(|link| !link.is_gone());
        self.held_aside(of_runtime);
        of_runtime.clone()
    }

    /// A runner which was being opened is there : it takes runs from now on. It is counted as opening until its
    /// [`Opening`] goes.
    pub async fn add(&self, runtime: &'static str, link: Arc<Link>) {
        self.note(&link);
        self.heard(&link);
        self.links.lock().await.entry(runtime).or_default().push(link);
    }

    /// What a runner said of itself : its process.
    fn heard(&self, link: &Link) {
        if let Some(pid) = link.hello().pid {
            *self.runner_pid.lock() = Some(pid);
        }
    }

    /// The process of its runner in the container, as the runner said it. `None` before a runner said it.
    #[must_use]
    pub fn runner_pid(&self) -> Option<u32> {
        *self.runner_pid.lock()
    }

    /// How the server reaches what listens in this sandbox : through its agent, with its token.
    #[must_use]
    pub fn through_agent(&self) -> crate::through::ThroughAgent {
        crate::through::ThroughAgent {
            socket: self.socket.clone(),
            address: self.address,
            port: self.port,
            token: self.token.clone(),
        }
    }

    /// The number of a runner which was just opened in this sandbox, in the order they are numbered : 1 for the first.
    pub(crate) fn number_runner(&self) -> usize {
        self.numbered.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// A runner which was being opened is not any more : it is there, or will not be. See [`Sandbox::pick`].
    pub fn not_opening(&self) {
        let mut current = self.opening.load(Ordering::Acquire);
        while let Some(next) = current.checked_sub(1) {
            match self.opening.compare_exchange_weak(current, next, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => break,
                Err(now) => current = now,
            }
        }
    }

    /// Sets aside a runner of this sandbox which holds code which did not end in time, when the sandbox has other
    /// runners which are there : it takes no more runs, and is let go once the runs on it are over, each in its own
    /// time ([`Sandbox::drain`]). `false` when it is the one runner of the sandbox which is there : nothing is set aside
    /// then, the whole sandbox has to go once its runs are over.
    pub async fn set_aside(&self, link: &Arc<Link>) -> bool {
        let mut links = self.links.lock().await;
        let others = links
            .values()
            .flatten()
            .filter(|other| !Arc::ptr_eq(other, link) && !other.is_gone() && !other.is_held())
            .count();
        if others == 0 {
            return false;
        }
        for of_runtime in links.values_mut() {
            of_runtime.retain(|kept| !Arc::ptr_eq(kept, link));
        }
        drop(links);
        self.drain(link);
        true
    }

    /// Sets aside the runners of a runtime whose agent said that they hold code which did not end in time
    /// ([`crate::HELD`]) : they leave the runners the runs are handed to.
    fn held_aside(&self, of_runtime: &mut Vec<Arc<Link>>) {
        if !of_runtime.iter().any(|link| link.is_held()) {
            return;
        }
        for link in of_runtime.iter().filter(|link| link.is_held()) {
            tracing::warn!(
                port = self.port,
                "a runner holds code which did not end in time : it takes no more runs, and ends once the runs on it are over"
            );
            self.drain(link);
        }
        of_runtime.retain(|link| !link.is_held());
    }

    /// A runner set aside takes no more runs, and its pipe is hung up once nothing waits for it any more, so the agent
    /// of the sandbox ends it : the runs which were on it end each in its own time. Counted among the runs of the
    /// sandbox until then ([`Sandbox::running`]).
    fn drain(&self, link: &Arc<Link>) {
        link.hold();
        if link.is_idle() {
            link.hang_up();
            return;
        }
        {
            let mut aside = self.aside.lock();
            aside.retain(|kept| !kept.is_gone());
            if !aside.iter().any(|kept| Arc::ptr_eq(kept, link)) {
                aside.push(Arc::clone(link));
            }
        }
        let link = Arc::clone(link);
        tokio::spawn(async move { link.hang_up_when_idle().await });
    }

    /// Whether every pipe of this sandbox is gone : the sandbox is not used any more then. One which lost a runner goes on
    /// with the others : the pipe of the one which ended is forgotten.
    pub async fn is_broken(&self) -> bool {
        let mut links = self.links.lock().await;
        let had_some = links.values().any(|of_runtime| !of_runtime.is_empty());
        for of_runtime in links.values_mut() {
            of_runtime.retain(|link| !link.is_gone());
        }
        had_some && links.values().all(Vec::is_empty)
    }

    /// Whether another runner of this sandbox than `link` is there and takes runs.
    pub async fn has_another(&self, link: &Arc<Link>) -> bool {
        let links = self.links.lock().await;
        links.values().flatten().any(|other| !Arc::ptr_eq(other, link) && !other.is_gone() && !other.is_held())
    }

    /// What the sandbox takes of its machine, and what became of its runners, as its launcher says it.
    pub async fn usage(&self) -> Option<crate::usage::Usage> {
        self.through_agent().usage().await
    }

    /// The runs which are not over, of all the runners of this sandbox : the ones set aside too.
    pub async fn running(&self) -> usize {
        let aside: usize = self.aside.lock().iter().filter(|link| !link.is_gone()).map(|link| link.running()).sum();
        aside + self.links.lock().await.values().flatten().map(|link| link.running()).sum::<usize>()
    }

    /// Whether nothing waits for a runner of this sandbox ([`Link::is_idle`]) : the ones set aside too.
    pub async fn is_idle(&self) -> bool {
        let aside: Vec<Arc<Link>> = self.aside.lock().clone();
        aside.iter().all(|link| link.is_gone() || link.is_idle())
            && self.links.lock().await.values().flatten().all(|link| link.is_gone() || link.is_idle())
    }

    /// Waits until nothing waits for a runner of this sandbox ([`Sandbox::is_idle`]) : the runs which are not over end
    /// each in its own time.
    pub async fn until_idle(&self) {
        while !self.is_idle().await {
            tokio::time::sleep(IDLE_LOOK).await;
        }
    }

    /// The runners which are open, of every runtime.
    pub async fn runners(&self) -> usize {
        self.links.lock().await.values().map(Vec::len).sum()
    }

    /// The runners which are being opened, of every runtime : from the moment one is decided ([`Sandbox::pick`],
    /// [`Sandbox::reserve_runners`]) until its [`Opening`] goes. A runner which runs what it runs when it starts (the
    /// initializers of the account) does it before it is open.
    #[must_use]
    pub fn opening(&self) -> usize {
        self.opening.load(Ordering::Acquire)
    }

    /// The utility classes of an account changed : every runner of this sandbox forgets them.
    pub async fn evict(&self, admin: &str) {
        let links: Vec<Arc<Link>> = self.links.lock().await.values().flatten().cloned().collect();
        for link in links {
            link.evict(admin).await;
        }
    }

    /// Removes the sandbox. The runs inside end with [`Error::Gone`].
    pub async fn remove(&self) {
        self.host.remove(&self.id).await;
    }
}

/// One more runner of a sandbox which is being opened ([`Sandbox::pick`] counted it), for as long as this value
/// lives : however opening it ends (it is there, it could not be opened, what runs in it first panicked), it is
/// counted no longer. A count which stayed up would keep the sandbox from ever getting another runner.
#[derive(Debug)]
pub(crate) struct Opening<'a>(&'a Sandbox);

impl<'a> Opening<'a> {
    /// The runner [`Sandbox::pick`] counted.
    pub(crate) const fn of(sandbox: &'a Sandbox) -> Self {
        Self(sandbox)
    }
}

impl Drop for Opening<'_> {
    fn drop(&mut self) {
        self.0.not_opening();
    }
}

#[cfg(test)]
mod tests {
    use futures_util::future::BoxFuture;

    use super::*;
    use crate::host::Started;

    /// A host whose sandboxes are names only.
    #[derive(Debug)]
    struct Named;

    impl Host for Named {
        fn image<'a>(
            &'a self,
            _environment: &'a crate::Environment,
            _account: &'a str,
        ) -> BoxFuture<'a, Result<String, Error>> {
            Box::pin(async { Ok("image".to_owned()) })
        }

        fn image_name<'a>(&'a self, _environment: &'a crate::Environment) -> BoxFuture<'a, Result<String, Error>> {
            Box::pin(async { Ok("image".to_owned()) })
        }

        fn start<'a>(&'a self, start: &'a Start) -> BoxFuture<'a, Result<Started, Error>> {
            Box::pin(async { Ok(Started { id: start.name.clone(), port: 1, address: None, socket: None }) })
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

    async fn sandbox() -> Sandbox {
        sandbox_on(Arc::new(Named)).await
    }

    async fn sandbox_on(host: Arc<dyn Host>) -> Sandbox {
        let start = Start {
            name: "a".to_owned(),
            image: "image".to_owned(),
            binds: Vec::new(),
            env: Vec::new(),
            port: None,
            patience: Duration::from_secs(1),
            token: String::new(),
            limits: crate::house::Limits::default(),
        };
        Sandbox::start(&host, &start).await.expect("a sandbox")
    }

    /// A host whose sandbox answers on a port where every connection is closed once its first frame was read, as the
    /// agent of a container closes the connection of a runner which ended at once ; the log of the container says what
    /// that runner printed.
    #[derive(Debug)]
    struct Ended {
        port: u16,
    }

    impl Host for Ended {
        fn image<'a>(
            &'a self,
            _environment: &'a crate::Environment,
            _account: &'a str,
        ) -> BoxFuture<'a, Result<String, Error>> {
            Box::pin(async { Ok("image".to_owned()) })
        }

        fn image_name<'a>(&'a self, _environment: &'a crate::Environment) -> BoxFuture<'a, Result<String, Error>> {
            Box::pin(async { Ok("image".to_owned()) })
        }

        fn start<'a>(&'a self, start: &'a Start) -> BoxFuture<'a, Result<Started, Error>> {
            Box::pin(async { Ok(Started { id: start.name.clone(), port: self.port, address: None, socket: None }) })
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

        fn logs<'a>(&'a self, id: &'a str) -> BoxFuture<'a, String> {
            Box::pin(async move {
                assert_eq!(id, "a", "the log of the sandbox itself");
                // The file a server on Windows named in the image, before its launch file named it as Linux does.
                "Sandbox listening on 0.0.0.0:4632\n\
                 [node] node:internal/modules/cjs/loader:1228\n\
                 [node] Error: Cannot find module '/opt/am/runners/node\\runner.js'\n"
                    .to_owned()
            })
        }
    }

    #[tokio::test]
    async fn a_runner_which_ended_at_once_in_its_container_is_said_with_what_it_printed() {
        use tokio::io::AsyncReadExt as _;

        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.expect("a port");
        let port = listener.local_addr().expect("its port").port();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                // The frame which asks for the runner, then nothing : the runner ended.
                let mut frame = [0_u8; 512];
                let _ = socket.read(&mut frame).await;
                drop(socket);
            }
        });
        let sandbox = sandbox_on(Arc::new(Ended { port })).await;
        let error = sandbox.connect("node", Duration::from_secs(10), None).await.expect_err("its runner ended");
        let Error::Start(message) = error else { panic!("a start which failed : {error:?}") };
        assert!(message.starts_with("the runner ended before it said what it is : node:internal"), "{message}");
        assert!(message.contains(r"Cannot find module '/opt/am/runners/node\runner.js'"), "{message}");
        assert!(
            !message.contains("Sandbox listening"),
            "what the agent says of itself is not the runner's : {message}"
        );
    }

    #[tokio::test]
    async fn a_runner_which_is_being_opened_is_counted_until_opening_it_ends() {
        let sandbox = sandbox().await;
        // What the sandbox says of itself (`SandboxInfo::opening`).
        let opening = Sandbox::opening;
        // What `pick` counts when one more runner is to be opened.
        let counted = |sandbox: &Sandbox| sandbox.opening.fetch_add(1, Ordering::AcqRel);
        // Opened, or not : counted no longer.
        counted(&sandbox);
        drop(Opening::of(&sandbox));
        assert_eq!(opening(&sandbox), 0);
        // What runs first in a new runner panics : counted no longer either. A count which stayed up would keep the
        // sandbox from ever getting another runner.
        counted(&sandbox);
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _opening = Opening::of(&sandbox);
            panic!("on purpose");
        }));
        assert!(panicked.is_err());
        assert_eq!(opening(&sandbox), 0);
        // Two at a time : each for itself, and never below none.
        counted(&sandbox);
        counted(&sandbox);
        let (first, second) = (Opening::of(&sandbox), Opening::of(&sandbox));
        drop(first);
        assert_eq!(opening(&sandbox), 1);
        drop(second);
        drop(Opening::of(&sandbox));
        assert_eq!(opening(&sandbox), 0);
    }
}
