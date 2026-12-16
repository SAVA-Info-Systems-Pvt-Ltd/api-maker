//! The threads which render the websites.
//!
//! Each thread has a runtime of tokio of its own and keeps the engines of the websites it rendered last : making an
//! engine compiles the JavaScript of the website, which a render does not. A website goes to a few threads of its
//! own (rendezvous hashing on its id : `spread` of them), the least busy of those ; when they are all busy it goes to
//! the least busy thread of all. So the engines of a website are warm on few threads, and a busy website still
//! gets every thread.
//!
//! The server answers the calls of a render on its own runtime ([`crate::Host`]), never on these threads.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use tokio::sync::{mpsc, oneshot};

use crate::engine::Engine;
use crate::site::{Failure, Host, Rendered, Site};

/// How the threads are set up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    /// How many threads render (the cores of the machine by default).
    pub threads: usize,
    /// On how many threads a website is kept warm before it spreads to all.
    pub spread: usize,
    /// The most engines one thread keeps : the one used longest ago goes.
    pub engines: usize,
    /// An engine nothing used for this long goes.
    pub idle: Duration,
}

impl Default for Settings {
    fn default() -> Self {
        let cores = std::thread::available_parallelism().map_or(2, std::num::NonZeroUsize::get);
        Self { threads: cores, spread: 2, engines: 64, idle: Duration::from_secs(600) }
    }
}

/// What the threads did, for the panel.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    /// Threads.
    pub threads: usize,
    /// Engines kept now, on all threads.
    pub engines: usize,
    /// The memory those engines hold, in bytes.
    pub memory: u64,
    /// Renders made since the process started.
    pub renders: u64,
    /// Renders which failed (the engine, the time, the memory) since the process started.
    pub failures: u64,
    /// Engines made since the process started.
    pub engines_made: u64,
    /// Renders running now.
    pub running: usize,
}

/// The threads which render (see the module).
pub struct Pool {
    threads: Vec<Thread>,
    settings: Settings,
    counts: Arc<Counts>,
}

impl std::fmt::Debug for Pool {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Pool").field("settings", &self.settings).finish_non_exhaustive()
    }
}

#[derive(Debug, Default)]
struct Counts {
    renders: AtomicU64,
    failures: AtomicU64,
    engines_made: AtomicU64,
    /// Engines kept and their memory, per thread.
    engines: parking_lot::Mutex<Vec<(usize, u64)>>,
}

struct Thread {
    sender: mpsc::UnboundedSender<Job>,
    /// Renders sent to the thread which are not over.
    load: Arc<AtomicUsize>,
}

enum Job {
    Render(Box<RenderJob>),
    /// The engines of a website go : it changed, or it is gone.
    Forget(String),
}

struct RenderJob {
    site: Arc<Site>,
    request: String,
    host: Arc<dyn Host>,
    answer: oneshot::Sender<Result<Rendered, Failure>>,
}

impl Pool {
    /// Starts the threads. The calls of the renders are answered on the runtime this is called on.
    ///
    /// # Panics
    ///
    /// Outside of a runtime of tokio.
    #[must_use]
    pub fn new(settings: Settings) -> Self {
        let main = tokio::runtime::Handle::current();
        let counts = Arc::new(Counts::default());
        let count = settings.threads.max(1);
        counts.engines.lock().resize(count, (0, 0));
        let threads = (0..count)
            .filter_map(|index| {
                let (sender, receiver) = mpsc::unbounded_channel();
                let load = Arc::new(AtomicUsize::new(0));
                let (main, counts, held) = (main.clone(), Arc::clone(&counts), Arc::clone(&load));
                let started = std::thread::Builder::new()
                    .name(format!("am-ssr-{index}"))
                    // The stack the workers of the server have : QuickJS takes its stack from it.
                    .stack_size(8 << 20)
                    .spawn(move || work(index, receiver, held, &main, settings, &counts));
                match started {
                    Ok(_) => Some(Thread { sender, load }),
                    Err(error) => {
                        tracing::error!(%error, "a thread of the SSR websites could not be started");
                        None
                    }
                }
            })
            .collect();
        Self { threads, settings, counts }
    }

    /// Renders a request of a website (the JSON the server wrote), asking `host` what its code asks.
    ///
    /// # Errors
    ///
    /// Why the render gave nothing ([`Failure`]).
    pub async fn render(&self, site: Arc<Site>, request: String, host: Arc<dyn Host>) -> Result<Rendered, Failure> {
        let Some(index) = self.choose(&site.id) else { return Err(Failure::Stopped) };
        let thread = &self.threads[index];
        let (answer, answered) = oneshot::channel();
        thread.load.fetch_add(1, Ordering::AcqRel);
        let job = Job::Render(Box::new(RenderJob { site, request, host, answer }));
        if thread.sender.send(job).is_err() {
            thread.load.fetch_sub(1, Ordering::AcqRel);
            return Err(Failure::Stopped);
        }
        let rendered = answered.await.unwrap_or(Err(Failure::Stopped));
        self.counts.renders.fetch_add(1, Ordering::Relaxed);
        if rendered.is_err() {
            self.counts.failures.fetch_add(1, Ordering::Relaxed);
        }
        rendered
    }

    /// The engines of a website go from every thread : it changed, or it is gone.
    pub fn forget(&self, site: &str) {
        for thread in &self.threads {
            let _ = thread.sender.send(Job::Forget(site.to_owned()));
        }
    }

