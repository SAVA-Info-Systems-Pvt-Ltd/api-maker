//! What the sandboxes of an environment may take of their machine, and how the runners of a sandbox share it.
//!
//! An account says it ([`Resources`]) : the memory and the processors of a sandbox, how many runners it opens, the memory
//! of one runner, the shared memory. What it does not say is held to nothing, as a sandbox was before there were limits.
//!
//! A limit alone is no help : a runtime which does not know how much memory it has keeps its garbage until the sandbox is
//! full, and as many runners as the machine has cores do not fit in a small one. So the limits are told on :
//!
//! - **how many runners** ([`Resources::most_runners`]) : as many as the machine has cores, never more than the memory has
//!   room for, nor many more than the processors keep busy ;
//! - **how much the code of a runner may keep** ([`Resources::heap_mb`]) : what a runner may take, without what it needs
//!   beside the values of its code ([`Needs::beside`]). A runtime which has a heap of its own is told it : it cleans up in
//!   time, and says itself when the code needs more ;
//! - **the launcher of the sandbox** (`am_agent`) watches what the runners take, for a runtime whose heap has no most (Bun)
//!   too, and ends the one which fills the sandbox before the sandbox stands still.
//!
//! The limits hold a container. A sandbox of this machine ([`crate::LocalHost`]) has no container : only what its runtimes
//! are told holds there. Code which runs on the machine of the backend (`runOnNativeProcess`) has none of them.

use crate::house::Limits;
use crate::runtime::Runtime;

/// One MB, in bytes.
const MB: u64 = 1024 * 1024;

/// What the sandboxes of an environment may take. The default : everything their machine has.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Resources {
    /// The most memory of a sandbox, in MB : all of its runners together, with the programs their code starts.
    pub memory_mb: Option<u32>,
    /// The most processors of a sandbox : `1.5` is one and a half.
    pub processors: Option<f64>,
    /// The most runners a sandbox opens. `None` : as many as its machine and its limits have room for.
    pub runners: Option<u32>,
    /// The most memory of one runner, in MB, without the programs its code starts. `None` : as much as its sandbox has.
    pub runner_memory_mb: Option<u32>,
    /// The shared memory of a sandbox (`/dev/shm`), in MB : a browser needs more than the 64 MB a container has.
    pub shared_memory_mb: Option<u32>,
}

/// The memory a runtime needs in a sandbox, in MB, as it was measured with its runner, its agent and a small piece of code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Needs {
    /// The least memory of a sandbox : one runner, and the packages it loads.
    pub sandbox: u32,
    /// The least memory of one runner.
    pub runner: u32,
    /// What a runner takes beside the values its code keeps : the runtime itself, its agent, the code it compiled.
    pub beside: u32,
    /// The room one runner is counted with when nobody says how many a sandbox opens.
    pub each: u32,
}

impl Resources {
    /// Whether nothing is said : the sandboxes are held to nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// These resources as a runtime can run in them : a sandbox has the least its runtime needs at least, and no runner more
    /// than its sandbox. What an account says for every runtime may be less than one of them needs : that one gets what it
    /// needs, and works.
    #[must_use]
    pub fn within(mut self, needs: Needs) -> Self {
        self.memory_mb = self.memory_mb.map(|mb| mb.max(needs.sandbox));
        self.runner_memory_mb = self.runner_memory_mb.map(|mb| mb.max(needs.runner));
        if let (Some(runner), Some(sandbox)) = (self.runner_memory_mb, self.memory_mb) {
            self.runner_memory_mb = Some(runner.min(sandbox));
        }
        self
    }

    /// What a container is held to.
    #[must_use]
    pub fn limits(&self) -> Limits {
        let bytes = |mb: u32| u64::from(mb) * MB;
        Limits {
            memory: self.memory_mb.map(bytes),
            processors: self.processors.filter(|count| *count > 0.0),
            shared_memory: self.shared_memory_mb.map(bytes),
        }
    }

