//! What the sandboxes of an account may take of the server, as the account says it in its Sandbox Settings, for every
//! runtime (`settings.sandbox.resources`), for one of them (`resources` beside its version and its Dockerfile) and for a
//! group of separate sandboxes (`separateSandboxSettings.resources`).
//!
//! ```json
//! "resources": { "memoryMb": 1024, "processors": 1.5, "runners": 4, "runnerMemoryMb": 256, "sharedMemoryMb": 1024 }
//! ```
//!
//! - `memoryMb` : the most memory of one sandbox, all of its runners together. 0 : no limit.
//! - `processors` : the most processors of one sandbox (`1.5` is one and a half). 0 : no limit.
//! - `runners` : the most runners one sandbox opens. 0 : automatic, as many as the server has cores and the limits above
//!   have room for.
//! - `runnerMemoryMb` : the most memory of one runner. 0 : as much as its sandbox has.
//! - `sharedMemoryMb` : the shared memory of one sandbox (`/dev/shm`), which a browser needs. 0 : the 64 MB of Docker.
//!
//! What is left out, or `null`, is said by the level above : a group by its runtime, a runtime by what the account says for
//! every one. What no level says is held to nothing. A sandbox never has less than its runtime needs
//! ([`Resources::within`]).
//!
//! The sandboxes read them at every run : a change gives each of them its place to a new one, and no request fails for it
//! (`am_sandbox::Sandboxes`).

use am_sandbox::{Needs, Resources, Runtime};
use am_value::js::value::as_number;
use bson::{Bson, Document, doc};

use crate::app::App;

/// The key the resources are stored under.
pub const KEY: &str = "resources";

/// How long what is told of the runners which ran out of memory is kept.
const TOLD_SECONDS: u64 = 7 * 24 * 60 * 60;

/// One of the resources.
struct Field {
    name: &'static str,
    /// The least and the most it can be, besides 0.
    range: std::ops::RangeInclusive<f64>,
    is_whole: bool,
    /// What a person calls it, in the middle of a sentence.
    label: &'static str,
    /// What a person is told of a value it can not have.
    refused: &'static str,
}

const FIELDS: [Field; 5] = [
    Field {
        name: "memoryMb",
        range: 128.0..=1_048_576.0,
        is_whole: true,
        label: "memory of its sandboxes",
        refused: "The memory of a sandbox (memoryMb) is a whole number of MB from 128 : 0 for no limit.",
    },
    Field {
        name: "processors",
        range: 0.1..=1024.0,
        is_whole: false,
        label: "number of processors",
        refused: "The processors of a sandbox (processors) are a number from 0.1, where 1.5 is one and a half : 0 for no limit.",
    },
    Field {
        name: "runners",
        range: 1.0..=256.0,
        is_whole: true,
        label: "number of runners",
        refused: "The runners of a sandbox (runners) are a whole number from 1 to 256 : 0 for automatic.",
    },
    Field {
        name: "runnerMemoryMb",
        range: 64.0..=1_048_576.0,
        is_whole: true,
        label: "memory of a runner",
        refused: "The memory of a runner (runnerMemoryMb) is a whole number of MB from 64 : 0 for as much as its sandbox has.",
    },
    Field {
        name: "sharedMemoryMb",
        range: 16.0..=65_536.0,
        is_whole: true,
        label: "shared memory",
        refused: "The shared memory of a sandbox (sharedMemoryMb) is a whole number of MB from 16 to 65536 : 0 for the 64 MB of Docker.",
    },
];

impl Field {
    /// The value, when it can be one : 0, or a number of the range.
    fn read(&self, value: &Bson) -> Option<f64> {
        as_number(value)
            .filter(|number| *number == 0.0 || self.range.contains(number))
            .filter(|number| !self.is_whole || number.fract() == 0.0)
    }
}

/// Whether a value says nothing.
fn is_silent(value: &Bson) -> bool {
    matches!(value, Bson::Null | Bson::Undefined)
}

/// What one level of the settings says of the resources, in the order of [`FIELDS`]. `None` : nothing, the level above says
/// it. 0 : nothing holds the sandboxes to anything, whatever the level above says.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Said([Option<f64>; FIELDS.len()]);