    /// What the threads did.
    #[must_use]
    pub fn stats(&self) -> Stats {
        let engines = self.counts.engines.lock();
        Stats {
            threads: self.threads.len(),
            engines: engines.iter().map(|(count, _)| count).sum(),
            memory: engines.iter().map(|(_, memory)| memory).sum(),
            renders: self.counts.renders.load(Ordering::Relaxed),
            failures: self.counts.failures.load(Ordering::Relaxed),
            engines_made: self.counts.engines_made.load(Ordering::Relaxed),
            running: self.threads.iter().map(|thread| thread.load.load(Ordering::Relaxed)).sum(),
        }
    }

    /// The thread a website goes to : the least busy of its own threads, else the least busy of all.
    fn choose(&self, site: &str) -> Option<usize> {
        if self.threads.is_empty() {
            return None;
        }
        use std::hash::BuildHasher as _;
        let hasher = foldhash::fast::FixedState::with_seed(0x55_52);
        let mut ranked: Vec<(u64, usize)> =
            (0..self.threads.len()).map(|index| (hasher.hash_one((site, index)), index)).collect();
        ranked.sort_unstable_by(|left, right| right.cmp(left));
        let load = |index: usize| self.threads[index].load.load(Ordering::Acquire);
        let own = ranked.iter().take(self.settings.spread.max(1)).map(|(_, index)| *index);
        let best_own = own.min_by_key(|index| load(*index))?;
        // A website whose threads are all busy spreads to the others.
        if load(best_own) < 2 {
            return Some(best_own);
        }
        let best = (0..self.threads.len()).min_by_key(|index| load(*index))?;
        Some(if load(best) < load(best_own) { best } else { best_own })
    }
}

/// The work of a thread : renders, each a task of its own, until the pool goes.
fn work(
    index: usize,
    mut receiver: mpsc::UnboundedReceiver<Job>,
    load: Arc<AtomicUsize>,
    main: &tokio::runtime::Handle,
    settings: Settings,
    counts: &Arc<Counts>,
) {
    let runtime = match tokio::runtime::Builder::new_current_thread().enable_time().build() {
        Ok(runtime) => runtime,
        Err(error) => {
            tracing::error!(%error, "a thread of the SSR websites has no runtime");
            return;
        }
    };
    let local = tokio::task::LocalSet::new();
    let engines = Rc::new(RefCell::new(Engines::new(settings)));
    local.block_on(&runtime, async move {
        let mut sweep = tokio::time::interval(Duration::from_secs(30));
        loop {
            tokio::select! {
                job = receiver.recv() => match job {
                    Some(Job::Render(job)) => {
                        let (engines, load, main, counts) = (Rc::clone(&engines), Arc::clone(&load), main.clone(), Arc::clone(counts));
                        tokio::task::spawn_local(async move {
                            let RenderJob { site, request, host, answer } = *job;
                            let engine = engines.borrow_mut().of(&site, &counts);
                            let rendered = match engine {
                                Ok(engine) => {
                                    let rendered = engine.render(request, host, &main).await;
                                    if engine.is_broken() {
                                        engines.borrow_mut().drop_broken(&engine);
                                    }
                                    rendered
                                }
                                Err(failure) => Err(failure),
                            };
                            load.fetch_sub(1, Ordering::AcqRel);
                            let _ = answer.send(rendered);
                            engines.borrow().report(index, &counts);
                        });
                    }
                    Some(Job::Forget(site)) => {
                        engines.borrow_mut().forget(&site);
                        engines.borrow().report(index, counts);
                    }
                    None => break,
                },
                _ = sweep.tick() => {
                    engines.borrow_mut().sweep();
                    engines.borrow().report(index, counts);
                }
            }
        }
    });
}

/// The engines of one thread, by the id of their website.
struct Engines {
    settings: Settings,
    kept: HashMap<String, Rc<Engine>>,
}

impl Engines {
    fn new(settings: Settings) -> Self {
        Self { settings, kept: HashMap::new() }
    }

    /// The engine of a website : the one kept for its version, else a new one.
    fn of(&mut self, site: &Arc<Site>, counts: &Counts) -> Result<Rc<Engine>, Failure> {
        if let Some(engine) = self.kept.get(&site.id)
            && engine.site().version == site.version
            && !engine.is_broken()
        {
            return Ok(Rc::clone(engine));
        }
        if !self.kept.contains_key(&site.id) && self.kept.len() >= self.settings.engines {
            // The engine used longest ago, which no render runs in, makes room.
            let oldest = self
                .kept
                .iter()
                .filter(|(_, engine)| engine.running() == 0)
                .min_by_key(|(_, engine)| engine.used())
                .map(|(id, _)| id.clone());
            if let Some(oldest) = oldest {
                self.kept.remove(&oldest);
            }
        }
        let started = Instant::now();
        let engine = Rc::new(Engine::new(Arc::clone(site))?);
        counts.engines_made.fetch_add(1, Ordering::Relaxed);
        tracing::debug!(site = %site.name, version = site.version, took = ?started.elapsed(), "the engine of a website was made");
        self.kept.insert(site.id.clone(), Rc::clone(&engine));
        Ok(engine)
    }

    fn drop_broken(&mut self, engine: &Rc<Engine>) {
        if self.kept.get(&engine.site().id).is_some_and(|kept| Rc::ptr_eq(kept, engine)) {
            self.kept.remove(&engine.site().id);
        }
    }

    fn forget(&mut self, site: &str) {
        self.kept.remove(site);
    }

    /// The engines nothing used for a while go.
    fn sweep(&mut self) {
        let idle = self.settings.idle;
        self.kept.retain(|_, engine| engine.running() > 0 || engine.used().elapsed() < idle);
    }

    fn report(&self, index: usize, counts: &Counts) {
        let memory = self.kept.values().map(|engine| engine.memory() as u64).sum();
        if let Some(slot) = counts.engines.lock().get_mut(index) {
            *slot = (self.kept.len(), memory);
        }
    }
}