    /// The most runners a sandbox opens on a machine with `cores` : what the account says, else as many as the machine has
    /// cores. Fewer in a sandbox with less : not more than its memory has room for, and at most two for each processor it
    /// may take (the second one takes the requests while the code of the first one holds it).
    #[must_use]
    pub fn most_runners(&self, needs: Needs, cores: usize) -> usize {
        if let Some(runners) = self.runners.filter(|runners| *runners > 0) {
            return usize::try_from(runners).unwrap_or(usize::MAX);
        }
        let mut most = cores.max(1);
        if let Some(processors) = self.whole_processors() {
            most = most.min(processors.saturating_mul(2));
        }
        if let Some(memory) = self.memory_mb {
            let each = self.runner_memory_mb.unwrap_or(needs.each).max(1);
            most = most.min(usize::try_from(memory / each).unwrap_or(usize::MAX));
        }
        most.max(1)
    }

    /// The most memory one runner may take, in MB : its own limit, else the one of its sandbox.
    #[must_use]
    pub fn runner_mb(&self) -> Option<u32> {
        self.runner_memory_mb.or(self.memory_mb)
    }

    /// How much memory the values of the code of one runner may take, in MB : what the runner may take without what it needs
    /// beside them, half of it at the least. A large heap gets an eighth of room : what a runtime takes beside the values
    /// grows with them. `None` : nothing holds the runner, its runtime takes what it takes by itself.
    #[must_use]
    pub fn heap_mb(&self, needs: Needs) -> Option<u32> {
        self.runner_mb().map(|mb| (mb.saturating_sub(needs.beside.max(mb / 8))).max(mb / 2).max(1))
    }

    /// The processors of a sandbox as a whole number, rounded up.
    fn whole_processors(&self) -> Option<usize> {
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a small positive number")]
        self.processors.filter(|count| *count > 0.0).map(|count| count.ceil().max(1.0) as usize)
    }

    /// The variables of a sandbox of a runtime (`env` : the ones every sandbox has) with what the runners are told of their
    /// limits. The same variables when nothing is said.
    #[must_use]
    pub fn told(&self, runtime: &dyn Runtime, env: &[String]) -> Vec<String> {
        let mut env = env.to_vec();
        if let Some(heap) = self.heap_mb(runtime.needs()) {
            for told in runtime.told_heap(heap) {
                match told {
                    Told::Variable(name, value) => set(&mut env, name, &value),
                    Told::Option { variable, option, value } => {
                        let before =
                            env.iter().find_map(|one| one.strip_prefix(&format!("{variable}=")).map(str::to_owned));
                        set(&mut env, variable, &with_option(before.as_deref().unwrap_or_default(), option, &value));
                    }
                }
            }
        }
        if let Some(mb) = self.runner_memory_mb {
            set(&mut env, am_agent::RUNNER_MEMORY_VARIABLE, &mb.to_string());
        }
        env
    }
}

/// How a runtime is told the memory of its code by a variable of its own ([`Runtime::told_heap`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Told {
    /// A variable which holds nothing else.
    Variable(&'static str, String),
    /// An option among the ones a variable holds (`--max-old-space-size=` of `NODE_OPTIONS`) : the others stay.
    Option {
        /// The variable.
        variable: &'static str,
        /// The option, up to its value.
        option: &'static str,
        /// The value.
        value: String,
    },
}

/// Sets a variable of a list of them (`NAME=value`), in its place when it is there.
fn set(env: &mut Vec<String>, name: &str, value: &str) {
    let start = format!("{name}=");
    let said = format!("{start}{value}");
    match env.iter_mut().find(|one| one.starts_with(&start)) {
        Some(one) => *one = said,
        None => env.push(said),
    }
}

/// Options apart from each other by spaces, with this one in the place of the one of its name.
fn with_option(options: &str, option: &str, value: &str) -> String {
    let mut kept: Vec<String> =
        options.split_whitespace().filter(|one| !one.starts_with(option)).map(str::to_owned).collect();
    kept.push(format!("{option}{value}"));
    kept.join(" ")
}