impl Said {
    /// The resources stored settings say (`stored` : the ones of an account, a runtime or a group). What can not be one says
    /// nothing : it is refused when it is saved ([`refusal`]).
    #[must_use]
    pub fn read(stored: &Document) -> Self {
        let Ok(said) = stored.get_document(KEY) else { return Self::default() };
        Self(FIELDS.each_ref().map(|field| said.get(field.name).and_then(|value| field.read(value))))
    }

    /// Whether nothing is said.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.iter().all(Option::is_none)
    }

    /// What this says, and what `other` says of the rest.
    #[must_use]
    pub fn or(self, other: &Self) -> Self {
        let mut said = self;
        for (value, others) in said.0.iter_mut().zip(other.0) {
            *value = value.or(others);
        }
        said
    }

    /// The resources with what this level says over them.
    #[must_use]
    pub fn over(&self, mut resources: Resources) -> Resources {
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a whole number of the range")]
        let whole = |value: f64| (value > 0.0).then_some(value as u32);
        let [memory, processors, runners, runner_memory, shared_memory] = self.0;
        if let Some(value) = memory {
            resources.memory_mb = whole(value);
        }
        if let Some(value) = processors {
            resources.processors = Some(value).filter(|value| *value > 0.0);
        }
        if let Some(value) = runners {
            resources.runners = whole(value);
        }
        if let Some(value) = runner_memory {
            resources.runner_memory_mb = whole(value);
        }
        if let Some(value) = shared_memory {
            resources.shared_memory_mb = whole(value);
        }
        resources
    }

    /// What is said as settings store it.
    #[must_use]
    pub fn written(&self) -> Document {
        let mut said = Document::new();
        for (field, value) in FIELDS.iter().zip(self.0) {
            if let Some(value) = value {
                #[expect(clippy::cast_possible_truncation, reason = "a whole number of the range")]
                said.insert(field.name, if field.is_whole { Bson::Int64(value as i64) } else { Bson::Double(value) });
            }
        }
        said
    }

    /// Where this and `other` say another value of the same resource, what the other one says in words : `256 as the memory
    /// of a runner`. `None` when nothing differs.
    #[must_use]
    pub fn conflict(&self, other: &Self) -> Option<String> {
        FIELDS.iter().zip(self.0.iter().zip(other.0)).find_map(|(field, (mine, theirs))| {
            let (mine, theirs) = ((*mine)?, theirs?);
            ((mine - theirs).abs() > f64::EPSILON).then(|| format!("another {} ({theirs})", field.label))
        })
    }
}

/// The resources of the sandboxes of a runtime of an account : what it says for the runtime (`own`), over what it says for
/// every runtime (`every` : `settings.sandbox`), as the runtime can run in them.
#[must_use]
pub fn of_runtime(every: Option<&Document>, own: Option<&Document>, runtime: &dyn Runtime) -> Resources {
    let every = every.map(Said::read).unwrap_or_default().over(Resources::default());
    own.map(Said::read).unwrap_or_default().over(every).within(runtime.needs())
}

/// Why the resources of stored settings can not be saved, in the words of a person. `runtime` : the one they are of, `None`
/// for the ones of every runtime. `None` for settings which say none, and for resources which can be.
#[must_use]
pub fn refusal(runtime: Option<&dyn Runtime>, stored: &Document) -> Option<String> {
    let said = stored.get(KEY).filter(|said| !is_silent(said))?;
    let names = || FIELDS.each_ref().map(|field| field.name).join(", ");
    let Bson::Document(said) = said else {
        return Some(format!(
            "The resources of the sandboxes are an object, with a number for each of them : {}.",
            names()
        ));
    };
    for (name, value) in said {
        let Some(field) = FIELDS.iter().find(|field| field.name == name) else {
            return Some(format!("'{name}' is no resource of a sandbox : {}.", names()));
        };
        if !is_silent(value) && field.read(value).is_none() {
            return Some(field.refused.to_owned());
        }
    }
    let read = Said::read(stored).over(Resources::default());
    if let (Some(runner), Some(sandbox)) = (read.runner_memory_mb, read.memory_mb)
        && runner > sandbox
    {
        return Some(format!("A runner can not have more memory ({runner} MB) than its sandbox ({sandbox} MB)."));
    }
    let runtime = runtime?;
    let (label, needs) = (runtime.label(), runtime.needs());
    if let Some(mb) = read.memory_mb.filter(|mb| *mb < needs.sandbox) {
        return Some(format!("A sandbox of {label} needs {} MB of memory at the least, not {mb}.", needs.sandbox));
    }
    if let Some(mb) = read.runner_memory_mb.filter(|mb| *mb < needs.runner) {
        return Some(format!("A runner of {label} needs {} MB of memory at the least, not {mb}.", needs.runner));
    }
    None
}

/// Settings of the sandboxes without what they say of the resources, at every level : what the sandboxes are made of. The
/// settings of a runtime which said nothing else are none.
pub fn forget(sandbox: &mut Document) {
    sandbox.remove(KEY);
    let Ok(environments) = sandbox.get_document_mut("environments") else { return };
    for (_, environment) in environments.iter_mut() {
        let Bson::Document(environment) = environment else { continue };
        environment.remove(KEY);
        let Ok(runtimes) = environment.get_document_mut("runtimes") else { continue };
        let names: Vec<String> = runtimes.keys().cloned().collect();
        for name in names {
            let Ok(of_runtime) = runtimes.get_document_mut(&name) else { continue };
            if of_runtime.remove(KEY).is_some()
                && of_runtime.values().all(|value| is_silent(value) || value.as_str().is_some_and(str::is_empty))
            {
                runtimes.remove(&name);
            }
        }
        if runtimes.is_empty() {
            environment.remove("runtimes");
        }
    }
}

/// What a runtime needs, as the admin panel is told it : a sandbox is offered no less.
#[must_use]
pub fn offered(needs: Needs) -> Document {
    doc! {
        "memoryMb": i64::from(needs.sandbox),
        "runnerMemoryMb": i64::from(needs.runner),
        // The room one runner is counted with while their number is automatic.
        "eachMb": i64::from(needs.each),
    }
}

/// Resources as the admin panel shows them : `null` for what nothing holds.
#[must_use]
pub fn shown(resources: &Resources) -> Document {
    let number = |value: Option<u32>| value.map_or(Bson::Null, |value| Bson::Int64(i64::from(value)));
    doc! {
        "memoryMb": number(resources.memory_mb),
        "processors": resources.processors.map_or(Bson::Null, Bson::Double),
        "runners": number(resources.runners),
        "runnerMemoryMb": number(resources.runner_memory_mb),
        "sharedMemoryMb": number(resources.shared_memory_mb),
    }
}

/// What a sandbox takes, as the admin panel shows it : its memory in MB (now, the most at a time), the processors it takes
/// now, how many of its runners ended because of memory. Without what its server could not say.
#[must_use]
pub fn taken(sandbox: &am_sandbox::SandboxInfo) -> Document {
    let mut taken = Document::new();
    let mb = |bytes: u64| i64::try_from(bytes.div_ceil(1024 * 1024)).unwrap_or(i64::MAX);
    if let Some(usage) = &sandbox.usage {
        if let Some(memory) = usage.memory {
            taken.insert("memoryMb", mb(memory.now));
            taken.insert("peakMb", mb(memory.peak));
        }
        taken.insert("outOfMemory", i64::try_from(usage.full).unwrap_or(i64::MAX));
    }
    if let Some(processors) = sandbox.processors {
        taken.insert("processors", (processors * 100.0).round() / 100.0);
    }
    taken
}

// ───────────────────────────────────────────────── out of memory ─────────────────────────────────────────────────────
//
// How often the code of an environment ran out of memory, and when last, by server : who sets the limits sees which of
// them is too low. Kept for a week on the Redis of the installation.

/// The key of what is told of an environment of an account : a field per server.
fn told_key(account: &str, environment: &str) -> String {
    format!("AM:important:sandbox-out-of-memory:{account}|{environment}")
}