/// Why a runner ended because of memory, in the words of a person ([`crate::Error::OutOfMemory`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutOfMemory {
    /// It took more than one runner may, in MB.
    Runner(u32),
    /// The memory of its sandbox was used up, in MB when it is known, and it held the most of it.
    Sandbox(Option<u32>),
    /// Its runtime gave up : the code needs more than its heap has. What the runtime said.
    Heap(String),
}

impl OutOfMemory {
    /// Why a runner ended, from what the launcher of its sandbox says of it (`why`, `said` : [`am_agent::usage_frame`]) and
    /// what the sandbox was held to. `None` for a runner which ended for another reason.
    #[must_use]
    pub fn of(why: &str, said: &str, resources: &Resources) -> Option<Self> {
        match why {
            am_agent::FULL_RUNNER => {
                Some(resources.runner_memory_mb.map_or(Self::Sandbox(resources.memory_mb), Self::Runner))
            }
            am_agent::FULL_SANDBOX => Some(Self::Sandbox(resources.memory_mb)),
            // The heap follows from the limits : the one to change is the one it was worked out from.
            am_agent::FULL_HEAP => Some(match (resources.runner_memory_mb, resources.memory_mb) {
                (Some(mb), _) => Self::Runner(mb),
                (None, Some(mb)) => Self::Sandbox(Some(mb)),
                (None, None) => Self::Heap(said.trim().to_owned()),
            }),
            _ => None,
        }
    }
}

impl std::fmt::Display for OutOfMemory {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        const GIVE_MORE: &str =
            "Give it more in Sandbox Settings, on the tab Resources, or keep less in memory at a time.";
        formatter.write_str("The code ran out of memory : ")?;
        match self {
            Self::Runner(mb) => write!(formatter, "a runner of its sandbox may take {}. {GIVE_MORE}", shown(*mb)),
            Self::Sandbox(Some(mb)) => write!(formatter, "its sandbox may take {}. {GIVE_MORE}", shown(*mb)),
            Self::Sandbox(None) => write!(formatter, "the memory of its sandbox was used up. {GIVE_MORE}"),
            Self::Heap(said) if said.is_empty() => write!(formatter, "it filled the heap of its runtime. {GIVE_MORE}"),
            Self::Heap(said) => write!(formatter, "{said}. {GIVE_MORE}"),
        }
    }
}