/// Keeps that code of an environment of an account (its id, the key of the environment) ran out of memory here (`why` : in
/// the words of its error). In the background : the request is answered meanwhile.
pub(crate) fn ran_out(app: &std::sync::Arc<App>, account: &str, environment: &str, why: &am_sandbox::OutOfMemory) {
    // (An agent runs code in the runner of its sandbox : the one which ends is seen by its server.)
    if app.agent.is_some() {
        return;
    }
    let (app, key, why) = (std::sync::Arc::clone(app), told_key(account, environment), why.to_string());
    tokio::spawn(async move {
        let before =
            crate::kv::field(&app, &key, &app.server.id).await.and_then(|told| match am_value::json::parse(&told) {
                Ok(Bson::Document(told)) => told.get("times").and_then(as_number),
                _ => None,
            });
        let told = doc! { "times": before.unwrap_or(0.0) + 1.0, "at": crate::instance::now_millis(), "why": why };
        crate::kv::set_field(&app, &key, &app.server.id, &am_value::json::document_to_string(&told), TOLD_SECONDS)
            .await;
    });
}

/// How often the code of an environment of an account ran out of memory in the last week, by server : `{ times, at, why }`.
pub async fn told_of(app: &App, account: &str, environment: &str) -> Document {
    let fields = crate::kv::fields(app, &told_key(account, environment)).await;
    fields
        .into_iter()
        .filter_map(|(server, text)| match am_value::json::parse(&text) {
            Ok(Bson::Document(told)) => Some((server, Bson::Document(told))),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use am_sandbox::Runtimes;

    use super::*;

    fn runtime(name: &str) -> std::sync::Arc<dyn Runtime> {
        std::sync::Arc::clone(Runtimes::built_in().get(name).unwrap_or_else(|| panic!("{name}")))
    }

    fn of(every: Document, own: Document, name: &str) -> Resources {
        of_runtime(Some(&doc! { KEY: every }), Some(&doc! { KEY: own }), runtime(name).as_ref())
    }

    #[test]
    fn a_runtime_has_what_it_says_over_what_every_runtime_has() {
        let every = doc! { "memoryMb": 1024, "processors": 2, "runners": 3 };
        let node = of(every.clone(), doc! {}, "node");
        assert_eq!((node.memory_mb, node.processors, node.runners), (Some(1024), Some(2.0), Some(3)));
        assert_eq!((node.runner_memory_mb, node.shared_memory_mb), (None, None));
        // Each for itself : `null` and nothing are the level above, 0 is no limit whatever that says.
        let own = doc! { "memoryMb": 4096, "processors": 0, "runners": Bson::Null, "runnerMemoryMb": 512.0 };
        let bun = of(every, own, "bun");
        assert_eq!((bun.memory_mb, bun.processors, bun.runners), (Some(4096), None, Some(3)));
        assert_eq!(bun.runner_memory_mb, Some(512));
        // Nothing said at all, and settings which are none.
        assert!(of_runtime(None, None, runtime("node").as_ref()).is_empty());
        for broken in [doc! { "memoryMb": "much", "processors": -1, "runners": 2.5 }, doc! { "memoryMb": 5 }] {
            assert!(of(broken.clone(), doc! {}, "node").is_empty(), "{broken}");
        }
        assert!(Said::read(&doc! { KEY: [512] }).is_empty());
    }

    #[test]
    fn no_runtime_gets_less_than_it_needs() {
        for runtime in Runtimes::built_in().all() {
            let needs = runtime.needs();
            let small =
                of_runtime(Some(&doc! { KEY: { "memoryMb": 128, "runnerMemoryMb": 64 } }), None, runtime.as_ref());
            assert_eq!(small.memory_mb, Some(needs.sandbox), "{}", runtime.name());
            assert_eq!(small.runner_memory_mb, Some(needs.runner), "{}", runtime.name());
        }
    }

    #[test]
    fn resources_which_can_not_be_are_refused_in_words() {
        let node = runtime("node");
        let refused = |resources: Bson| refusal(Some(node.as_ref()), &doc! { KEY: resources });
        assert_eq!(refusal(None, &doc! {}), None);
        assert_eq!(refused(Bson::Null), None);
        for fine in [
            doc! {},
            doc! { "memoryMb": 0, "processors": 0, "runners": 0, "runnerMemoryMb": 0, "sharedMemoryMb": 0 },
            doc! { "memoryMb": 512, "processors": 0.5, "runners": 24, "runnerMemoryMb": 256, "sharedMemoryMb": 1024 },
            doc! { "memoryMb": Bson::Null, "runnerMemoryMb": 4096_i64 },
        ] {
            assert_eq!(refused(Bson::Document(fine.clone())), None, "{fine}");
        }
        for (resources, said) in [
            (bson::bson!(512), "are an object"),
            (bson::bson!({ "memory": 512 }), "'memory' is no resource of a sandbox : memoryMb, processors"),
            (bson::bson!({ "memoryMb": 64 }), "a whole number of MB from 128 : 0 for no limit"),
            (bson::bson!({ "memoryMb": 512.5 }), "a whole number of MB"),
            (bson::bson!({ "memoryMb": "512" }), "a whole number of MB"),
            (bson::bson!({ "processors": 0.05 }), "from 0.1"),
            (bson::bson!({ "processors": "all" }), "from 0.1"),
            (bson::bson!({ "runners": 1000 }), "from 1 to 256"),
            (bson::bson!({ "runnerMemoryMb": -1 }), "from 64"),
            (bson::bson!({ "sharedMemoryMb": 8 }), "from 16"),
            (
                bson::bson!({ "memoryMb": 512, "runnerMemoryMb": 1024 }),
                "more memory (1024 MB) than its sandbox (512 MB)",
            ),
            (bson::bson!({ "runnerMemoryMb": 64 }), "A runner of Node.js needs 96 MB"),
        ] {
            let why = refused(resources.clone()).unwrap_or_default();
            assert!(why.contains(said), "{resources} : {why}");
        }
        // What is too little for one runtime is said of it ; for every runtime it is raised for the ones which need more.
        assert_eq!(refusal(None, &doc! { KEY: { "runnerMemoryMb": 64 } }), None);
    }

    #[test]
    fn a_group_says_them_together_and_tells_where_two_of_its_apis_differ() {
        let one = Said::read(&doc! { KEY: { "memoryMb": 2048, "processors": 1.5 } });
        let two = Said::read(&doc! { KEY: { "memoryMb": 1024, "sharedMemoryMb": 1024 } });
        let together = one.or(&two);
        assert_eq!(together.written(), doc! { "memoryMb": 2048_i64, "processors": 1.5, "sharedMemoryMb": 1024_i64 });
        assert_eq!(Said::read(&doc! { KEY: together.written() }), together, "as it was written");
        assert_eq!(one.conflict(&two).as_deref(), Some("another memory of its sandboxes (1024)"));
        let same = Said::read(&doc! { KEY: { "memoryMb": 2048, "runners": 1 } });
        assert_eq!((one.conflict(&same), one.conflict(&Said::default())), (None, None));
    }

    #[test]
    fn settings_without_their_resources_are_what_the_sandboxes_are_made_of() {
        let mut sandbox = doc! {
            "resources": { "memoryMb": 512 }, "sandboxCount": 2,
            "environments": {
                "javascript": {
                    "runtime": "node", "version": "22", "resources": { "processors": 1 },
                    "runtimes": {
                        "bun": { "version": "", "dockerfile": "", "resources": { "memoryMb": 256 } },
                        "deno": { "version": "2.9.9", "resources": { "memoryMb": 256 } },
                    },
                },
                "other": { "runtime": "node", "runtimes": { "bun": { "version": "", "resources": {} } } },
            },
        };
        forget(&mut sandbox);
        assert_eq!(
            sandbox,
            doc! {
                "sandboxCount": 2,
                "environments": {
                    "javascript": { "runtime": "node", "version": "22", "runtimes": { "deno": { "version": "2.9.9" } } },
                    "other": { "runtime": "node" },
                },
            }
        );
        let mut nothing = doc! { "environments": "none" };
        forget(&mut nothing);
        assert_eq!(nothing, doc! { "environments": "none" });
    }
}