/// A number of MB as a person reads it : `512 MB`, `2 GB`, `1.5 GB`.
fn shown(mb: u32) -> String {
    if mb >= 1024 && mb.is_multiple_of(256) {
        let quarters = mb / 256;
        let (whole, rest) = (quarters / 4, quarters % 4);
        let rest = ["", ".25", ".5", ".75"][usize::try_from(rest).unwrap_or(0)];
        return format!("{whole}{rest} GB");
    }
    format!("{mb} MB")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Runtimes;

    fn runtime(name: &str) -> std::sync::Arc<dyn Runtime> {
        std::sync::Arc::clone(Runtimes::built_in().get(name).unwrap_or_else(|| panic!("{name}")))
    }

    fn memory(mb: u32) -> Resources {
        Resources { memory_mb: Some(mb), ..Resources::default() }
    }

    const NODE: Needs = Needs { sandbox: 128, runner: 96, beside: 96, each: 256 };

    #[test]
    fn a_sandbox_nothing_is_said_of_is_held_to_nothing_and_told_nothing() {
        let quiet = Resources::default();
        assert!(quiet.is_empty() && quiet.within(NODE).is_empty());
        assert_eq!(quiet.limits(), Limits::default());
        assert_eq!((quiet.heap_mb(NODE), quiet.runner_mb()), (None, None));
        assert_eq!((quiet.most_runners(NODE, 10), quiet.most_runners(NODE, 0)), (10, 1));
        let env = ["IS_INSIDE_SANDBOX=true".to_owned(), "NODE_OPTIONS=--max-old-space-size=2500".to_owned()];
        for runtime in Runtimes::built_in().all() {
            assert_eq!(quiet.told(runtime.as_ref(), &env), env, "{}", runtime.name());
        }
    }

    #[test]
    fn a_sandbox_opens_as_many_runners_as_it_has_room_for() {
        // Without limits, a runner for each core. The memory : one for each 256 MB, one at the least.
        for (mb, most) in [(128, 1), (256, 1), (511, 1), (512, 2), (1024, 4), (8192, 10)] {
            assert_eq!(memory(mb).most_runners(NODE, 10), most, "{mb} MB");
        }
        // The processors : two for each, a part of one counts as one.
        let processors = |count: f64| Resources { processors: Some(count), ..Resources::default() };
        for (count, most) in [(0.25, 2), (1.0, 2), (1.5, 4), (3.0, 6), (8.0, 10)] {
            assert_eq!(processors(count).most_runners(NODE, 10), most, "{count} processors");
        }
        assert_eq!(processors(4.0).most_runners(NODE, 2), 2, "never more than the machine has cores");
        // The memory one runner may take is the room it is counted with.
        let each = Resources { runner_memory_mb: Some(512), ..memory(2048) };
        assert_eq!(each.most_runners(NODE, 10), 4);
        let alone = Resources { runner_memory_mb: Some(512), ..Resources::default() };
        assert_eq!(alone.most_runners(NODE, 10), 10, "the sandbox itself is held to nothing");
        // What the account says wins over all of it, also over the cores : code which waits needs no core.
        let said = Resources { runners: Some(24), processors: Some(1.0), ..memory(512) };
        assert_eq!(said.most_runners(NODE, 10), 24);
        assert_eq!(Resources { runners: Some(0), ..memory(512) }.most_runners(NODE, 10), 2, "0 is automatic");
    }

    #[test]
    fn the_code_of_a_runner_keeps_what_the_runner_does_not_need_itself() {
        for (mb, heap) in [(128, 64), (256, 160), (512, 416), (1024, 896), (4096, 3584)] {
            assert_eq!(memory(mb).heap_mb(NODE), Some(heap), "{mb} MB");
        }
        // The limit of one runner, when there is one : with or without one of the sandbox.
        let of_runner = Resources { runner_memory_mb: Some(256), ..memory(4096) };
        assert_eq!(of_runner.heap_mb(NODE), Some(160));
        assert_eq!(Resources { memory_mb: None, ..of_runner }.heap_mb(NODE), Some(160));
        // Every runtime leaves its code something in the least sandbox it runs in.
        for runtime in Runtimes::built_in().all() {
            let needs = runtime.needs();
            assert!(needs.runner <= needs.sandbox && needs.sandbox <= needs.each.max(needs.sandbox), "{needs:?}");
            let least = memory(needs.sandbox);
            let heap = least.heap_mb(needs).expect("a heap");
            assert!(heap >= 48 && heap < needs.sandbox, "{} : {heap} of {}", runtime.name(), needs.sandbox);
            assert_eq!(least.most_runners(needs, 64), 1.max(usize::try_from(needs.sandbox / needs.each).unwrap_or(0)));
        }
    }

    #[test]
    fn what_every_runtime_has_is_no_less_than_one_of_them_needs() {
        let small = Resources { runner_memory_mb: Some(64), ..memory(128) };
        for runtime in Runtimes::built_in().all() {
            let (needs, within) = (runtime.needs(), small.within(runtime.needs()));
            assert_eq!(within.memory_mb, Some(needs.sandbox.max(128)), "{}", runtime.name());
            assert_eq!(within.runner_memory_mb, Some(needs.runner.max(64)), "{}", runtime.name());
        }
        // No runner has more than its sandbox ; what is not said stays unsaid.
        let more = Resources { runner_memory_mb: Some(2048), ..memory(512) }.within(NODE);
        assert_eq!((more.memory_mb, more.runner_memory_mb), (Some(512), Some(512)));
        let only_processors = Resources { processors: Some(2.0), ..Resources::default() };
        assert_eq!(only_processors.within(NODE), only_processors);
    }

    #[test]
    fn a_container_is_held_to_what_is_said() {
        let said = Resources { processors: Some(1.5), shared_memory_mb: Some(1024), ..memory(512) };
        let limits = said.limits();
        assert_eq!(limits, Limits { memory: Some(512 << 20), processors: Some(1.5), shared_memory: Some(1 << 30) });
        // What only the runners are told holds no container.
        let runners = Resources { runners: Some(3), runner_memory_mb: Some(256), ..Resources::default() };
        assert_eq!(runners.limits(), Limits::default());
        assert_eq!(Resources { processors: Some(0.0), ..Resources::default() }.limits(), Limits::default());
    }

    #[test]
    fn each_runtime_is_told_its_memory_in_its_own_words() {
        let env = [
            "IS_INSIDE_SANDBOX=true".to_owned(),
            "NODE_OPTIONS=--max-old-space-size=2500 --trace-warnings".to_owned(),
            "DENO_V8_FLAGS=--max-old-space-size=2500".to_owned(),
        ];
        let said = |name: &str, resources: Resources| resources.told(runtime(name).as_ref(), &env);
        let half = memory(512);
        // Node.js keeps its other options ; Deno reads the ones of its engine under a name of its own.
        let node = said("node", half);
        let heap = half.heap_mb(runtime("node").needs()).expect("a heap");
        assert!(node.contains(&format!("NODE_OPTIONS=--trace-warnings --max-old-space-size={heap}")), "{node:?}");
        assert!(node.contains(&env[0]) && node.contains(&env[2]), "{node:?}");
        let deno = said("deno", half);
        assert!(
            deno.iter().any(|one| one.starts_with("DENO_V8_FLAGS=--max-old-space-size=") && one != &env[2]),
            "{deno:?}"
        );
        assert!(said("bun", half).iter().any(|one| one.starts_with("BUN_JSC_forceRAMSize=")));
        // The launcher is told what one runner may take only when the account says it : else the sandbox is the limit.
        assert!(!node.iter().any(|one| one.starts_with("AM_RUNNER_MEMORY_MB=")));
        let own = said("node", Resources { runner_memory_mb: Some(256), processors: Some(1.2), ..half });
        assert!(own.contains(&"AM_RUNNER_MEMORY_MB=256".to_owned()), "{own:?}");
        // Each variable once, whatever was there.
        let again = Resources { runner_memory_mb: Some(256), ..half }.told(runtime("node").as_ref(), &own);
        assert_eq!(again.len(), own.len(), "{again:?}");
    }

    #[test]
    fn a_runner_which_ended_for_memory_says_which_limit_it_met() {
        let resources = Resources { runner_memory_mb: Some(256), ..memory(1536) };
        let said = |why: &str, resources: &Resources| {
            OutOfMemory::of(why, "FATAL ERROR: JavaScript heap out of memory", resources).map(|why| why.to_string())
        };
        let runner = said("runner", &resources).expect("memory");
        assert!(
            runner.starts_with("The code ran out of memory : a runner of its sandbox may take 256 MB."),
            "{runner}"
        );
        assert!(runner.contains("Sandbox Settings"), "{runner}");
        let sandbox = said("sandbox", &resources).expect("memory");
        assert!(sandbox.contains("its sandbox may take 1.5 GB."), "{sandbox}");
        // The heap comes from the limit of the runner, else of the sandbox ; without either the runtime has the word.
        assert_eq!(said("heap", &resources), said("runner", &resources));
        assert_eq!(said("heap", &memory(512)), said("sandbox", &memory(512)));
        let heap = said("heap", &Resources::default()).expect("memory");
        assert!(heap.contains("JavaScript heap out of memory. Give it more"), "{heap}");
        assert!(said("sandbox", &Resources::default()).expect("memory").contains("was used up"));
        // A runner which ended for another reason did not run out of memory.
        assert_eq!((said("", &resources), said("crash", &resources)), (None, None));
        for (mb, text) in [(512, "512 MB"), (1024, "1 GB"), (1280, "1.25 GB"), (1500, "1500 MB"), (16384, "16 GB")] {
            assert_eq!(shown(mb), text);
        }
    }
}
