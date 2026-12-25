//! The environments the code of an account runs in, as its settings say (`settings.sandbox`).
//!
//! An account has the settings of each family of languages it uses (`environments.<family>` : the runtime code of the
//! family runs on when it names none, the packages of the registry of the family, and the version and Dockerfile of
//! that runtime), and one environment per group of separate sandboxes its custom APIs name
//! (`separateSandboxSettings`). A family with several runtimes (TypeScript runs on Node.js, Bun and Deno) keeps the
//! version and Dockerfile of each of its other runtimes (and what code may do on Deno : [`crate::sandbox_permissions`])
//! under `runtimes` : every piece of code says which runtime
//! runs it (`codeRuntime`), so one account can run code on all of them at once, each in sandboxes of its own.
//! The packages are the ones of the family : whatever runtime runs the code, it finds them.
//!
//! What a sandbox may take of its server (memory, processors, how many runners) is said for every runtime (`resources`), and
//! for one of them beside its version ([`crate::sandbox_resources`]).
//!
//! What the settings do not say is the default : the default runtime of the family in its default version, without
//! packages. An account of api_maker_be keeps its packages of JavaScript in `dependencies.nodeJS` : they are read when
//! the account names no environment of JavaScript yet.
//!
//! How many sandboxes an environment has at a time on a server, and how long one nothing used stays there, are said
//! for every server (`sandboxCount` : 0 automatic, one sandbox whose runners grow to the cores of the server ;
//! `removeSandboxInactiveSinceMinutes` : 0 never, nothing for the time of the installation) and for one server
//! (`servers`, by the id of the server).
//!
//! ```json
//! "sandbox": {
//!   "sandboxCount": 0,
//!   "removeSandboxInactiveSinceMinutes": 30,
//!   "servers": [{ "server": "machine-2:48246", "name": "server2", "sandboxCount": 6, "removeSandboxInactiveSinceMinutes": 0 }],
//!   "automaticSandboxRestartInSeconds": 3600,
//!   "resources": { "memoryMb": 1024, "processors": 2 },
//!   "environments": {
//!     "javascript": { "runtime": "node", "version": "24", "packages": [{ "name": "lodash", "version": "4.17.21", "active": true }],
//!                     "dockerfile": "",
//!                     "runtimes": { "bun": { "version": "1.3", "dockerfile": "" },
//!                                   "deno": { "version": "2.9.9", "permissions": { "net": ["api.stripe.com"], "run": false },
//!                                             "resources": { "memoryMb": 4096 } } } }
//!   }
//! }
//! ```
//!
//! An image is downloaded and built only for an environment code of the account runs in ([`environments_of_code`]) :
//! in the background once the settings are saved, on every server, or when its code first runs. The settings of a
//! runtime no code runs on make no image. What each build said is kept for the admin panel ([`Board`]).

use std::sync::{Arc, Weak};
use std::time::Duration;

use am_sandbox::permissions::{Kind, Permissions};
use am_sandbox::{Account, Environment, Family, Package, Runtime};
use am_value::js::value::{as_number, id_text, is_truthy, to_text};
use bson::{Bson, Document, doc};

use crate::app::{App, collection};
use crate::consts::{header, status};
use crate::error::Thrown;
use crate::{sandbox_functions, sandbox_permissions, sandbox_resources};

/// How long what a build said is kept.
const BUILD_SECONDS: u64 = 30 * 24 * 60 * 60;
/// The key the builds of an environment of an account are kept under : a field per server.
fn build_key(account: &str, environment: &str) -> String {
    format!("AM:important:sandbox-build:{account}|{environment}")
}

/// The settings of the sandboxes of an account (`settings.sandbox`).
fn sandbox_settings(user: &Document) -> Option<&Document> {
    user.get_document("settings").ok().and_then(|settings| settings.get_document("sandbox").ok())
}

/// The packages of a stored list : the ones in use (`active` not `false`), with a name.
fn packages_of(list: Option<&Bson>, active_by_default: bool) -> Vec<Package> {
    let Some(Bson::Array(list)) = list else { return Vec::new() };
    list.iter()
        .filter_map(Bson::as_document)
        .filter(|package| match package.get("active") {
            None | Some(Bson::Null | Bson::Undefined) => active_by_default,
            Some(active) => is_truthy(active),
        })
        .map(|package| {
            let text = |name: &str| package.get(name).filter(|value| is_truthy(value)).map(to_text).unwrap_or_default();
            Package::new(&text("name"), &text("version"))
        })
        .filter(|package| !package.name.is_empty())
        .collect()
}

/// The text of a stored field, trimmed : `None` when it is empty.
fn text_of(document: &Document, name: &str) -> Option<String> {
    document
        .get(name)
        .filter(|value| is_truthy(value))
        .map(to_text)
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

/// The settings of a family of languages of an account as they are stored (`environments.<family>`).
fn stored_of(user: &Document, family: Family) -> Option<&Document> {
    sandbox_settings(user)?.get_document("environments").ok()?.get_document(family.name()).ok()
}

/// The runtime code of a family of an account runs on when it names none : the one its settings name, when it is one
/// of the family, else the default one of the family.
#[must_use]
pub fn default_runtime_of<'a>(app: &'a App, user: &Document, family: Family) -> Option<&'a Arc<dyn Runtime>> {
    let named = stored_of(user, family).and_then(|stored| text_of(stored, "runtime"));
    app.sandboxes.runtimes().of_family(family, named.as_deref())
}

/// The runtime a piece of code of a family runs on : the one it names (`codeRuntime`), else the one of its family in
/// the settings of its account.
///
/// # Errors
///
/// In the words of a person : a runtime API Maker does not know, or one which runs another family of languages.
pub fn runtime_of<'a>(
    app: &'a App,
    user: &Document,
    family: Family,
    named: Option<&str>,
) -> Result<&'a Arc<dyn Runtime>, String> {
    let runtimes = app.sandboxes.runtimes();
    match named.map(str::trim).filter(|named| !named.is_empty()) {
        None => default_runtime_of(app, user, family)
            .ok_or_else(|| format!("No runtime of {} is installed on this server.", family.label())),
        Some(named) => match runtimes.get(&named.to_ascii_lowercase()) {
            Some(found) if found.family() == family => Ok(found),
            Some(found) => Err(format!(
                "{} runs {}, not {} : choose one of its runtimes ({}).",
                found.label(),
                found.family().label(),
                family.label(),
                names_of(runtimes, family)
            )),
            None => Err(format!(
                "'{named}' is no known runtime. The runtimes of {} : {}.",
                family.label(),
                names_of(runtimes, family)
            )),
        },
    }
}

/// The names of the runtimes of a family, as a person reads them : `node, bun, deno`.
fn names_of(runtimes: &am_sandbox::Runtimes, family: Family) -> String {
    runtimes
        .all()
        .iter()
        .filter(|runtime| runtime.family() == family)
        .map(|runtime| runtime.name())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The environment of a runtime of a family of an account as its settings say : the runtime `named`, when it is one
/// of the family, else the runtime the family runs on by default. `app` gives the runtimes.
///
/// The version and the Dockerfile are the ones the settings keep for that runtime (`runtimes.<name>`), else, for the
/// default runtime of the family, the ones of the family itself; the packages are the ones of the family for every
/// runtime of it. The resources are the ones the settings keep for the runtime, over the ones of every runtime.
#[must_use]
pub fn environment_of_runtime(app: &App, user: &Document, family: Family, named: Option<&str>) -> Option<Environment> {
    let runtimes = app.sandboxes.runtimes();
    let stored = stored_of(user, family);
    let default = runtimes.of_family(family, stored.and_then(|stored| text_of(stored, "runtime")).as_deref())?;
    let runtime = named
        .map(|named| named.trim().to_ascii_lowercase())
        .and_then(|named| runtimes.get(&named))
        .filter(|runtime| runtime.family() == family)
        .unwrap_or(default);
    let mut environment = Environment::plain(Arc::clone(runtime));
    let mut of_its_own = None;
    match stored {
        Some(stored) => {
            let own = stored.get_document("runtimes").ok().and_then(|each| each.get_document(runtime.name()).ok());
            // The family itself holds what its default runtime needs, unless that runtime has settings of its own.
            let of_runtime = own.or_else(|| (runtime.name() == default.name()).then_some(stored));
            of_its_own = of_runtime;
            if let Some(of_runtime) = of_runtime {
                environment.version = text_of(of_runtime, "version").unwrap_or_default();
                environment.dockerfile = text_of(of_runtime, "dockerfile");
                if runtime.has_permissions() {
                    environment.permissions = sandbox_permissions::read(of_runtime);
                }
            }
            environment.packages = packages_of(stored.get("packages"), true);
        }
        // An account of api_maker_be : its packages of JavaScript are a list of their own.
        None if family == Family::JavaScript => {
            let legacy = sandbox_settings(user)
                .and_then(|sandbox| sandbox.get_document("dependencies").ok())
                .and_then(|dependencies| dependencies.get("nodeJS"));
            environment.packages = packages_of(legacy, false);
        }
        None => {}
    }
    environment.resources =
        sandbox_resources::of_runtime(sandbox_settings(user), of_its_own, environment.runtime.as_ref());
    Some(environment)
}

/// The environment code of a family of an account runs in when it names no runtime ([`environment_of_runtime`]).
#[must_use]
pub fn environment_of_family(app: &App, user: &Document, family: Family) -> Option<Environment> {
    environment_of_runtime(app, user, family, None)
}

/// The group of separate sandboxes a piece of code names (`separateSandboxSettings.enableSeparateSandboxForThis`).
#[must_use]
pub fn group_of(separate: Option<&Document>) -> Option<String> {
    separate.and_then(|separate| text_of(separate, "enableSeparateSandboxForThis"))
}

/// The runtime the settings of a group of separate sandboxes name (`runtime`), when it is one of the family of the
/// code : the sandboxes of the group run it. `None` when they name none, or one which is none of the family (that is
/// refused when the code is saved, [`refuse_separate`]).
fn runtime_of_group<'a>(
    runtimes: &'a am_sandbox::Runtimes,
    family: Family,
    separate: &Document,
) -> Option<&'a Arc<dyn Runtime>> {
    let named = text_of(separate, "runtime")?;
    runtimes.get(&named.to_ascii_lowercase()).filter(|found| found.family() == family)
}

/// The environment a piece of code runs in : the one of its runtime (`runtime`, the `codeRuntime` of the code, else
/// the runtime of its family), or, for code which names a group of separate sandboxes, the environment of that group :
/// the runtime the group names (else the one of the code) with the version and the Dockerfile the account keeps for
/// that runtime, and what the group says of its version, Dockerfile and packages (the packages of the account too
/// when it says so). `separate` : the settings of the group, as its custom APIs say them together
/// ([`group_settings`]).
///
/// # Errors
///
/// When the family has no runtime here, and a runtime the code names which is none of its family.
pub fn environment_of(
    app: &App,
    user: &Document,
    family: Family,
    runtime: Option<&str>,
    separate: Option<&Document>,
) -> Result<Environment, Thrown> {
    let of_code = runtime_of(app, user, family, runtime).map_err(Thrown::bad_request)?;
    let group = group_of(separate).zip(separate);
    // The sandboxes of a group run the runtime the group names : with what the account keeps for that runtime, never
    // with the version or the Dockerfile of another runtime of the family (Bun in the version of Node.js).
    let runtime = group
        .as_ref()
        .and_then(|(_, separate)| runtime_of_group(app.sandboxes.runtimes(), family, separate))
        .unwrap_or(of_code);
    let Some(environment) = environment_of_runtime(app, user, family, Some(runtime.name())) else {
        return Err(Thrown::exception(format!("No runtime of {} is installed on this server.", family.label())));
    };
    let Some((group, separate)) = group else { return Ok(environment) };
    Ok(of_group(environment, &group, separate, app.sandboxes.runtimes()))
}

/// The keys of `separateSandboxSettings` which only say something of the sandboxes of a group : named without a
/// group, they would change nothing. The others (`dockerFileOfSandbox`, `packages`, `autoRestart`) were kept by API
/// Maker 3 while the group was emptied to turn the sandboxes of the group off : they stay accepted without one.
const ONLY_OF_A_GROUP: [&str; 5] =
    ["runtime", "version", "sandboxCount", sandbox_permissions::KEY, sandbox_resources::KEY];

/// The most sandboxes of a group (`sandboxCount`) : as many as an account may have of an environment.
const MOST_SANDBOXES: f64 = 50.0;

/// The fewest seconds a sandbox of a group runs before a new one takes its place (`autoRestart`), as for the sandboxes
/// of an account (`automaticSandboxRestartInSeconds`) : a restart costs the start of a sandbox.
const MOST_OFTEN_RESTARTED: f64 = 60.0;

/// Why the separate sandboxes a piece of code names (`separateSandboxSettings`) can not be made, in the words of a
/// person : a runtime API Maker does not know or which runs another family of languages, a version which is no tag of
/// the image of the runtime or which is older than API Maker runs it in ([`Runtime::refuse_version`]), a package which
/// is none of the registry of the runtime, a Dockerfile which can not be one, a sandbox count which is no whole number
/// from 1 to 50, a restart which is no number of seconds, resources which can not be ; and a runtime, a version, a
/// sandbox count or resources named without a group, which would change nothing. `group` : the settings of the group as
/// its custom APIs say them together with these ([`group_settings`]) : the version and the packages are the ones of the
/// runtime the group runs, which another API of the group may name. `None` for sandboxes which can be made, and for code
/// which names none.
#[must_use]
pub fn refuse_separate(
    app: &App,
    user: &Document,
    family: Family,
    runtime: Option<&str>,
    separate: Option<&Document>,
    group: Option<&Document>,
) -> Option<String> {
    let separate = separate?;
    let runtimes = app.sandboxes.runtimes();
    if group_of(Some(separate)).is_none() {
        let named = ONLY_OF_A_GROUP.iter().find(|key| separate.get(**key).is_some_and(is_truthy))?;
        return Some(format!(
            "separateSandboxSettings names its {named} but no group : name the group of its sandboxes in enableSeparateSandboxForThis, or remove {named} (the runtime of the code is chosen in the title bar of its editor)."
        ));
    }
    if let Some(named) = text_of(separate, "runtime") {
        match runtimes.get(&named.to_ascii_lowercase()) {
            Some(found) if found.family() == family => {}
            Some(found) => {
                return Some(format!(
                    "{} runs {}, not {} : choose one of its runtimes ({}).",
                    found.label(),
                    found.family().label(),
                    family.label(),
                    names_of(runtimes, family)
                ));
            }
            None => {
                return Some(format!(
                    "'{named}' is no known runtime. The runtimes of {} : {}.",
                    family.label(),
                    names_of(runtimes, family)
                ));
            }
        }
    }
    if let Some(count) = separate.get("sandboxCount").filter(|count| !matches!(count, Bson::Null | Bson::Undefined))
        && !as_number(count).is_some_and(|count| count.fract() == 0.0 && (1.0..=MOST_SANDBOXES).contains(&count))
    {
        return Some(
            "The sandbox count of a group is the most sandboxes of the group at a time : a whole number from 1 to 50."
                .to_owned(),
        );
    }
    if let Some(seconds) = separate
        .get_document("autoRestart")
        .ok()
        .and_then(|restart| restart.get("afterTheseMuchSeconds"))
        .filter(|seconds| !matches!(seconds, Bson::Null | Bson::Undefined))
    {
        match as_number(seconds).filter(|seconds| seconds.is_finite() && *seconds >= 0.0) {
            // As the restart of the sandboxes of an account (`automaticSandboxRestartInSeconds`).
            Some(seconds) if seconds > 0.0 && seconds < MOST_OFTEN_RESTARTED => {
                return Some(format!(
                    "Minimum value of 'autoRestart.afterTheseMuchSeconds' can be {MOST_OFTEN_RESTARTED} (0 : never)."
                ));
            }
            Some(_) => {}
            None => {
                return Some(
                    "autoRestart.afterTheseMuchSeconds is how long a sandbox of the group runs before a new one takes its place : a number of seconds (0 : never)."
                        .to_owned(),
                );
            }
        }
    }
    let environment = environment_of(app, user, family, runtime, Some(group.unwrap_or(separate))).ok()?;
    let label = environment.runtime.label();
    if let Some(version) = text_of(separate, "version")
        && let Some(refused) = environment.runtime.refuse_version(&version)
    {
        return Some(refused);
    }
    let own = separate.get_document("packages").ok().and_then(|packages| packages.get("sandboxPackages"));
    if let Some(refused) = packages_of(own, true).iter().find_map(|package| environment.runtime.refuse_package(package))
    {
        return Some(format!("{label} : {refused}"));
    }
    if let Some(refused) = sandbox_permissions::refusal(environment.runtime.as_ref(), separate) {
        return Some(refused);
    }
    if let Some(refused) = sandbox_resources::refusal(Some(environment.runtime.as_ref()), separate) {
        return Some(refused);
    }
    let dockerfile = text_of(separate, "dockerFileOfSandbox")?;
    Environment::refuse_dockerfile(&dockerfile).map(|refused| format!("dockerFileOfSandbox : {refused}"))
}

/// The environment of a group of separate sandboxes : the one of the runtime of the group as the settings of the
/// account have it (`environment`), with what the group says of its version, Dockerfile and packages (the packages of
/// the account too when it says so). What a group says of its permissions (Deno) wins over what the account says, kind
/// by kind, and so does what it says of its resources. Code of a group on another runtime has sandboxes of its own : the
/// key names the group and the runtime.
fn of_group(
    mut environment: Environment,
    group: &str,
    separate: &Document,
    runtimes: &am_sandbox::Runtimes,
) -> Environment {
    environment.key = group_key(group, environment.runtime.as_ref(), runtimes);
    if let Some(version) = text_of(separate, "version") {
        environment.version = version;
    }
    if let Some(dockerfile) = text_of(separate, "dockerFileOfSandbox") {
        environment.dockerfile = Some(dockerfile);
    }
    if environment.runtime.has_permissions() {
        environment.permissions = sandbox_permissions::read(separate).or(&environment.permissions);
    }
    environment.resources =
        sandbox_resources::Said::read(separate).over(environment.resources).within(environment.runtime.needs());
    let packages = separate.get_document("packages").ok();
    let all_of_account = packages.and_then(|packages| packages.get("allowAllPackagesOfAdmin")).is_some_and(is_truthy);
    let own = packages_of(packages.and_then(|packages| packages.get("sandboxPackages")), true);
    environment.packages = if all_of_account { environment.packages.into_iter().chain(own).collect() } else { own };
    // A package named twice is installed once, the last one wins.
    let mut seen = crate::FastMap::default();
    for (at, package) in environment.packages.iter().enumerate() {
        seen.insert(package.name.clone(), at);
    }
    let mut kept: Vec<(usize, Package)> = seen.into_values().map(|at| (at, environment.packages[at].clone())).collect();
    kept.sort_unstable_by_key(|(at, _)| *at);
    environment.packages = kept.into_iter().map(|(_, package)| package).collect();
    environment
}

/// What tells the sandboxes of a group of separate sandboxes apart : `group:<name>` for code on the default runtime
/// of JavaScript (what a group was before code named its runtime), `group:<name>:<runtime>` for any other runtime.
fn group_key(group: &str, runtime: &dyn Runtime, runtimes: &am_sandbox::Runtimes) -> String {
    let is_the_usual = runtimes.default_of(Family::JavaScript).is_some_and(|default| default.name() == runtime.name());
    if is_the_usual { format!("group:{group}") } else { format!("group:{group}:{}", runtime.name()) }
}

// ─────────────────────────────────────────── the custom APIs of a group ────────────────────────────────────────────
//
// Every custom API of an account which names the same group shares the sandboxes of the group : all their packages
// are in them, and what one API leaves in `g.shared` the others find there. So they share what the sandboxes are made
// of : the group is what its custom APIs say of it together.

/// The filter of the active custom APIs of an account which name a group of separate sandboxes. [`wanted_images`]
/// reads them with it too : both meet the same list in the cache of API Maker's own data.
fn named_groups(account: bson::oid::ObjectId) -> Document {
    doc! { "user": account, "active": true, "separateSandboxSettings.enableSeparateSandboxForThis": { "$exists": true } }
}

/// A custom API of a group, as the group is worked out of it.
#[derive(Debug, Clone, Copy)]
struct Member<'a> {
    /// The name of the API, for the words of a refusal.
    name: &'a str,
    /// The runtime its code runs on when its group names none : what the code names (`codeRuntime`), else the runtime
    /// of its family in the settings of its account. `None` for a runtime which is none of the family.
    runtime: Option<&'a str>,
    /// Its `separateSandboxSettings`.
    separate: &'a Document,
}

/// The packages of the settings of a group (`packages.sandboxPackages`) which are in use, each with its name trimmed.
fn own_packages(separate: &Document) -> Vec<(String, &Document)> {
    let list = separate
        .get_document("packages")
        .ok()
        .and_then(|packages| packages.get_array("sandboxPackages").ok())
        .map(Vec::as_slice)
        .unwrap_or_default();
    list.iter()
        .filter_map(Bson::as_document)
        .filter(|package| match package.get("active") {
            None | Some(Bson::Null | Bson::Undefined) => true,
            Some(active) => is_truthy(active),
        })
        .filter_map(|package| text_of(package, "name").map(|name| (name, package)))
        .collect()
}

/// Whether the settings of a group ask for the packages of the account too (`packages.allowAllPackagesOfAdmin`).
fn allows_packages_of_account(separate: &Document) -> bool {
    separate
        .get_document("packages")
        .ok()
        .and_then(|packages| packages.get("allowAllPackagesOfAdmin"))
        .is_some_and(is_truthy)
}

/// The sandbox count the settings of a group name (`sandboxCount`) : a number from 1 up.
fn count_of_group(separate: &Document) -> Option<f64> {
    separate.get("sandboxCount").and_then(as_number).filter(|count| count.is_finite() && *count >= 1.0)
}

/// The seconds after which a sandbox of a group gives its place to a new one (`autoRestart.afterTheseMuchSeconds`) :
/// a positive number. `0`, or nothing : never.
fn restart_of_group(separate: &Document) -> Option<f64> {
    separate
        .get_document("autoRestart")
        .ok()
        .and_then(|restart| restart.get("afterTheseMuchSeconds"))
        .and_then(as_number)
        .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
}

/// What the custom APIs of a group on one runtime say of it together (`members`, in the order they were made) : the
/// settings code of the group runs with. They share its sandboxes, so they share what the sandboxes are made of :
///
/// - `version`, `dockerFileOfSandbox`, `sandboxCount`, `autoRestart` : what the first of them which names one says
///   (saving an API of a group which names another value than one of the others is refused, [`refuse_conflict`]) ;
/// - `permissions` (Deno), `resources` : of each kind what the first of them says of it ;
/// - `packages.sandboxPackages` : the packages of all of them, a package once, in the version the first of them names ;
/// - `packages.allowAllPackagesOfAdmin` : the packages of the account too, as soon as one of them asks for them.
fn merged(group: &str, runtime: Option<&str>, members: &[Member<'_>]) -> Document {
    let mut merged = doc! { "enableSeparateSandboxForThis": group };
    if let Some(runtime) = runtime {
        merged.insert("runtime", runtime);
    }
    for key in ["version", "dockerFileOfSandbox"] {
        if let Some(value) = members.iter().find_map(|member| text_of(member.separate, key)) {
            merged.insert(key, value);
        }
    }
    if let Some(count) = members.iter().find_map(|member| count_of_group(member.separate)) {
        merged.insert("sandboxCount", count);
    }
    if let Some(seconds) = members.iter().find_map(|member| restart_of_group(member.separate)) {
        merged.insert("autoRestart", doc! { "afterTheseMuchSeconds": seconds });
    }
    let permissions = members
        .iter()
        .fold(Permissions::default(), |said, member| said.or(&sandbox_permissions::read(member.separate)));
    if !permissions.is_empty() {
        merged.insert(sandbox_permissions::KEY, sandbox_permissions::written(&permissions));
    }
    let resources = members.iter().fold(sandbox_resources::Said::default(), |said, member| {
        said.or(&sandbox_resources::Said::read(member.separate))
    });
    if !resources.is_empty() {
        merged.insert(sandbox_resources::KEY, resources.written());
    }
    let mut named = crate::FastSet::default();
    let mut packages = Vec::new();
    for member in members {
        for (name, package) in own_packages(member.separate) {
            if named.insert(name) {
                packages.push(Bson::Document(package.clone()));
            }
        }
    }
    let all = members.iter().any(|member| allows_packages_of_account(member.separate));
    merged.insert("packages", doc! { "allowAllPackagesOfAdmin": all, "sandboxPackages": packages });
    merged
}

/// The custom APIs of an account which name a group (`group`) in a family of languages (`family`), in the order they
/// were made, out of the ones which name a group (`stored`) : `saving`, the id of a custom API being saved, is left
/// out (its settings are the ones it is saved with now).
fn stored_members<'a>(
    app: &'a App,
    user: &Document,
    family: Family,
    group: &str,
    stored: &'a [Arc<Document>],
    saving: Option<&Bson>,
) -> Vec<Member<'a>> {
    let saving = saving.map(to_text);
    let mut apis: Vec<&Document> = stored
        .iter()
        .map(|api| &**api)
        .filter(|api| saving.as_ref().is_none_or(|saving| api.get("_id").map(to_text).as_ref() != Some(saving)))
        .filter(|api| Family::of_language(crate::code::language_of(api).as_deref()) == Some(family))
        .filter(|api| group_of(api.get_document("separateSandboxSettings").ok()).as_deref() == Some(group))
        .collect();
    apis.sort_by_key(|api| api.get_object_id("_id").ok());
    apis.into_iter()
        .filter_map(|api| {
            let separate = api.get_document("separateSandboxSettings").ok()?;
            let runtime = runtime_of(app, user, family, crate::code::runtime_of(api).as_deref())
                .ok()
                .map(|runtime| runtime.name());
            Some(Member { name: api.get_str("name").unwrap_or_default(), runtime, separate })
        })
        .collect()
}

/// The settings a piece of code of a group of separate sandboxes runs with : what the active custom APIs of its
/// account which name the group say of it together ([`merged`]), the ones whose code is in the family of languages of
/// the code and runs on the runtime the group runs on. `separate` and `runtime` are the settings of the code and the
/// runtime it names (`codeRuntime`) ; `saving` the id of a custom API which is being saved with them, whose stored
/// copy says what it said before. The code itself is one of the group when it is being saved, and when no stored API
/// is (code tried before it is saved). `None` for code which names no group : it runs with the settings it has.
///
/// # Errors
///
/// When MongoDB fails.
pub async fn group_settings(
    app: &App,
    user: &Document,
    family: Family,
    runtime: Option<&str>,
    separate: Option<&Document>,
    saving: Option<&Bson>,
) -> Result<Option<Document>, Thrown> {
    let (Some(group), Some(separate)) = (group_of(separate), separate) else { return Ok(None) };
    let stored = match user.get_object_id("_id") {
        Ok(account) => app.find(collection::CUSTOM_APIS, named_groups(account)).await?,
        Err(_) => Arc::default(),
    };
    Ok(Some(settings_of_group(app, user, family, (&group, runtime, separate), &stored, saving)))
}

/// [`group_settings`] out of the custom APIs which name a group (`stored`) : `code` is the group, the runtime and the
/// settings of the code.
fn settings_of_group(
    app: &App,
    user: &Document,
    family: Family,
    (group, runtime, separate): (&str, Option<&str>, &Document),
    stored: &[Arc<Document>],
    saving: Option<&Bson>,
) -> Document {
    let mut members = stored_members(app, user, family, group, stored, saving);
    let of_code = runtime_of(app, user, family, runtime).ok().map(|runtime| runtime.name());
    let own = Member { name: "", runtime: of_code, separate };
    if saving.is_some() || members.is_empty() {
        members.push(own);
    }
    // The runtime the group names : the first one its APIs name. Without one, an API runs on the runtime of its code,
    // and the APIs of the group on another runtime are in other sandboxes : they say nothing of these.
    let named = members.iter().find_map(|member| runtime_of_group(app.sandboxes.runtimes(), family, member.separate));
    let runtime = named.map(|named| named.name()).or(of_code);
    let on_it: Vec<Member<'_>> =
        members.into_iter().filter(|member| named.is_some() || member.runtime == runtime).collect();
    merged(group, runtime, &on_it)
}

/// Why a custom API can not be saved with these settings of its group (`separate` ; `runtime`, its `codeRuntime` ;
/// `saving`, its id when it is stored already) : another custom API of the group names another value of what the
/// sandboxes of the group are made of (their runtime, version, Dockerfile, sandbox count, restart, resources, or another
/// version of a package). The custom APIs of a group share its sandboxes : what they are made of is said once. `None` when
/// nothing differs, and for an API which names no group.
///
/// # Errors
///
/// When MongoDB fails.
pub async fn refuse_conflict(
    app: &App,
    user: &Document,
    family: Family,
    runtime: Option<&str>,
    separate: Option<&Document>,
    saving: Option<&Bson>,
) -> Result<Option<String>, Thrown> {
    let (Some(group), Some(separate)) = (group_of(separate), separate) else { return Ok(None) };
    let Ok(account) = user.get_object_id("_id") else { return Ok(None) };
    let stored = app.find(collection::CUSTOM_APIS, named_groups(account)).await?;
    let others = stored_members(app, user, family, &group, &stored, saving);
    Ok(conflict_of(app, user, family, (&group, runtime, separate), &others))
}

/// [`refuse_conflict`] among the other custom APIs of the group (`others`).
fn conflict_of(
    app: &App,
    user: &Document,
    family: Family,
    (group, runtime, separate): (&str, Option<&str>, &Document),
    others: &[Member<'_>],
) -> Option<String> {
    let runtimes = app.sandboxes.runtimes();
    let said = |other: &Member<'_>, what: String| {
        Some(format!(
            "The custom API '{}' of the group '{group}' names {what} : the custom APIs of a group share its sandboxes, and so what they are made of. Name it in one of them only, or the same in each.",
            other.name
        ))
    };
    let own = runtime_of_group(runtimes, family, separate);
    if let Some(own) = own
        && let Some((other, theirs)) = others.iter().find_map(|other| {
            runtime_of_group(runtimes, family, other.separate)
                .filter(|theirs| theirs.name() != own.name())
                .map(|theirs| (other, theirs))
        })
    {
        return said(other, format!("the runtime '{}'", theirs.name()));
    }
    // The other APIs whose code runs in the same sandboxes as this one.
    let named = own.or_else(|| others.iter().find_map(|other| runtime_of_group(runtimes, family, other.separate)));
    let of_code = runtime_of(app, user, family, runtime).ok().map(|runtime| runtime.name());
    let runtime = named.map(|named| named.name()).or(of_code);
    let sharing = others.iter().filter(|other| named.is_some() || other.runtime == runtime);
    for other in sharing {
        for key in ["version", "dockerFileOfSandbox"] {
            if let (Some(mine), Some(theirs)) = (text_of(separate, key), text_of(other.separate, key))
                && mine != theirs
            {
                let what =
                    if key == "version" { format!("the version '{theirs}'") } else { "another Dockerfile".to_owned() };
                return said(other, what);
            }
        }
        if let (Some(mine), Some(theirs)) = (count_of_group(separate), count_of_group(other.separate))
            && (mine - theirs).abs() > f64::EPSILON
        {
            return said(other, format!("the sandbox count {theirs}"));
        }
        if let (Some(mine), Some(theirs)) = (restart_of_group(separate), restart_of_group(other.separate))
            && (mine - theirs).abs() > f64::EPSILON
        {
            return said(other, format!("a restart after {theirs} seconds"));
        }
        let (mine, theirs) = (sandbox_permissions::read(separate), sandbox_permissions::read(other.separate));
        for kind in Kind::ALL {
            if let (Some(mine), Some(theirs)) = (mine.get(kind), theirs.get(kind))
                && !mine.is_same(theirs)
            {
                return said(other, format!("another permission of '{}' ({})", kind.name(), kind.label()));
            }
        }
        let resources = sandbox_resources::Said::read;
        if let Some(what) = resources(separate).conflict(&resources(other.separate)) {
            return said(other, what);
        }
        let versions: crate::FastMap<String, String> = own_packages(other.separate)
            .into_iter()
            .map(|(name, package)| (name, text_of(package, "version").unwrap_or_default()))
            .collect();
        for (name, package) in own_packages(separate) {
            let mine = text_of(package, "version").unwrap_or_default();
            if let Some(theirs) = versions.get(&name)
                && *theirs != mine
            {
                let theirs =
                    if theirs.is_empty() { "its latest version".to_owned() } else { format!("version '{theirs}'") };
                return said(other, format!("the package '{name}' in {theirs}"));
            }
        }
    }
    None
}

/// How long a sandbox of an environment runs before a new one takes its place : the `autoRestart` of a group of
/// separate sandboxes (`afterTheseMuchSeconds`), else the restart of the sandboxes of the account
/// (`automaticSandboxRestartInSeconds`). `None` : never.
#[must_use]
pub fn restart_after(user: &Document, separate: Option<&Document>) -> Option<Duration> {
    let seconds = match group_of(separate).and(separate) {
        Some(separate) => restart_of_group(separate),
        None => sandbox_settings(user)
            .and_then(|sandbox| sandbox.get("automaticSandboxRestartInSeconds"))
            .and_then(as_number)
            .filter(|seconds| seconds.is_finite() && *seconds > 0.0),
    };
    seconds.map(Duration::from_secs_f64)
}

/// The sandboxes of an environment a server runs when the count of its account is automatic (0) : one, whose runners
/// grow to as many as the server has cores while all of them are busy (`am_sandbox::Config::runners`), so that the one
/// sandbox keeps every core busy.
pub const AUTOMATIC_COUNT: usize = 1;
/// The most settings of servers an account keeps (`settings.sandbox.servers`).
const MOST_SERVERS: usize = 100;
/// The least time a sandbox nothing used is kept, in minutes : the sandboxes nothing uses are looked for every minute.
const FEWEST_IDLE_MINUTES: f64 = 0.5;
/// The most minutes a sandbox nothing used is kept before it goes : a year. 0 keeps it.
const MOST_IDLE_MINUTES: f64 = 525_600.0;

/// The settings of the sandboxes of an account which say how many there are on a server and how long one nothing used
/// stays : the sandboxes read them at every run and every minute, so a change of them alone makes none anew. Nor does one
/// of the Edge Functions of its project, which follow their settings themselves
/// (`crate::supabase::functions::home::Homes::is_elsewhere`) : the code of the account runs on. What a sandbox may take of its
/// server is read at every run too, at each place the settings say it ([`sandbox_resources::forget`]) : a sandbox gives its
/// place to a new one then, once that is there, and no request fails for it.
const LIMITS: [&str; 4] = ["sandboxCount", "removeSandboxInactiveSinceMinutes", "servers", sandbox_functions::KEY];

/// A sandbox count as a setting says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Count {
    /// One sandbox, its runners up to the cores of the server ([`AUTOMATIC_COUNT`]).
    Automatic,
    /// This many.
    Of(usize),
}

/// The count a setting of the account says (`sandboxCount`, of every server or of one) : 0 automatic, else that
/// many, 50 at the most. `None` for nothing, or what is no count : the next setting says.
fn count_said(value: Option<&Bson>) -> Option<Count> {
    let count = value.and_then(as_number).filter(|count| count.is_finite() && *count >= 0.0)?;
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a small positive count")]
    Some(if count < 1.0 { Count::Automatic } else { Count::Of(count.min(MOST_SANDBOXES) as usize) })
}

/// The settings an account keeps for one server (`settings.sandbox.servers`, the one whose `server` is its id).
fn server_settings<'a>(user: &'a Document, server: &str) -> Option<&'a Document> {
    let Ok(servers) = sandbox_settings(user)?.get_array("servers") else { return None };
    servers.iter().filter_map(Bson::as_document).find(|settings| text_of(settings, "server").as_deref() == Some(server))
}

/// The sandbox count of the environments of an account on a server (`server` : its id) : what the account says for
/// that server (`servers`), else for every server (`sandboxCount`), else automatic ([`AUTOMATIC_COUNT`]). Each of the sandboxes opens runners up to the cores of the
/// server while they are busy.
#[must_use]
pub fn count_on_server(user: &Document, server: &str) -> usize {
    let every = sandbox_settings(user);
    let said = server_settings(user, server)
        .and_then(|settings| count_said(settings.get("sandboxCount")))
        .or_else(|| every.and_then(|every| count_said(every.get("sandboxCount"))));
    match said {
        Some(Count::Of(count)) => count,
        Some(Count::Automatic) | None => AUTOMATIC_COUNT,
    }
}

/// The sandbox count of every server the account says, as the page of its sandboxes edits it : `sandboxCount` (0
/// automatic), else 0.
#[must_use]
pub fn count_of_every_server(user: &Document) -> i64 {
    let said = sandbox_settings(user).and_then(|every| count_said(every.get("sandboxCount")));
    match said {
        Some(Count::Of(count)) => crate::num::saturating_i64(count),
        Some(Count::Automatic) | None => 0,
    }
}

/// The settings the account keeps for its servers as the page of its sandboxes edits them (`settings.sandbox.servers`)
/// : the ones which name a server, each once, with what they say which can be read (`null` for the rest : the one of
/// every server).
#[must_use]
pub fn server_settings_of(user: &Document) -> Vec<Bson> {
    let Some(Ok(servers)) = sandbox_settings(user).map(|sandbox| sandbox.get_array("servers")) else {
        return Vec::new();
    };
    let mut seen = crate::FastSet::default();
    servers
        .iter()
        .filter_map(Bson::as_document)
        .filter_map(|settings| {
            let server = text_of(settings, "server").filter(|server| seen.insert(server.clone()))?;
            let count = count_said(settings.get("sandboxCount")).map_or(Bson::Null, |count| match count {
                Count::Automatic => Bson::Int64(0),
                Count::Of(count) => Bson::Int64(crate::num::saturating_i64(count)),
            });
            let minutes = minutes_said(settings.get("removeSandboxInactiveSinceMinutes"))
                .filter(|minutes| *minutes <= MOST_IDLE_MINUTES)
                .map_or(Bson::Null, Bson::Double);
            Some(Bson::Document(doc! {
                "server": server,
                "name": text_of(settings, "name").unwrap_or_default(),
                "sandboxCount": count,
                "removeSandboxInactiveSinceMinutes": minutes,
            }))
        })
        .collect()
}

/// The most sandboxes an environment of an account has at a time on this server (`getMaxPoolResources`) : what a
/// group of separate sandboxes says, else the sandbox count of the account on this server ([`count_on_server`]). A
/// sandbox count of settings which name no group says nothing : the sandboxes of the account are not theirs.
#[must_use]
pub fn sandbox_count(app: &App, user: &Document, separate: Option<&Document>) -> usize {
    let of_group = group_of(separate).and(separate);
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a small positive count")]
    match of_group.and_then(count_of_group) {
        Some(count) => count as usize,
        None => count_on_server(user, &app.server.id),
    }
}

/// How long a sandbox nothing used is kept, from the minutes a setting says : 0 (or less) for ever ([`Duration::MAX`]),
/// else half a minute at the least.
#[must_use]
pub fn idle_of_minutes(minutes: f64) -> Duration {
    if minutes.is_nan() || minutes <= 0.0 {
        return Duration::MAX;
    }
    Duration::try_from_secs_f64(minutes.max(FEWEST_IDLE_MINUTES) * 60.0).unwrap_or(Duration::MAX)
}

/// The minutes a setting of the account says (`removeSandboxInactiveSinceMinutes`, of every server or of one) : 0
/// never. `None` for nothing, or what is no number of minutes : the next setting says.
fn minutes_said(value: Option<&Bson>) -> Option<f64> {
    value.and_then(as_number).filter(|minutes| minutes.is_finite() && *minutes >= 0.0)
}

/// The minutes after which a sandbox of an account nothing used goes from a server (`server` : its id), as the account
/// says them : for that server (`servers`), else for every server. `None` : the account says nothing, the server keeps
/// its own time (`sandbox.removeSandboxInactiveSinceMinutes` of the installation).
#[must_use]
pub fn idle_minutes_on_server(user: &Document, server: &str) -> Option<f64> {
    server_settings(user, server)
        .and_then(|settings| minutes_said(settings.get("removeSandboxInactiveSinceMinutes")))
        .or_else(|| {
            sandbox_settings(user).and_then(|every| minutes_said(every.get("removeSandboxInactiveSinceMinutes")))
        })
}

/// How long a sandbox nothing used stays on this server when its account says nothing.
#[must_use]
pub fn installation_idle(app: &App) -> Duration {
    idle_of_minutes(app.settings.am.sandbox.remove_sandbox_inactive_since_minutes)
}

/// How long a sandbox of an account nothing used stays on this server ([`idle_minutes_on_server`], else the time of
/// the installation). [`Duration::MAX`] : it is never removed for that.
#[must_use]
pub fn idle_after(app: &App, user: &Document) -> Duration {
    idle_minutes_on_server(user, &app.server.id).map_or_else(|| installation_idle(app), idle_of_minutes)
}

/// How long the sandboxes of each account which has some on this server may stay unused
/// ([`am_sandbox::Sandboxes::sweep_with`]), as the settings of each say : read every minute, so a change of them is
/// followed within a minute. An account which can not be read keeps the time of the installation.
pub async fn idle_of_accounts(app: &App) -> std::collections::HashMap<String, Duration> {
    let mut idle = std::collections::HashMap::new();
    for account in app.sandboxes.accounts() {
        let Ok(id) = bson::oid::ObjectId::parse_str(&account) else { continue };
        if let Ok(Some(user)) = app.find_one(collection::USERS, doc! { "_id": id }).await {
            idle.insert(account, idle_after(app, &user));
        }
    }
    idle
}

/// Whether the sandboxes of an account are made anew when its settings of the sandboxes go from `old` to `new`
/// (`settings.sandbox`) : when what they are made of changed (environments, restart...), not when only how many there
/// are, how long an idle one stays or what each may take changed, or what the Edge Functions run in ([`LIMITS`]), which the
/// sandboxes follow at their next run and minute.
#[must_use]
pub fn makes_sandboxes_anew(old: Option<&Bson>, new: Option<&Bson>) -> bool {
    // No settings are empty settings : an account which sets only how many sandboxes it has changed nothing else.
    let made_of = |sandbox: Option<&Bson>| match sandbox {
        None | Some(Bson::Null | Bson::Undefined) => am_value::json::to_string(&Bson::Document(Document::new())),
        Some(Bson::Document(sandbox)) => {
            let mut made_of = sandbox.clone();
            for limit in LIMITS {
                made_of.remove(limit);
            }
            sandbox_resources::forget(&mut made_of);
            am_value::json::to_string(&Bson::Document(made_of))
        }
        Some(other) => am_value::json::to_string(other),
    };
    made_of(old) != made_of(new)
}

/// In how many of the oldest sandboxes of its account the code of a request may run (`x-am-run-in-sandbox`).
#[must_use]
pub fn asked_sandboxes(headers: &Document) -> Option<usize> {
    let asked = headers.get(header::RUN_IN_SANDBOX)?;
    let count = to_text(asked).trim().parse::<f64>().ok().filter(|count| *count >= 1.0)?;
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a small positive count")]
    Some(count as usize)
}

/// What running code of a family needs to know of its account : the environment of its runtime (`runtime`, what the
/// code names, else the one of its family) and its sandboxes, and which of them a request with these headers asks for.
/// `separate` : the settings of the group of separate sandboxes of the code, as its custom APIs say them together
/// ([`group_settings`], which [`account_of_code`] reads first).
///
/// # Errors
///
/// See [`environment_of`].
pub fn account_of(
    app: &App,
    user: &Document,
    headers: Option<&Document>,
    family: Family,
    runtime: Option<&str>,
    separate: Option<&Document>,
) -> Result<Account, Thrown> {
    Ok(Account {
        id: user.get_object_id("_id").map(|id| id_text(&id)).unwrap_or_default(),
        max: sandbox_count(app, user, separate),
        environment: environment_of(app, user, family, runtime, separate)?,
        among_oldest: headers.and_then(asked_sandboxes),
        restart: restart_after(user, separate),
    })
}

/// [`account_of`] for a piece of code with the separate sandbox settings it names itself (`separate`, of a custom API
/// or of a hook of one) : the settings of its group are what the custom APIs of the group say of it together
/// ([`group_settings`]). With them, the settings the code runs with.
///
/// # Errors
///
/// When MongoDB fails, and see [`environment_of`].
pub async fn account_of_code(
    app: &App,
    user: &Document,
    headers: Option<&Document>,
    family: Family,
    runtime: Option<&str>,
    separate: Option<&Document>,
) -> Result<(Account, Option<Document>), Thrown> {
    let group = group_settings(app, user, family, runtime, separate, None).await?;
    let account = account_of(app, user, headers, family, runtime, group.as_ref())?;
    Ok((account, group))
}

/// What a person is told of a sandbox count which is none (`sandboxCount` of every server or of one).
const NO_COUNT: &str = "The sandbox count is the most sandboxes of a language at a time on a server : 0 for automatic (one \
                        sandbox, its runners up to the cores of the server), else a whole number from 1 to 50.";
/// What a person is told of a time of idle sandboxes which is none (`removeSandboxInactiveSinceMinutes`).
const NO_MINUTES: &str = "Idle sandboxes are removed after a number of minutes : 0 keeps them, else from half a \
                          minute up to 525600 (a year). Fractions are allowed.";
/// What a person is told of settings of a server which do not say which server they are for.
const NO_SERVER: &str = "The settings of a server name it : 'server' is the id of the server (its uniqueServerId, else \
                         the name of its machine and its port).";

/// Whether a value is set : neither missing nor `null`.
fn is_set(value: Option<&Bson>) -> bool {
    value.is_some_and(|value| !matches!(value, Bson::Null | Bson::Undefined))
}

/// Whether a value set is a sandbox count : a whole number from 0 (automatic) to 50.
fn is_count(value: &Bson) -> bool {
    as_number(value).is_some_and(|count| count.fract() == 0.0 && (0.0..=MOST_SANDBOXES).contains(&count))
}

/// Whether a value set is a number of minutes of idle sandboxes : from 0 (never removed) to a year.
fn is_minutes(value: &Bson) -> bool {
    as_number(value).is_some_and(|minutes| (0.0..=MOST_IDLE_MINUTES).contains(&minutes))
}

/// Why the settings an account keeps for its servers (`servers` : a list of `{ server, name, sandboxCount,
/// removeSandboxInactiveSinceMinutes }`) can not be saved. A setting left out, or `null`, is the one of every server.
fn refused_servers(servers: &Bson) -> Option<String> {
    let Bson::Array(servers) = servers else {
        return Some(
            "The settings of the servers are a list : an object for each server with settings of its own.".to_owned(),
        );
    };
    if servers.len() > MOST_SERVERS {
        return Some(format!("An account keeps the settings of {MOST_SERVERS} servers at the most."));
    }
    let mut seen = crate::FastSet::default();
    for settings in servers {
        let Bson::Document(settings) = settings else {
            return Some(
                "The settings of a server are an object : its id (server), its sandbox count, its idle minutes."
                    .to_owned(),
            );
        };
        let server = match settings.get("server") {
            Some(Bson::String(server)) if !server.trim().is_empty() => server.trim().to_owned(),
            _ => return Some(NO_SERVER.to_owned()),
        };
        if server.chars().count() > 200 {
            let start: String = server.chars().take(40).collect();
            return Some(format!("'{start}…' is no id of a server : 200 characters at the most."));
        }
        if !seen.insert(server.clone()) {
            return Some(format!("The server '{server}' has settings twice : keep one."));
        }
        if is_set(settings.get("name")) && !matches!(settings.get("name"), Some(Bson::String(_))) {
            return Some(format!("The name of the server '{server}' is a text."));
        }
        if let Some(count) = settings.get("sandboxCount").filter(|count| is_set(Some(count)))
            && !is_count(count)
        {
            return Some(format!("The server '{server}' : {NO_COUNT}"));
        }
        if let Some(minutes) = settings.get("removeSandboxInactiveSinceMinutes").filter(|minutes| is_set(Some(minutes)))
            && !is_minutes(minutes)
        {
            return Some(format!("The server '{server}' : {NO_MINUTES}"));
        }
    }
    None
}

/// Why the settings of the sandboxes of an account can not be saved, in the words of a person : an environment which
/// can not be built, a sandbox count which is none, a time of idle sandboxes which is none, settings of servers which
/// can not be read, resources no sandbox can have. `None` for settings which can be saved.
#[must_use]
pub fn refusal(app: &App, sandbox: &Document) -> Option<String> {
    if let Some(count) = sandbox.get("sandboxCount").filter(|count| is_set(Some(count)))
        && !is_count(count)
    {
        return Some(NO_COUNT.to_owned());
    }
    if let Some(minutes) = sandbox.get("removeSandboxInactiveSinceMinutes").filter(|minutes| is_set(Some(minutes)))
        && !is_minutes(minutes)
    {
        return Some(NO_MINUTES.to_owned());
    }
    if let Some(servers) = sandbox.get("servers").filter(|servers| is_set(Some(servers)))
        && let Some(refused) = refused_servers(servers)
    {
        return Some(refused);
    }
    if let Some(refused) = sandbox.get(sandbox_functions::KEY).and_then(sandbox_functions::refusal) {
        return Some(refused);
    }
    if let Some(refused) = sandbox_resources::refusal(None, sandbox) {
        return Some(refused);
    }
    let Ok(environments) = sandbox.get_document("environments") else { return None };
    for (name, stored) in environments {
        let Some(family) = Family::of_name(name) else {
            let names: Vec<&str> = Family::ALL.iter().map(|family| family.name()).collect();
            return Some(format!("'{name}' is no family of languages : {}.", names.join(", ")));
        };
        let Bson::Document(stored) = stored else {
            return Some(format!("The settings of {} are no object.", family.label()));
        };
        if let Some(runtime) = text_of(stored, "runtime") {
            match app.sandboxes.runtimes().get(&runtime) {
                Some(found) if found.family() == family => {}
                Some(found) => {
                    return Some(format!(
                        "{} runs {}, not {} : choose one of its runtimes.",
                        found.label(),
                        found.family().label(),
                        family.label()
                    ));
                }
                None => return Some(format!("'{runtime}' is no known runtime.")),
            }
        }
        // The other runtimes of the family : each is one of the family, with settings which are an object.
        let others: Vec<&Arc<dyn Runtime>> = match stored.get("runtimes") {
            None | Some(Bson::Null | Bson::Undefined) => Vec::new(),
            Some(Bson::Document(each)) => {
                let mut others = Vec::with_capacity(each.len());
                for (runtime, of_runtime) in each {
                    let found = match app.sandboxes.runtimes().get(runtime) {
                        Some(found) if found.family() == family => found,
                        Some(found) => {
                            return Some(format!(
                                "{} runs {}, not {} : choose one of its runtimes.",
                                found.label(),
                                found.family().label(),
                                family.label()
                            ));
                        }
                        None => return Some(format!("'{runtime}' is no known runtime.")),
                    };
                    if !matches!(of_runtime, Bson::Document(_)) {
                        return Some(format!("The settings of {} are no object.", found.label()));
                    }
                    others.push(found);
                }
                others
            }
            Some(_) => {
                return Some(format!(
                    "The runtimes of {} are no object : a name of a runtime each, with its version and Dockerfile.",
                    family.label()
                ));
            }
        };
        let user = doc! { "settings": { "sandbox": { "environments": { name: Bson::Document(stored.clone()) } } } };
        let environment = environment_of_family(app, &user, family)?;
        if let Some(refused) = environment.refusal() {
            return Some(format!("{} : {refused}", family.label()));
        }
        // What code may do is said for a runtime which asks : for the default one of the family beside its version, for
        // each other one under its name.
        if let Some(refused) = sandbox_permissions::refusal(environment.runtime.as_ref(), stored)
            .or_else(|| sandbox_resources::refusal(Some(environment.runtime.as_ref()), stored))
        {
            return Some(refused);
        }
        for other in &others {
            let of_runtime = stored.get_document("runtimes").ok().and_then(|each| each.get_document(other.name()).ok());
            let refused = of_runtime.and_then(|own| {
                sandbox_permissions::refusal(other.as_ref(), own)
                    .or_else(|| sandbox_resources::refusal(Some(other.as_ref()), own))
            });
            if refused.is_some() {
                return refused;
            }
        }
        for other in others.into_iter().filter(|other| other.name() != environment.runtime.name()) {
            let environment = environment_of_runtime(app, &user, family, Some(other.name()))?;
            if let Some(refused) = environment.refusal() {
                return Some(format!("{} : {refused}", other.label()));
            }
        }
    }
    None
}

/// The environments the settings of an account name : for every family they name, the one of the runtime its code
/// runs on by default and the ones of the other runtimes they keep settings for; and the one of JavaScript, which
/// every account uses (the functions of schemas are JavaScript : a request without code of its own has them called
/// in a sandbox of JavaScript). JavaScript first.
#[must_use]
pub fn named_environments(app: &App, user: &Document) -> Vec<Environment> {
    let named = sandbox_settings(user).and_then(|sandbox| sandbox.get_document("environments").ok());
    let mut families: Vec<Family> =
        named.map(|named| named.keys().filter_map(|name| Family::of_name(name)).collect()).unwrap_or_default();
    if !families.contains(&Family::JavaScript) {
        families.insert(0, Family::JavaScript);
    }
    let mut environments = Vec::with_capacity(families.len());
    for family in families {
        let Some(default) = environment_of_family(app, user, family) else { continue };
        let others: Vec<String> = stored_of(user, family)
            .and_then(|stored| stored.get_document("runtimes").ok())
            .map(|each| each.keys().filter(|name| **name != default.runtime.name()).cloned().collect())
            .unwrap_or_default();
        environments.push(default);
        // A name which is no runtime of the family gives the default one again : it is left out.
        environments.extend(others.iter().filter_map(|name| {
            environment_of_runtime(app, user, family, Some(name))
                .filter(|environment| environment.runtime.name() == name.as_str())
        }));
    }
    environments
}

/// The collections of the code of the accounts which runs : where a piece of code can name the runtime which runs it.
const CODE_COLLECTIONS: [&str; 13] = [
    collection::CUSTOM_APIS,
    collection::SCHEDULERS,
    collection::EVENTS,
    collection::WEB_SOCKET_EVENTS,
    collection::PROCESS_INITIALIZERS,
    collection::DATABASE_MIGRATIONS,
    collection::TEST_CASES,
    collection::AUTH_PROVIDERS,
    collection::INSTANCE_API_HOOKS,
    collection::INSTANCE_HOOKS,
    collection::DATABASE_HOOKS,
    collection::COLLECTION_HOOKS,
    collection::SYSTEM_API_HOOKS,
];

/// The runtimes the code of an item names next to its language (`codeLanguage`, `codeRuntime`) : of the item, its
/// versions, its hooks and its listeners. Each pair once, in the order they are found.
fn runtimes_named(item: &Document, found: &mut Vec<(Family, String)>) {
    for crate::code::Written { language, runtime } in
        crate::code::holders_of(item).into_iter().map(crate::code::Written::of)
    {
        let (Some(runtime), Some(family)) = (runtime, Family::of_language(language.as_deref())) else { continue };
        if !found.contains(&(family, runtime.clone())) {
            found.push((family, runtime));
        }
    }
}

/// The environments of an account the page of the sandboxes lists : the ones its settings name
/// ([`named_environments`]), and the ones of the runtimes its code names which its settings say nothing of (code can
/// name any runtime of its language : it runs in the default version of it then, with the packages of its family).
/// The settings of an account (the Basic Info of its APIs, its schemas, its secrets) use none : the server runs them
/// itself ([`crate::sites::hooks::code`]), so an account which runs its JavaScript on Bun has no sandbox of Node.js
/// unless its code names one. Which of them have their images made is [`environments_of_code`] : the ones code runs in.
///
/// # Errors
///
/// When MongoDB fails.
pub async fn environments_in_use(app: &App, user: &Document) -> Result<Vec<Environment>, Thrown> {
    let Ok(id) = user.get_object_id("_id") else { return Ok(named_environments(app, user)) };
    let mut named = Vec::new();
    for name in CODE_COLLECTIONS {
        for item in app.find(name, doc! { "user": id }).await?.iter() {
            runtimes_named(item, &mut named);
        }
    }
    Ok(environments_with(app, user, named))
}

/// [`environments_in_use`] of an account whose code names these runtimes (`named`).
fn environments_with(app: &App, user: &Document, named: Vec<(Family, String)>) -> Vec<Environment> {
    let mut environments = named_environments(app, user);
    for (family, runtime) in named {
        if environments
            .iter()
            .any(|environment| environment.runtime.name() == runtime && !environment.key.starts_with("group:"))
        {
            continue;
        }
        // A runtime which is none of the family of its code runs nothing : the code is refused when it is saved.
        if let Some(environment) = environment_of_runtime(app, user, family, Some(&runtime))
            .filter(|environment| environment.runtime.name() == runtime)
        {
            environments.push(environment);
        }
    }
    environments
}

/// The fields which hold code that runs, as it is written and as it runs : of a custom API, of a scheduler, of a
/// version or a listener (`apiCodeStr`), of a hook, of a process initializer, of a migration script, of a test case,
/// the check of a connection to a web socket event, and the generators and the validator of an auth provider. The
/// Basic Info of a token generator (`dbTokenGeneratorCode`) is settings, which the server runs itself.
const CODE_FIELDS: [&str; 22] = [
    "functionCode",
    "functionCodeJS",
    "schedulerCode",
    "schedulerCodeJS",
    "apiCodeStr",
    "apiCodeStrJS",
    "hookCode",
    "hookCodeJS",
    "processInitializerCode",
    "processInitializerCodeJS",
    "dbMigrationScriptCode",
    "dbMigrationScriptCodeJS",
    "testCaseCode",
    "testCaseCodeJS",
    "canUserConnectViaWSCode",
    "canUserConnectViaWSCodeJS",
    "fieldsGeneratorFunCode",
    "fieldsGeneratorFunJS",
    "customTokenGeneratorFunCode",
    "customTokenGeneratorFunJS",
    "customTokenValidatorFunCode",
    "customTokenValidatorFunJS",
];

/// What a part of an item which holds code has of what holds it, when it names nothing itself : the language, the
/// runtime, and whether it runs on the machine of the server (`runOnNativeProcess`).
#[derive(Debug, Clone, Default)]
struct HeldBy {
    language: Option<String>,
    runtime: Option<String>,
    native: bool,
}

/// The pieces of code of an item which run in a sandbox : the family of their language with the runtime they name
/// (none : the one the settings of the account name for the family), each pair once, in the order they are found.
/// Code is in the item, in its versions, its listeners and its hooks ([`crate::code::holders_of`]) ; a part names its
/// language, its runtime and `runOnNativeProcess` for itself, else it has the ones of what holds it (the versions and
/// the hooks of a custom API are written in its language). None is needed by what was removed (`active: false`), by
/// what is switched off (`isActive: false` : a paused scheduler, a version which is not the one in use, a hook which is
/// skipped), by what runs on the machine of the server, by a part of a group of separate sandboxes (the group has an
/// image of its own, [`group_environments`]), and by a part without code.
fn code_in_sandboxes(holder: &Document, held_by: &HeldBy, found: &mut Vec<(Family, Option<String>)>) {
    let off = |field: &str| matches!(holder.get(field), Some(Bson::Boolean(false)));
    if off("active") || off("isActive") || group_of(holder.get_document("separateSandboxSettings").ok()).is_some() {
        return;
    }
    let language = crate::code::language_of(holder).or_else(|| held_by.language.clone());
    let runtime = crate::code::runtime_of(holder).or_else(|| held_by.runtime.clone());
    let native = match holder.get("runOnNativeProcess") {
        None | Some(Bson::Null | Bson::Undefined) => held_by.native,
        Some(said) => is_truthy(said),
    };
    let holds_code = CODE_FIELDS.iter().any(|field| holder.get_str(field).is_ok_and(|code| !code.trim().is_empty()));
    if holds_code
        && !native
        && let Some(family) = Family::of_language(language.as_deref())
        && !found.iter().any(|(known, named)| *known == family && *named == runtime)
    {
        found.push((family, runtime.clone()));
    }
    let held_by = HeldBy { language, runtime, native };
    for list in ["versions", "eventListeners", "preHooks", "postHooks"] {
        for part in holder.get_array(list).map(Vec::as_slice).unwrap_or_default().iter().filter_map(Bson::as_document) {
            code_in_sandboxes(part, &held_by, found);
        }
    }
}

/// The environments the code of an account runs in, whose images it needs : the one of each family and runtime its
/// code names ([`code_in_sandboxes`]), and the one of JavaScript when a schema of the account has functions for its
/// columns (they are called in a sandbox of JavaScript, [`crate::functions`]). Each once, in the order of the families.
/// The groups of separate sandboxes are [`group_environments`]. A language no code of the account is written in needs
/// no image : none is downloaded or built for it until code of it is saved, or runs.
///
/// # Errors
///
/// When MongoDB fails.
pub async fn environments_of_code(app: &App, user: &Document) -> Result<Vec<Environment>, Thrown> {
    let Ok(id) = user.get_object_id("_id") else { return Ok(Vec::new()) };
    let mut found = Vec::new();
    for name in CODE_COLLECTIONS {
        for item in app.find(name, doc! { "user": id }).await?.iter() {
            code_in_sandboxes(item, &HeldBy::default(), &mut found);
        }
    }
    if !found.contains(&(Family::JavaScript, None)) && schemas_have_functions(app, id).await? {
        found.push((Family::JavaScript, None));
    }
    Ok(environments_needed(app, user, found))
}

/// The environments whose images an account needs : the ones its code runs in ([`environments_of_code`]), the ones of its
/// groups of separate sandboxes ([`group_environments`]), and the one the Edge Functions of its Supabase project run in
/// ([`sandbox_functions::needed`]). What [`prepare_account`] makes ready, and what the removal of the images keeps
/// ([`collect_garbage`]).
///
/// # Errors
///
/// When MongoDB fails.
pub async fn environments_needed_by(app: &App, user: &Document) -> Result<Vec<Environment>, Thrown> {
    let mut environments = environments_of_code(app, user).await?;
    environments.extend(group_environments(app, user).await?);
    environments.extend(sandbox_functions::needed(app, user));
    Ok(environments)
}

/// Whether a schema of an account has functions for its columns (`validatorFun`, `conversionFun`, `defaultFun`).
async fn schemas_have_functions(app: &App, account: bson::oid::ObjectId) -> Result<bool, Thrown> {
    let schemas = app.find(collection::SCHEMAS, doc! { "user": account }).await?;
    Ok(schemas
        .iter()
        .filter(|schema| !matches!(schema.get("active"), Some(Bson::Boolean(false))))
        .any(|schema| crate::instance::to_row::has_functions(schema)))
}

/// The environments of the pieces of code [`code_in_sandboxes`] found, each once, in the order of the families. A
/// runtime which is none of the family of its code (it was saved when it was one) runs nothing.
fn environments_needed(app: &App, user: &Document, found: Vec<(Family, Option<String>)>) -> Vec<Environment> {
    let mut environments: Vec<Environment> = Vec::new();
    for (family, runtime) in found {
        let environment = match &runtime {
            None => environment_of_family(app, user, family),
            Some(named) => environment_of_runtime(app, user, family, Some(named))
                .filter(|environment| environment.runtime.name() == named.as_str()),
        };
        if let Some(environment) = environment
            && !environments.iter().any(|known| known.key == environment.key)
        {
            environments.push(environment);
        }
    }
    let place = |family: Family| Family::ALL.iter().position(|each| *each == family).unwrap_or(usize::MAX);
    environments.sort_by_key(|environment| place(environment.runtime.family()));
    environments
}

/// Makes the images of the environments the code of an account runs in ready in the background, on this server : the
/// settings of the account changed, its next runs do not wait for a build. The languages no code of the account is
/// written in are left alone : their images are downloaded and built when code of them is saved, or first runs.
pub fn prepare_account(app: &Arc<App>, account: &str) {
    let Ok(id) = bson::oid::ObjectId::parse_str(account) else { return };
    let app = Arc::clone(app);
    tokio::spawn(async move {
        let Ok(Some(user)) = app.find_one(collection::USERS, doc! { "_id": id, "active": true }).await else { return };
        // The groups of separate sandboxes whose custom APIs take the packages of the account change with them.
        let environments = environments_needed_by(&app, &user).await.unwrap_or_default();
        for environment in environments {
            let account = Account { id: id.to_hex(), max: 1, environment, among_oldest: None, restart: None };
            if let Err(error) = app.sandboxes.prepare(&account).await {
                tracing::warn!(admin = %account.id, environment = %account.environment.key, %error, "the image of an environment could not be made ready");
            }
        }
    });
}

/// What the builds of the images say, kept on the Redis of the installation for the admin panel : a field per server
/// under the environment of the account ([`build_key`]).
#[derive(Debug, Default)]
pub struct Board {
    app: std::sync::OnceLock<Weak<App>>,
}

impl Board {
    /// The state of the process the board writes with : set once, after the state is made.
    pub fn attach(&self, app: &Arc<App>) {
        let _ = self.app.set(Arc::downgrade(app));
    }

    /// Writes the state of the image of an environment on this server. `unless_about` : unless the state there is
    /// about this image already.
    fn write(&self, account: &str, environment: &Environment, state: Document, unless_about: Option<&str>) {
        let Some(app) = self.app.get().and_then(Weak::upgrade) else { return };
        let key = build_key(account, &environment.key);
        let unless_about = unless_about.map(str::to_owned);
        tokio::spawn(async move {
            let Some(mut connection) = app.events.connection().await else { return };
            if let Some(image) = unless_about {
                let before: Option<String> =
                    redis::cmd("HGET").arg(&key).arg(&app.server.id).query_async(&mut connection).await.ok().flatten();
                if before.is_some_and(|before| is_about(&before, &image)) {
                    return;
                }
            }
            let _: redis::RedisResult<()> = redis::pipe()
                .cmd("HSET")
                .arg(&key)
                .arg(&app.server.id)
                .arg(am_value::json::document_to_string(&state))
                .ignore()
                .cmd("EXPIRE")
                .arg(&key)
                .arg(BUILD_SECONDS)
                .ignore()
                .query_async(&mut connection)
                .await;
        });
    }
}

impl am_sandbox::Builds for Board {
    fn started(&self, account: &str, environment: &Environment, image: &str) {
        let now = crate::instance::now_millis();
        self.write(
            account,
            environment,
            doc! { "state": "building", "image": image, "runtime": environment.runtime.name(), "startedAt": now },
            None,
        );
    }

    fn finished(&self, account: &str, environment: &Environment, image: &str, failed: Option<&str>, log: &str) {
        let now = crate::instance::now_millis();
        let mut state = doc! {
            "state": if failed.is_some() { "failed" } else { "ready" },
            "image": image,
            "runtime": environment.runtime.name(),
            "finishedAt": now,
            "log": log,
        };
        if let Some(failed) = failed {
            state.insert("error", failed);
        }
        self.write(account, environment, state, None);
    }

    /// What a build of this image said is kept ; the state of another image is replaced (the settings went back to
    /// an image built before : the board kept the build of the other one, with its packages in its log).
    fn present(&self, account: &str, environment: &Environment, image: &str) {
        let state = doc! { "state": "ready", "image": image, "runtime": environment.runtime.name(), "present": true };
        self.write(account, environment, state, Some(image));
    }
}

/// Whether a state of the board (its JSON) is about this image.
fn is_about(state: &str, image: &str) -> bool {
    match am_value::json::parse(state) {
        Ok(Bson::Document(state)) => state.get_str("image").is_ok_and(|about| about == image),
        _ => false,
    }
}

/// What the builds of an environment of an account said, by server.
pub async fn builds_of(app: &App, account: &str, environment: &str) -> Document {
    let fields = crate::kv::fields(app, &build_key(account, environment)).await;
    fields
        .into_iter()
        .filter_map(|(server, text)| match am_value::json::parse(&text) {
            Ok(Bson::Document(state)) => Some((server, Bson::Document(state))),
            _ => None,
        })
        .collect()
}

/// The images every account needs now, on this server : the ones of the environments its code runs in. The images of
/// the sandboxes which are not among them are removed ([`collect_garbage`]), but the ones sandboxes run from : the image
/// of a language no code is written in any more goes, and is built again when code of it is saved, or runs.
async fn wanted_images(app: &App) -> Result<Vec<String>, Thrown> {
    let mut wanted = Vec::new();
    let users = app.find(collection::USERS, doc! { "active": true, "userType": "ADMIN" }).await?;
    for user in users.iter() {
        for environment in environments_needed_by(app, user).await? {
            if let Ok(name) = app.sandboxes.host().image_name(&environment).await {
                wanted.push(name);
            }
        }
    }
    Ok(wanted)
}

/// The environments of the groups of separate sandboxes of an account ([`groups_of`]).
///
/// # Errors
///
/// When MongoDB fails.
pub async fn group_environments(app: &App, user: &Document) -> Result<Vec<Environment>, Thrown> {
    Ok(groups_of(app, user).await?.into_iter().map(|(environment, _)| environment).collect())
}

/// The groups of separate sandboxes of an account : one per group and runtime its active custom APIs name, each with its
/// environment and what its custom APIs say of it together ([`group_settings`]).
///
/// # Errors
///
/// When MongoDB fails.
async fn groups_of(app: &App, user: &Document) -> Result<Vec<(Environment, Document)>, Thrown> {
    let Ok(id) = user.get_object_id("_id") else { return Ok(Vec::new()) };
    let apis = app.find(collection::CUSTOM_APIS, named_groups(id)).await?;
    let mut groups: Vec<(Environment, Document)> = Vec::new();
    for api in apis.iter() {
        let separate = api.get_document("separateSandboxSettings").ok();
        let Some(family) = Family::of_language(crate::code::language_of(api).as_deref()) else { continue };
        let runtime = crate::code::runtime_of(api);
        let Some(group) = group_settings(app, user, family, runtime.as_deref(), separate, None).await? else {
            continue;
        };
        if let Ok(environment) = environment_of(app, user, family, runtime.as_deref(), Some(&group))
            && !groups.iter().any(|(known, _)| known.key == environment.key)
        {
            groups.push((environment, group));
        }
    }
    Ok(groups)
}

/// Removes the images of the sandboxes no account asks for any more, every hour, on every server : an environment
/// whose settings changed leaves its image behind.
pub fn collect_garbage(app: &Arc<App>) {
    let state = Arc::downgrade(app);
    crate::background::forever("the removal of images no account asks for", move || {
        let state = state.clone();
        async move {
            // The first look waits a while : the server starts with what it has.
            let mut every = tokio::time::interval_at(
                tokio::time::Instant::now() + Duration::from_secs(10 * 60),
                Duration::from_secs(60 * 60),
            );
            loop {
                every.tick().await;
                let Some(app) = state.upgrade() else { return };
                if let Err(error) = sandbox_functions::tidy(&app).await {
                    tracing::warn!(?error, "whether the Edge Functions need their packages could not be worked out");
                }
                match wanted_images(&app).await {
                    Ok(wanted) => {
                        let removed = app.sandboxes.keep_images(&wanted).await;
                        if !removed.is_empty() {
                            tracing::info!(
                                count = removed.len(),
                                "images of sandboxes no account asks for were removed"
                            );
                        }
                    }
                    Err(error) => tracing::warn!(?error, "the images the accounts ask for could not be worked out"),
                }
            }
        }
    });
}

/// The runtimes of every family, as the admin panel offers them : `[{ family, label, language, editor, template,
/// runtimes: [{ name, label, defaultVersion, oldestVersion, versions, registry, dockerfile, image, needs, permissions? }] }]`.
/// `needs` : the least a sandbox of the runtime may have ([`sandbox_resources::offered`]). `permissions` : what code may be
/// allowed on a runtime which asks ([`sandbox_permissions::offered`]). `language`
/// is what code of the family is saved as (`codeLanguage`), `editor` the language of the code editors, `template`
/// what a new piece of code starts as, `oldestVersion` the oldest version API Maker runs a runtime in.
#[must_use]
pub fn catalog(app: &App) -> Bson {
    let runtimes = app.sandboxes.runtimes();
    let families: Vec<Bson> = Family::ALL
        .iter()
        .map(|family| {
            let of_family: Vec<Bson> = runtimes
                .all()
                .iter()
                .filter(|runtime| runtime.family() == *family)
                .map(|runtime| Bson::Document(offered(runtime.as_ref())))
                .collect();
            let (language, editor) = family.language();
            Bson::Document(doc! {
                "family": family.name(),
                "label": family.label(),
                "language": language,
                "editor": editor,
                "template": family.template().map_or(Bson::Null, Bson::from),
                "defaultRuntime": runtimes.default_of(*family).map(|runtime| runtime.name()).unwrap_or_default(),
                "runtimes": of_family,
            })
        })
        .filter(|family| {
            family
                .as_document()
                .and_then(|family| family.get_array("runtimes").ok())
                .is_some_and(|runtimes| !runtimes.is_empty())
        })
        .collect();
    Bson::Array(families)
}

/// One runtime as the admin panel offers it.
fn offered(runtime: &dyn Runtime) -> Document {
    let (repository, tag) = runtime.docker_hub();
    let mut offered = doc! {
        "name": runtime.name(),
        "label": runtime.label(),
        "defaultVersion": runtime.default_version(),
        "oldestVersion": runtime.oldest_version(),
        "versions": runtime.suggested_versions().to_vec(),
        "registry": runtime.registry().name(),
        "image": runtime.image_template(),
        "dockerHub": { "repository": repository, "tag": tag },
        "dockerfile": Environment::default_dockerfile(runtime),
        "needs": sandbox_resources::offered(runtime.needs()),
    };
    if runtime.has_permissions() {
        offered.insert(sandbox_permissions::KEY, sandbox_permissions::offered());
    }
    offered
}

/// The versions of a runtime its official image has on Docker Hub, newest first, as far as Docker Hub answers, with
/// the ones the runtime suggests (the only ones when Docker Hub does not answer) : the ones API Maker runs the
/// runtime in, none older than its oldest one ([`Runtime::refuse_version`]). The admin panel offers these and takes
/// no other, so the list is as whole as Docker Hub gives it : the tags which fit the pattern of the image, the last
/// ones updated first, a few pages of them. Kept for six hours on the Redis of the installation.
///
/// # Errors
///
/// A runtime API Maker does not know.
pub async fn versions_of(app: &App, runtime: &str) -> Result<Vec<String>, Thrown> {
    let Some(found) = app.sandboxes.runtimes().get(runtime) else {
        return Err(Thrown::bad_request(format!("'{runtime}' is no known runtime.")));
    };
    // `offered` : the lists kept under the name of before were one page of Docker Hub, with versions of any age.
    let key = format!("AM:temp:internal:runtime-versions-offered:{runtime}");
    if let Some(kept) = crate::kv::get(app, &key).await
        && let Ok(Bson::Array(kept)) = am_value::json::parse(&kept)
    {
        // What another build of API Maker kept is offered as this one would offer it.
        let kept = kept
            .iter()
            .filter_map(Bson::as_str)
            .filter(|version| found.refuse_version(version).is_none())
            .map(str::to_owned)
            .collect();
        return Ok(with_suggested(kept, found.as_ref()));
    }
    let (repository, pattern) = found.docker_hub();
    let suggested: Vec<String> = found.suggested_versions().iter().map(|version| (*version).to_owned()).collect();
    // The registry of Microsoft lists every tag at once; Docker Hub a page at a time, the last ones updated first.
    let microsoft = repository.strip_prefix("mcr.microsoft.com/");
    let urls: Vec<String> = match microsoft {
        Some(path) => vec![format!("https://mcr.microsoft.com/v2/{path}/tags/list")],
        None => {
            // Only the tags which hold what the pattern has around the version (`-slim`) : the others are no versions.
            let named = pattern.split("{version}").max_by_key(|part| part.len()).unwrap_or_default();
            (1..=HUB_PAGES).map(|page| format!("https://hub.docker.com/v2/repositories/{repository}/tags?page_size=100&page={page}&ordering=last_updated&name={named}")).collect()
        }
    };
    let pages =
        futures_util::future::join_all(urls.iter().map(|url| crate::fetch::get(url, Duration::from_secs(8)))).await;
    let mut tags: Vec<String> = Vec::new();
    for fetched in pages.into_iter().flatten() {
        let Ok(Bson::Document(page)) = am_value::json::parse(&String::from_utf8_lossy(&fetched.body)) else { continue };
        match microsoft {
            Some(_) => tags.extend(
                page.get_array("tags")
                    .map(Vec::as_slice)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(Bson::as_str)
                    .map(str::to_owned),
            ),
            None => tags.extend(
                page.get_array("results")
                    .map(Vec::as_slice)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(Bson::as_document)
                    .filter_map(|tag| tag.get_str("name").ok())
                    .map(str::to_owned),
            ),
        }
    }
    let listed = versions_of_tags(&tags, pattern, found.as_ref());
    if listed.is_empty() {
        return Ok(suggested);
    }
    let versions = with_suggested(listed, found.as_ref());
    crate::kv::set(
        app,
        &key,
        &am_value::json::to_string(&Bson::Array(versions.iter().cloned().map(Bson::String).collect())),
        6 * 3600,
    )
    .await;
    Ok(versions)
}

/// How many pages of a hundred tags Docker Hub is asked for : the versions of the last years of every image are on
/// them.
const HUB_PAGES: u32 = 3;

/// Versions newest first, by their numbers, each once : a version which says less (`3.12`) after the ones which say
/// more of it (`3.12.4`).
fn newest_first(versions: &mut Vec<String>) {
    // Read once per version (the registry of Microsoft has thousands of tags).
    versions.sort_by_cached_key(|version| {
        let numbers: Vec<u64> = version.split('.').map(|part| part.parse::<u64>().unwrap_or(0)).collect();
        (std::cmp::Reverse(numbers), version.len())
    });
    versions.dedup();
}

/// The versions a registry lists with the ones the runtime suggests, which are offered whatever the registry listed
/// (a version nothing was pushed for lately is far down its list) : newest first.
fn with_suggested(mut versions: Vec<String>, runtime: &dyn Runtime) -> Vec<String> {
    versions.extend(
        runtime
            .suggested_versions()
            .iter()
            .filter(|version| runtime.refuse_version(version).is_none())
            .map(|version| (*version).to_owned()),
    );
    newest_first(&mut versions);
    versions
}

/// The versions of the tags which fit the pattern of a runtime (`{version}-slim`), the ones made of digits and dots
/// only which API Maker runs the runtime in (none older than its oldest one), newest first.
fn versions_of_tags(tags: &[String], pattern: &str, runtime: &dyn Runtime) -> Vec<String> {
    let (before, after) = pattern.split_once("{version}").unwrap_or(("", ""));
    let mut versions: Vec<String> = tags
        .iter()
        .filter_map(|tag| tag.strip_prefix(before).and_then(|rest| rest.strip_suffix(after)))
        .filter(|version| {
            !version.is_empty()
                && version.bytes().all(|byte| byte.is_ascii_digit() || byte == b'.')
                && runtime.refuse_version(version).is_none()
        })
        .map(str::to_owned)
        .collect();
    newest_first(&mut versions);
    // Every short version (`10.0`, `24`, `3.12`) stays : they are the ones people pick. The newest long ones fill the rest.
    let short = versions.iter().filter(|version| version.split('.').count() <= 2).count();
    let mut long_room = MOST_VERSIONS.saturating_sub(short);
    versions.retain(|version| {
        if version.split('.').count() <= 2 {
            return true;
        }
        let kept = long_room > 0;
        long_room = long_room.saturating_sub(1);
        kept
    });
    versions
}

/// The most versions of a runtime the admin panel is offered.
const MOST_VERSIONS: usize = 100;

/// The Dockerfile an environment would be built from, as the admin panel previews it : with an agent which stands
/// for the one of the server, and with the steps of the core of API Maker when the server builds its images with
/// one (the library of the runner).
///
/// # Errors
///
/// A family or a runtime API Maker does not know.
pub async fn preview(app: &App, body: &Document) -> Result<Document, Thrown> {
    let family_name = body.get("family").map(to_text).unwrap_or_default();
    let Some(family) = Family::of_name(&family_name) else {
        return Err(Thrown::bad_request(format!("'{family_name}' is no family of languages.")));
    };
    // The runtime the preview names is one of the family : any other would be shown the Dockerfile of the default one.
    if let Some(named) = text_of(body, "runtime") {
        runtime_of(app, &Document::new(), family, Some(&named)).map_err(Thrown::bad_request)?;
    }
    let user = doc! { "settings": { "sandbox": { "environments": { family.name(): Bson::Document(body.clone()) } } } };
    let Some(environment) = environment_of_family(app, &user, family) else {
        return Err(Thrown::bad_request(format!("No runtime of {} is installed on this server.", family.label())));
    };
    let agent = am_sandbox::agent::Program::Image("am/sandbox-agent:<built for the server>".to_owned());
    let core = app.sandboxes.host().core_kind(&environment).await;
    let mut answer = doc! {
        "dockerfile": environment.dockerfile_with(&agent, core),
        "baseImage": environment.base_image(),
        "runtime": environment.runtime.name(),
        "version": environment.version(),
    };
    if let Some(refused) = environment.refusal() {
        answer.insert("error", refused);
    }
    Ok(answer)
}

/// The operation a server answers another with the sandboxes of an account it runs ([`sandboxes_here`]) : the page of
/// the sandboxes shows the sandboxes of every server.
pub const OPERATION: &str = "SHARE_SANDBOXES";
/// How long another server may take to say its sandboxes : the page asks again every few seconds while an image is
/// being built, and shows the servers which answered.
const SANDBOXES_WAIT: Duration = Duration::from_millis(2500);

/// The sandboxes of an account on this server, as the page of the sandboxes shows them : each with the environment it
/// runs (`node`, `bun`, `group:reports`), what it may take of the server since it started (`resources`) and what it takes
/// now (`taken`).
pub async fn sandboxes_here(app: &App, account: &str) -> Vec<Document> {
    app.sandboxes
        .snapshot(Some(account))
        .await
        .iter()
        .map(|sandbox| {
            doc! {
                "environment": &sandbox.environment,
                "name": &sandbox.name, "port": i32::from(sandbox.port), "runners": i64::try_from(sandbox.runners).unwrap_or(0),
                "running": i64::try_from(sandbox.running).unwrap_or(0), "ageSeconds": i64::try_from(sandbox.age.as_secs()).unwrap_or(0),
                "idleSeconds": i64::try_from(sandbox.idle.as_secs()).unwrap_or(0), "image": &sandbox.image,
                "resources": sandbox_resources::shown(&sandbox.resources),
                "taken": sandbox_resources::taken(sandbox),
            }
        })
        .collect()
}

/// The sandboxes of an account on every server which is there, by the id of the server : this server first, then the
/// others which said theirs within [`SANDBOXES_WAIT`] ([`OPERATION`]). A server which did not answer is not in the list.
async fn sandboxes_everywhere(
    app: &App,
    account: &str,
    live: &[crate::servers::Server],
) -> Vec<(String, Vec<Document>)> {
    let others = live.iter().filter(|server| server.id != app.server.id).map(|server| async move {
        let data = serde_json::json!({ "operationType": OPERATION, "userId": account });
        let answered =
            crate::servers::ask_server(app, &server.id, crate::servers::Question::Operation, data, SANDBOXES_WAIT)
                .await?;
        let list = am_value::json5::from_json(answered)
            .as_document()?
            .get_array("sandboxes")
            .ok()?
            .iter()
            .filter_map(|sandbox| sandbox.as_document().cloned())
            .collect();
        Some((server.id.clone(), list))
    });
    let mut said = vec![(app.server.id.clone(), sandboxes_here(app, account).await)];
    said.extend(futures_util::future::join_all(others).await.into_iter().flatten());
    said
}

/// The sandboxes of one environment in a list of [`sandboxes_here`], without the environment, which is known.
fn sandboxes_of_environment(list: &[Document], key: &str) -> Vec<Bson> {
    list.iter()
        .filter(|sandbox| sandbox.get_str("environment").is_ok_and(|environment| environment == key))
        .map(|sandbox| {
            let mut sandbox = sandbox.clone();
            sandbox.remove("environment");
            Bson::Document(sandbox)
        })
        .collect()
}

/// The environments of an account as the admin panel shows them : each with its runtime, version, packages, the
/// state of its image on each server, its sandboxes on this one (`sandboxes`), and its sandboxes on every server which
/// said them (`sandboxesOn`, by the id of the server : a server which did not answer is not there). Beside them the groups of
/// separate sandboxes its custom APIs name (`groups`).
///
/// # Errors
///
/// When MongoDB fails.
pub async fn overview(app: &Arc<App>, user: &Document) -> Result<Document, Thrown> {
    let account = user.get_object_id("_id").map(|id| id.to_hex()).unwrap_or_default();
    let live = crate::servers::live(app).await;
    let said = sandboxes_everywhere(app, &account, &live).await;
    // Every family with the runtime its code runs on by default, then the other runtimes the account uses : the ones
    // its settings name, and the ones its code names.
    let mut shown: Vec<(Environment, bool)> = Family::ALL
        .into_iter()
        .filter_map(|family| environment_of_family(app, user, family))
        .map(|environment| (environment, true))
        .collect();
    let listed: crate::FastSet<String> = shown.iter().map(|(environment, _)| environment.key.clone()).collect();
    shown.extend(
        environments_in_use(app, user)
            .await?
            .into_iter()
            .filter(|environment| !listed.contains(&environment.key))
            .map(|environment| (environment, false)),
    );
    let place = |family: Family| Family::ALL.iter().position(|each| *each == family).unwrap_or(usize::MAX);
    shown.sort_by_key(|(environment, is_default)| (place(environment.runtime.family()), !*is_default));
    // The environments code of the account runs in : only their images are made ready before a run needs them.
    let mut needed: crate::FastSet<String> =
        environments_of_code(app, user).await?.into_iter().map(|environment| environment.key).collect();
    // The Edge Functions of the project of the account, in a sandbox of their own.
    if let Some(environment) = sandbox_functions::needed(app, user) {
        needed.insert(environment.key.clone());
        shown.push((environment, false));
    }
    let mut environments = Vec::with_capacity(shown.len());
    for (environment, is_default) in shown {
        let running =
            said.first().map(|(_, here)| sandboxes_of_environment(here, &environment.key)).unwrap_or_default();
        let on: Document = said
            .iter()
            .map(|(server, list)| (server.clone(), Bson::Array(sandboxes_of_environment(list, &environment.key))))
            .collect();
        environments.push(Bson::Document(doc! {
            "family": environment.runtime.family().name(),
            "runtime": environment.runtime.name(),
            // Whether code of the family which names no runtime runs here.
            "isDefault": is_default,
            // Whether code of the account runs here : the image is made ready before a run needs it. Without code it
            // is downloaded and built when code of the language is saved, or runs.
            "needed": needed.contains(&environment.key),
            "key": &environment.key,
            "version": environment.version(),
            "baseImage": environment.base_image(),
            "packages": crate::num::saturating_i64(environment.packages.len()),
            "builds": builds_of(app, &account, &environment.key).await,
            "sandboxes": running,
            "sandboxesOn": on,
            // What a sandbox of it may take of its server, the runners it opens on this one, and how often its code ran
            // out of memory in the last week, by server.
            "resources": sandbox_resources::shown(&environment.resources),
            "mostRunners": crate::num::saturating_i64(app.sandboxes.most_runners_of(&environment)),
            "outOfMemory": sandbox_resources::told_of(app, &account, &environment.key).await,
        }));
    }
    // The groups of separate sandboxes : what a sandbox of each may take, with what the custom APIs of the group say of it
    // themselves (`own`), and what it takes.
    let mut groups = Vec::new();
    for (environment, settings) in groups_of(app, user).await? {
        let key = &environment.key;
        groups.push(Bson::Document(doc! {
            "name": group_of(Some(&settings)).unwrap_or_default(),
            "key": key,
            "family": environment.runtime.family().name(),
            "runtime": environment.runtime.name(),
            "sandboxCount": crate::num::saturating_i64(sandbox_count(app, user, Some(&settings))),
            "own": sandbox_resources::Said::read(&settings).written(),
            "resources": sandbox_resources::shown(&environment.resources),
            "mostRunners": crate::num::saturating_i64(app.sandboxes.most_runners_of(&environment)),
            "outOfMemory": sandbox_resources::told_of(app, &account, key).await,
            "sandboxes": said.first().map(|(_, here)| sandboxes_of_environment(here, key)).unwrap_or_default(),
        }));
    }
    // The servers the states come from, the ones which are there, and the ones the account keeps settings for.
    let mut ids: Vec<String> = environments
        .iter()
        .filter_map(|environment| {
            environment.as_document().and_then(|environment| environment.get_document("builds").ok())
        })
        .flat_map(|builds| builds.keys().cloned())
        .collect();
    ids.extend(live.iter().map(|server| server.id.clone()));
    let kept = kept_servers(user);
    ids.extend(kept.iter().map(|(id, _)| id.clone()));
    ids.push(app.server.id.clone());
    ids.sort_unstable();
    ids.dedup();
    let described = crate::servers::described(app, &ids).await;
    let servers: Document =
        ids.iter().map(|id| (id.clone(), Bson::Document(server_of(app, id, &live, &described, &kept)))).collect();
    let cores = am_settings::machine_cores();
    let idle = idle_after(app, user);
    Ok(doc! {
        "server": &app.server.id,
        "servers": servers,
        // The sandboxes of a language of the account on this server, the most runners each of them opens (the cores of
        // this server), and the time an idle one stays here.
        "sandboxCount": crate::num::saturating_i64(sandbox_count(app, user, None)),
        "automaticCount": crate::num::saturating_i64(AUTOMATIC_COUNT),
        "cores": crate::num::saturating_i64(cores),
        "idleMinutes": minutes_of(idle),
        "defaultIdleMinutes": minutes_of(installation_idle(app)),
        "environments": environments,
        "groups": groups,
        // The Supabase project of the account this server runs : its Edge Functions, and where they run now.
        "edgeFunctions": sandbox_functions::shown(app, user).await,
    })
}

/// The minutes a time of idle sandboxes is, as the panel shows it : 0 for never.
fn minutes_of(idle: Duration) -> f64 {
    if idle == Duration::MAX { 0.0 } else { idle.as_secs_f64() / 60.0 }
}

/// The servers an account keeps settings for (`settings.sandbox.servers`) : their ids, with the name each had then.
fn kept_servers(user: &Document) -> Vec<(String, String)> {
    let Some(Ok(servers)) = sandbox_settings(user).map(|sandbox| sandbox.get_array("servers")) else {
        return Vec::new();
    };
    servers
        .iter()
        .filter_map(Bson::as_document)
        .filter_map(|settings| Some((text_of(settings, "server")?, text_of(settings, "name").unwrap_or_default())))
        .collect()
}

/// A server as the page of the sandboxes shows it : its name and address, whether it is there now, its cores (the most
/// runners each sandbox opens there), the sandbox count when the count is automatic, and how long an idle sandbox stays
/// there when the account says nothing (0 : never). What a server which is not there any more said of itself is gone after a minute : its
/// name is then the one the settings of the account kept.
fn server_of(
    app: &App,
    id: &str,
    live: &[crate::servers::Server],
    described: &crate::FastMap<String, crate::servers::Server>,
    kept: &[(String, String)],
) -> Document {
    let is_live = live.iter().any(|server| server.id == id);
    let known = if id == app.server.id {
        Some(&app.server)
    } else {
        live.iter().find(|server| server.id == id && server.threads > 0).or_else(|| described.get(id))
    };
    let kept_name =
        kept.iter().find(|(kept, _)| kept == id).map(|(_, name)| name.as_str()).filter(|name| !name.is_empty());
    let name = known.map(|known| known.name.as_str()).filter(|name| !name.is_empty()).or(kept_name).unwrap_or(id);
    let cores = known.map(|known| known.threads).filter(|cores| *cores > 0);
    let number = |value: Option<i64>| value.map_or(Bson::Null, Bson::Int64);
    doc! {
        "name": name,
        "address": known.map(|known| known.address.as_str()).unwrap_or_default(),
        "version": known.map(|known| known.version.as_str()).unwrap_or_default(),
        "live": is_live,
        "cores": number(cores.and_then(|cores| i64::try_from(cores).ok())),
        "memoryMb": number(known.and_then(|known| known.memory_mb).and_then(|mb| i64::try_from(mb).ok())),
        "automaticCount": crate::num::saturating_i64(AUTOMATIC_COUNT),
        "defaultIdleMinutes": known
            .and_then(|known| known.sandbox_idle_seconds)
            .map_or(Bson::Null, |seconds| Bson::Double(Duration::from_secs(seconds).as_secs_f64() / 60.0)),
    }
}

/// Makes the image of an environment of an account ready now (`POST /api/sites/sandbox/rebuild`) : its sandboxes are
/// made anew on every server, and the images are built. `runtime` : the runtime of the family whose image is asked
/// for, the one its code runs on by default when none is named. `of_functions` : the one of the Edge Functions of the
/// project of the account.
///
/// # Errors
///
/// A family API Maker does not know, a runtime which is none of the family.
pub async fn rebuild(
    app: &Arc<App>,
    user: &Document,
    family: &str,
    runtime: Option<&str>,
    of_functions: bool,
) -> Result<Document, Thrown> {
    let Some(family) = Family::of_name(family) else {
        return Err(Thrown::bad_request(format!("'{family}' is no family of languages.")));
    };
    let account = user.get_object_id("_id").map(|id| id.to_hex()).unwrap_or_default();
    app.events.cluster_event("REMOVE_SANDBOX_OF_ADMIN_USER", serde_json::json!({ "adminId": account })).await;
    let of_functions = of_functions.then(|| sandbox_functions::environment(app, user)).flatten();
    let environment = match of_functions {
        Some(environment) => environment,
        None => environment_of(app, user, family, runtime, None)?,
    };
    let image =
        app.sandboxes.host().image_name(&environment).await.map_err(|error| Thrown::exception(error.to_string()))?;
    Ok(doc! { "family": family.name(), "runtime": environment.runtime.name(), "image": image, "status": status::OK })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(sandbox: Document) -> Document {
        doc! { "_id": bson::oid::ObjectId::new(), "settings": { "sandbox": sandbox } }
    }

    #[test]
    fn a_state_of_the_board_is_kept_only_for_its_own_image() {
        let built = r#"{"state":"ready","image":"am/sandbox-rs:83e4d3fe543d59ca","log":"npm install 'qrcode@1.5.4'"}"#;
        assert!(is_about(built, "am/sandbox-rs:83e4d3fe543d59ca"));
        // The settings went back to an image built before : the state of the other image is no state of this one
        assert!(!is_about(built, "am/sandbox-rs:0b1d2c3e4f5a6b7c"));
        assert!(!is_about("not json", "am/sandbox-rs:83e4d3fe543d59ca"));
        assert!(!is_about(r#"{"state":"ready"}"#, "am/sandbox-rs:83e4d3fe543d59ca"));
    }

    #[tokio::test]
    async fn an_account_without_settings_runs_the_default_runtime_of_each_family() {
        let (app, _root) = crate::testing::app().await;
        let plain = doc! { "_id": bson::oid::ObjectId::new() };
        let javascript = environment_of_family(&app, &plain, Family::JavaScript).expect("JavaScript");
        assert_eq!(javascript.runtime.name(), "node");
        assert_eq!(javascript.key, "node", "the sandboxes of an environment are the ones of its runtime");
        assert!(javascript.packages.is_empty() && javascript.dockerfile.is_none());
        assert_eq!(javascript.version(), javascript.runtime.default_version());
        // Only JavaScript is named for an account which names nothing : hooks and settings are TypeScript.
        let named: Vec<String> =
            named_environments(&app, &plain).into_iter().map(|environment| environment.key).collect();
        assert_eq!(named, ["node"]);
    }

    #[tokio::test]
    async fn every_runtime_of_a_family_has_an_environment_of_its_own() {
        let (app, _root) = crate::testing::app().await;
        let account = user(doc! { "environments": { "javascript": {
            "runtime": "node", "version": "22", "dockerfile": "FROM {{AM_BASE_IMAGE}}\n{{AM_RUNNER}}",
            "packages": [{ "name": "lodash", "version": "4.17.21" }],
            "runtimes": { "bun": { "version": "1.3" }, "node": 5 },
        } } });
        let of = |runtime: Option<&str>| {
            environment_of_runtime(&app, &account, Family::JavaScript, runtime).expect("an environment")
        };
        // Code which names no runtime runs on the one of the family : with what the family says of it.
        let node = of(None);
        assert_eq!((node.runtime.name(), node.version(), node.key.as_str()), ("node", "22", "node"));
        assert!(node.dockerfile.is_some());
        assert_eq!(of(Some("node")), node);
        assert_eq!(of(Some(" Node ")), node, "a name is read as a person writes it");
        // Another runtime of the family : its own version and Dockerfile, the packages of the family.
        let bun = of(Some("bun"));
        assert_eq!((bun.runtime.name(), bun.version(), bun.key.as_str()), ("bun", "1.3", "bun"));
        assert_eq!(bun.dockerfile, None, "the Dockerfile of Node.js is not the one of Bun");
        assert_eq!(bun.packages, node.packages);
        // A runtime the settings say nothing of : its default version, the packages of the family.
        let quiet = user(
            doc! { "environments": { "javascript": { "version": "22", "packages": [{ "name": "lodash", "version": "4.17.21" }] } } },
        );
        let bun = environment_of_runtime(&app, &quiet, Family::JavaScript, Some("bun")).expect("an environment");
        assert_eq!(
            (bun.runtime.name(), bun.version(), bun.key.as_str()),
            ("bun", bun.runtime.default_version(), "bun")
        );
        assert!(bun.dockerfile.is_none());
        assert_eq!(bun.packages.len(), 1);
        // Deno, which the settings say nothing of : it may do everything in its sandbox.
        let deno = of(Some("deno"));
        assert_eq!(
            (deno.runtime.name(), deno.version(), deno.key.as_str()),
            ("deno", deno.runtime.default_version(), "deno")
        );
        assert!(deno.permissions.is_empty() && deno.packages == node.packages);
        // A runtime of another family, or none at all, is the one of the family.
        assert_eq!(of(Some("python")).runtime.name(), "node");
        assert_eq!(of(Some("tinygo")).runtime.name(), "node");
        // Settings of its own win over the ones of the family for the default runtime too.
        let own = user(
            doc! { "environments": { "javascript": { "runtime": "bun", "version": "1.2", "runtimes": { "bun": { "version": "1.4" } } } } },
        );
        assert_eq!(environment_of_family(&app, &own, Family::JavaScript).expect("an environment").version(), "1.4");
        assert_eq!(default_runtime_of(&app, &own, Family::JavaScript).map(|runtime| runtime.name()), Some("bun"));
        // The environments the settings name : the default one of each family, then the other runtimes they keep.
        let named: Vec<String> =
            named_environments(&app, &account).into_iter().map(|environment| environment.key).collect();
        assert_eq!(named, ["node", "bun"]);
    }

    /// What code on Deno may do : beside its version, for the default runtime of the family and for another one alike. A
    /// group of separate sandboxes says it over that, kind by kind.
    #[tokio::test]
    async fn what_code_on_deno_may_do_is_said_beside_its_version_and_by_its_group() {
        use am_sandbox::permissions::Allowed;

        let (app, _root) = crate::testing::app().await;
        let own = doc! { "version": "2.9.9", "permissions": { "net": ["api.stripe.com"], "run": false } };
        let beside = user(doc! { "environments": { "javascript": { "runtimes": { "deno": own.clone() } } } });
        let mut first = own;
        first.insert("runtime", "deno");
        let by_default = user(doc! { "environments": { "javascript": first } });
        for account in [&beside, &by_default] {
            let deno = environment_of_runtime(&app, account, Family::JavaScript, Some("deno")).expect("Deno");
            assert_eq!(deno.permissions.key(), "net=api.stripe.com;run=-");
            // Node.js asks nobody : nothing of it is its own.
            let node = environment_of_runtime(&app, account, Family::JavaScript, Some("node")).expect("Node.js");
            assert!(node.permissions.is_empty());
        }
        let group = doc! {
            "enableSeparateSandboxForThis": "payments", "runtime": "deno", "permissions": { "run": ["ffmpeg"], "env": false },
        };
        let payments = environment_of(&app, &beside, Family::JavaScript, None, Some(&group)).expect("a group");
        assert_eq!(payments.key, "group:payments:deno");
        assert_eq!(payments.permissions.key(), "net=api.stripe.com;env=-;run=ffmpeg");
        assert_eq!(payments.permissions.get(Kind::Run), Some(&Allowed::Only(vec!["ffmpeg".to_owned()])));

        // The custom APIs of a group say it together : each kind once, or the same in each.
        let member = |name: &'static str, permissions: Document| {
            (name, doc! { "enableSeparateSandboxForThis": "payments", "permissions": permissions })
        };
        let said =
            [member("pay", doc! { "net": ["b", "a"] }), member("refund", doc! { "net": ["a", "b"], "run": false })];
        let members: Vec<Member<'_>> =
            said.iter().map(|(name, separate)| Member { name, runtime: Some("deno"), separate }).collect();
        let together = merged("payments", Some("deno"), &members);
        assert_eq!(together.get_document("permissions").ok(), Some(&doc! { "net": ["b", "a"], "run": false }));
        let saving = |permissions: Document| {
            let separate = doc! { "enableSeparateSandboxForThis": "payments", "permissions": permissions };
            conflict_of(&app, &beside, Family::JavaScript, ("payments", Some("deno"), &separate), &members)
        };
        assert_eq!(saving(doc! { "net": ["a", "b"], "read": false }), None);
        let refused = saving(doc! { "run": true }).expect("another word for the same sandboxes");
        assert!(refused.contains("'refund'") && refused.contains("another permission of 'run'"), "{refused}");
    }

    #[tokio::test]
    async fn what_a_sandbox_may_take_is_said_for_every_runtime_for_one_and_for_a_group() {
        let (app, _root) = crate::testing::app().await;
        let account = user(doc! {
            "resources": { "memoryMb": 1024, "processors": 2, "sharedMemoryMb": 256 },
            "environments": { "javascript": {
                "runtime": "node", "resources": { "memoryMb": 2048, "runners": 4 },
                "runtimes": { "bun": { "version": "1", "resources": { "memoryMb": 0, "runnerMemoryMb": 512 } }, "deno": { "version": "2.9.9" } },
            } },
        });
        let of = |runtime: &str, separate: Option<&Document>| {
            environment_of(&app, &account, Family::JavaScript, Some(runtime), separate)
                .expect("an environment")
                .resources
        };
        let all = am_sandbox::Resources {
            memory_mb: Some(1024),
            processors: Some(2.0),
            shared_memory_mb: Some(256),
            ..am_sandbox::Resources::default()
        };
        // The default runtime of the family says it beside its version, another one under its name ; what neither says is
        // what every runtime has.
        assert_eq!(of("node", None), am_sandbox::Resources { memory_mb: Some(2048), runners: Some(4), ..all });
        assert_eq!(of("bun", None), am_sandbox::Resources { memory_mb: None, runner_memory_mb: Some(512), ..all });
        assert_eq!(of("deno", None), all);
        // A group has the ones of its runtime, with its own over them ; settings which name no group say nothing.
        let group = doc! { "enableSeparateSandboxForThis": "browser", "runtime": "bun", "resources": { "memoryMb": 4096, "processors": 0, "sharedMemoryMb": 2048 } };
        let of_group = of("node", Some(&group));
        assert_eq!(
            (of_group.memory_mb, of_group.processors, of_group.runner_memory_mb, of_group.shared_memory_mb),
            (Some(4096), None, Some(512), Some(2048))
        );
        assert_eq!(of("node", Some(&doc! { "resources": { "memoryMb": 4096 } })), of("node", None));
        // No runtime gets less than it runs in, and its image is the same whatever it may take.
        for runtime in app.sandboxes.runtimes().all() {
            let small = user(doc! { "resources": { "memoryMb": 128, "runnerMemoryMb": 64 } });
            let environment = environment_of_family(&app, &small, runtime.family()).expect("an environment");
            assert_eq!(environment.resources.memory_mb, Some(environment.runtime.needs().sandbox));
        }
        assert!(
            environment_of_family(&app, &doc! {}, Family::JavaScript).expect("an environment").resources.is_empty()
        );
    }

    #[tokio::test]
    async fn resources_no_sandbox_can_have_are_refused_wherever_they_are_said() {
        let (app, _root) = crate::testing::app().await;
        let refused = |sandbox: Document| refusal(&app, &sandbox).unwrap_or_default();
        let javascript = |of: Document| refused(doc! { "environments": { "javascript": of } });
        assert_eq!(refused(doc! { "resources": { "memoryMb": 512, "processors": 0.5, "runners": 0 } }), "");
        assert_eq!(
            javascript(
                doc! { "runtime": "node", "resources": { "memoryMb": 256 }, "runtimes": { "bun": { "resources": { "runners": 8 } } } }
            ),
            ""
        );
        assert!(refused(doc! { "resources": { "memoryMb": 1 } }).contains("from 128"));
        assert!(refused(doc! { "resources": { "cpu": 1 } }).contains("'cpu' is no resource of a sandbox"));
        assert!(javascript(doc! { "resources": { "processors": -1 } }).contains("from 0.1"));
        assert!(
            javascript(doc! { "runtimes": { "bun": { "resources": { "runnerMemoryMb": 64 } } } })
                .contains("A runner of Bun needs 96 MB")
        );
        // Of a group : only with its name, and as its runtime can run in them.
        let of_group = |separate: Document| {
            refuse_separate(&app, &doc! {}, Family::JavaScript, None, Some(&separate), None).unwrap_or_default()
        };
        assert!(of_group(doc! { "resources": { "memoryMb": 512 } }).contains("names its resources but no group"));
        let named =
            |resources: Document| of_group(doc! { "enableSeparateSandboxForThis": "a", "resources": resources });
        assert_eq!(named(doc! { "memoryMb": 512, "sharedMemoryMb": 1024 }), "");
        assert!(named(doc! { "memoryMb": 512, "runnerMemoryMb": 1024 }).contains("than its sandbox (512 MB)"));
    }

    #[tokio::test]
    async fn code_runs_on_the_runtime_it_names_when_it_is_one_of_its_language() {
        let (app, _root) = crate::testing::app().await;
        let account = user(doc! { "environments": { "javascript": { "runtime": "bun" } } });
        let name = |family, named| runtime_of(&app, &account, family, named).map(|runtime| runtime.name());
        assert_eq!(name(Family::JavaScript, None), Ok("bun"));
        assert_eq!(name(Family::JavaScript, Some("")), Ok("bun"));
        assert_eq!(name(Family::JavaScript, Some("bun")), Ok("bun"));
        assert_eq!(name(Family::JavaScript, Some("NODE")), Ok("node"));
        assert_eq!(
            name(Family::JavaScript, Some("tinygo")),
            Err("'tinygo' is no known runtime. The runtimes of JavaScript / TypeScript : node, bun, deno.".to_owned())
        );
        assert_eq!(name(Family::JavaScript, Some("deno")), Ok("deno"));
        // The environment of code, and of code of a group of separate sandboxes.
        let of = |runtime: Option<&str>, separate: Option<&Document>| {
            environment_of(&app, &account, Family::JavaScript, runtime, separate)
        };
        assert_eq!(of(Some("node"), None).expect("an environment").key, "node");
        assert!(of(Some("python"), None).is_err());
        assert!(of(Some("tinygo"), None).is_err());
        assert_eq!(of(Some("deno"), None).expect("an environment").key, "deno");
        let group = doc! { "enableSeparateSandboxForThis": "reports" };
        assert_eq!(of(Some("node"), Some(&group)).expect("an environment").key, "group:reports");
        assert_eq!(of(Some("bun"), Some(&group)).expect("an environment").key, "group:reports:bun");
        assert_eq!(
            of(None, Some(&group)).expect("an environment").key,
            "group:reports:bun",
            "the runtime of the account"
        );
        assert!(of(Some("tinygo"), Some(&group)).is_err());
        assert_eq!(of(Some("deno"), Some(&group)).expect("an environment").key, "group:reports:deno");
        // The runtime the group names wins over the one of the code.
        let group = doc! { "enableSeparateSandboxForThis": "reports", "runtime": "bun" };
        let environment = of(Some("node"), Some(&group)).expect("an environment");
        assert_eq!((environment.runtime.name(), environment.key.as_str()), ("bun", "group:reports:bun"));
        // A group which names what is no runtime keeps the one of its code.
        let group = doc! { "enableSeparateSandboxForThis": "reports", "runtime": "tinygo" };
        let environment = of(Some("node"), Some(&group)).expect("an environment");
        assert_eq!((environment.runtime.name(), environment.key.as_str()), ("node", "group:reports"));
        // A group names a version of its runtime API Maker runs : an older one is refused in words.
        let refused = |runtime: Option<&str>, separate: Document| {
            refuse_separate(&app, &account, Family::JavaScript, runtime, Some(&separate), None)
        };
        assert_eq!(refused(Some("node"), doc! { "enableSeparateSandboxForThis": "reports", "version": "22" }), None);
        assert_eq!(
            refused(Some("node"), doc! { "enableSeparateSandboxForThis": "reports", "version": "18" }).as_deref(),
            Some("Node.js 18 is too old : Node.js 20 and later are supported.")
        );
        assert_eq!(
            refused(Some("bun"), doc! { "enableSeparateSandboxForThis": "reports", "version": "0.8.1" }).as_deref(),
            Some("Bun 0.8.1 is too old : Bun 1.0 and later are supported.")
        );
        // The runtime of the group is the one its version is of; a group without a version refuses nothing.
        assert!(
            refused(
                Some("node"),
                doc! { "enableSeparateSandboxForThis": "reports", "runtime": "bun", "version": "0.8" }
            )
            .is_some_and(|said| said.starts_with("Bun 0.8"))
        );
        assert_eq!(refused(None, doc! { "enableSeparateSandboxForThis": "reports" }), None);
        // A version named without a group would change nothing : it is refused, with what to do.
        assert!(
            refused(None, doc! { "version": "18" })
                .is_some_and(|said| said.starts_with("separateSandboxSettings names its version but no group")),
        );
    }

    #[test]
    fn the_runtimes_the_code_of_an_item_names_are_found_where_code_is() {
        let item = doc! {
            "codeLanguage": "typescript", "codeRuntime": "Bun",
            "reqBodySchema": { "codeLanguage": "go", "codeRuntime": "go" },
            "versions": [
                { "codeLanguage": "typescript", "codeRuntime": "node", "preHooks": [{ "codeLanguage": "php", "codeRuntime": "php" }, { "codeLanguage": "php" }] },
                { "codeRuntime": "bun" },
            ],
            "eventListeners": [{ "codeLanguage": "rust", "codeRuntime": "rust", "versions": [{ "codeLanguage": "csharp", "codeRuntime": "dotnet" }] }],
        };
        let mut found = Vec::new();
        runtimes_named(&item, &mut found);
        let names: Vec<(&str, &str)> =
            found.iter().map(|(family, runtime)| (family.name(), runtime.as_str())).collect();
        // Code of another language names no runtime of this server.
        assert_eq!(names, [("javascript", "bun"), ("javascript", "node")]);
        // Code which names no runtime names none : it runs on the one of the settings of its account.
        let mut found = Vec::new();
        runtimes_named(&doc! { "codeLanguage": "python" }, &mut found);
        assert_eq!(found, []);
    }

    /// Only code which runs in a sandbox needs the image of one : the code of what is in use, in a sandbox of the
    /// account, with a line in it.
    #[test]
    fn only_code_which_runs_in_a_sandbox_needs_one() {
        let found = |item: &Document| -> Vec<(&'static str, Option<String>)> {
            let mut found = Vec::new();
            code_in_sandboxes(item, &HeldBy::default(), &mut found);
            found.into_iter().map(|(family, runtime)| (family.name(), runtime)).collect()
        };
        let javascript = |runtime: Option<&str>| ("javascript", runtime.map(str::to_owned));
        // A custom API of TypeScript : the sandboxes of JavaScript, on the runtime it names, else on the default one.
        assert_eq!(found(&doc! { "functionCode": "x", "functionCodeJS": "x" }), [javascript(None)]);
        assert_eq!(
            found(&doc! { "codeLanguage": "typescript", "codeRuntime": "Bun", "functionCodeJS": "x" }),
            [javascript(Some("bun"))]
        );
        // Its versions and their hooks are written in its language : Python, once. A version which is not the one in
        // use runs nothing, whatever it is written in.
        let python = doc! {
            "codeLanguage": "python", "functionCode": "def main(g): pass",
            "versions": [
                { "isActive": true, "apiCodeStr": "def main(g): pass", "preHooks": [{ "hookCode": "def main(g): pass" }] },
                { "isActive": false, "codeLanguage": "go", "apiCodeStr": "package main" },
            ],
        };
        // Code of another language runs in no sandbox.
        assert!(found(&python).is_empty());
        // Removed, switched off, on the machine of the server, in a group of separate sandboxes, without a line, or
        // settings only : no sandbox of the account.
        for item in [
            doc! { "active": false, "functionCodeJS": "x" },
            doc! { "isActive": false, "schedulerCodeJS": "x" },
            doc! { "runOnNativeProcess": true, "functionCodeJS": "x" },
            doc! { "separateSandboxSettings": { "enableSeparateSandboxForThis": "reports" }, "functionCodeJS": "x" },
            doc! { "functionCode": "  \n", "functionCodeJS": "" },
            doc! { "name": "orders", "codeLanguage": "typescript" },
            // The Basic Info of a token generator : the server runs it itself.
            doc! { "dbTokenGeneratorCode": "let generator = {};" },
        ] {
            assert_eq!(found(&item), [], "{item}");
        }
        // A hook which runs in a sandbox under an item which runs on the machine of the server : it says so itself.
        let mixed = doc! {
            "runOnNativeProcess": true, "functionCodeJS": "x",
            "versions": [{ "isActive": true, "preHooks": [{ "hookCodeJS": "y" }, { "runOnNativeProcess": false, "hookCodeJS": "z" }] }],
        };
        assert_eq!(found(&mixed), [javascript(None)]);
        // The listeners of an event, each in its language : the event itself holds no code.
        let event = doc! {
            "name": "order placed",
            "eventListeners": [
                { "codeLanguage": "javascript", "codeRuntime": "bun", "apiCodeStrJS": "x" },
                { "apiCodeStr": "x" },
                { "codeLanguage": "typescript", "apiCodeStr": " ", "apiCodeStrJS": "" },
                { "runOnNativeProcess": true, "apiCodeStrJS": "x" },
                { "isActive": false, "apiCodeStrJS": "x" },
                // Code of a language this server does not run needs no sandbox.
                { "codeLanguage": "go", "apiCodeStr": "package main" },
            ],
        };
        assert_eq!(found(&event), [javascript(Some("bun")), javascript(None)]);
        // The generators and the validator of an auth provider run in its sandboxes.
        assert_eq!(found(&doc! { "dbTokenGeneratorCode": "x", "fieldsGeneratorFunCode": "x" }), [javascript(None)]);
        assert!(found(&doc! { "codeLanguage": "java", "dbTokenGeneratorCode": "x" }).is_empty());
        assert_eq!(found(&doc! { "customTokenValidatorFunJS": "x" }), [javascript(None)]);
        // The hooks of an instance, each with its language.
        let hooks = doc! {
            "preHooks": [{ "codeLanguage": "php", "hookCodeJS": "<?php" }, { "isActive": false, "hookCodeJS": "x" }],
            "postHooks": [{ "hookCodeJS": "x" }],
        };
        assert_eq!(found(&hooks), [javascript(None)]);
    }

    /// The environments of the code of an account : each once, in the order of the families, whatever the settings
    /// name. The page saves settings for every family : they make no image needed.
    #[tokio::test]
    async fn the_code_of_an_account_needs_the_environments_of_its_languages_only() {
        let (app, _root) = crate::testing::app().await;
        let account = user(doc! { "environments": { "javascript": { "runtime": "node" } } });
        let keys = |found: Vec<(Family, Option<String>)>| -> Vec<String> {
            environments_needed(&app, &account, found).into_iter().map(|environment| environment.key).collect()
        };
        assert_eq!(keys(Vec::new()), Vec::<String>::new(), "no code : no image");
        let found = vec![
            (Family::JavaScript, Some("bun".to_owned())),
            (Family::JavaScript, None),
            (Family::JavaScript, Some("node".to_owned())),
        ];
        assert_eq!(keys(found), ["bun", "node"]);
        // A runtime which is none of the family of its code runs nothing.
        let none =
            vec![(Family::JavaScript, Some("tinygo".to_owned())), (Family::JavaScript, Some("python".to_owned()))];
        assert_eq!(keys(none), Vec::<String>::new());
        // An account whose JavaScript runs on Bun needs no image of Node.js for it.
        let on_bun = user(doc! { "environments": { "javascript": { "runtime": "bun" } } });
        let needed: Vec<String> = environments_needed(&app, &on_bun, vec![(Family::JavaScript, None)])
            .into_iter()
            .map(|environment| environment.key)
            .collect();
        assert_eq!(needed, ["bun"]);
    }

    /// What the code of an account runs on, read from its items and its schemas, and said by the overview of the
    /// page : the images of the other runtimes are not needed. With a scratch MongoDB and Redis
    /// (`crate::testing::installation`).
    #[tokio::test]
    async fn only_the_runtimes_the_code_of_an_account_runs_on_need_an_image() {
        let Some((app, _root)) = crate::testing::installation("sandbox_env_needed").await else { return };
        let every_family: Document =
            Family::ALL.iter().map(|family| (family.name().to_owned(), Bson::Document(doc! {}))).collect();
        let account = |id: bson::oid::ObjectId| {
            doc! { "_id": id, "settings": { "sandbox": { "environments": every_family.clone() } } }
        };
        let (coded, schemas_only, plain, other) = (
            bson::oid::ObjectId::new(),
            bson::oid::ObjectId::new(),
            bson::oid::ObjectId::new(),
            bson::oid::ObjectId::new(),
        );
        let database = app.meta.database();
        database
            .collection::<Document>(collection::CUSTOM_APIS)
            .insert_many([
                doc! { "user": coded, "active": true, "name": "orders", "functionCodeJS": "x" },
                doc! { "user": coded, "active": true, "name": "native", "codeLanguage": "typescript", "codeRuntime": "bun", "runOnNativeProcess": true, "functionCodeJS": "x" },
                doc! { "user": coded, "active": false, "name": "removed", "codeRuntime": "bun", "functionCodeJS": "x" },
                doc! { "user": other, "active": true, "name": "of another account", "codeRuntime": "bun", "functionCodeJS": "x" },
                // A custom API of a group of separate sandboxes : the group has an image of its own, not Bun of the account.
                doc! { "user": coded, "active": true, "name": "reports", "codeRuntime": "bun", "functionCodeJS": "x", "separateSandboxSettings": { "enableSeparateSandboxForThis": "reports" } },
            ])
            .await
            .expect("custom APIs");
        database
            .collection::<Document>(collection::EVENTS)
            .insert_one(doc! { "user": coded, "active": true, "name": "placed", "eventListeners": [{ "codeLanguage": "typescript", "codeRuntime": "bun", "apiCodeStrJS": "x" }] })
            .await
            .expect("an event");
        let function = doc! { "__type": "string", "validations": { "validatorFun": "(value) => !!value" } };
        database
            .collection::<Document>(collection::SCHEMAS)
            .insert_many([
                doc! { "user": schemas_only, "active": true, "properties": { "name": function } },
                doc! { "user": plain, "active": true, "properties": { "name": { "__type": "string", "validations": { "required": true } } } },
            ])
            .await
            .expect("schemas");
        let keys = async |id: bson::oid::ObjectId| -> Vec<String> {
            environments_of_code(&app, &account(id))
                .await
                .expect("read")
                .into_iter()
                .map(|environment| environment.key)
                .collect()
        };
        assert_eq!(keys(coded).await, ["node", "bun"]);
        // What the settings make ready, and what the hourly removal keeps : with the group.
        let needed: Vec<String> = environments_needed_by(&app, &account(coded))
            .await
            .expect("read")
            .into_iter()
            .map(|environment| environment.key)
            .collect();
        assert_eq!(needed, ["node", "bun", "group:reports:bun"]);
        // The functions of the columns of a schema are called in a sandbox of JavaScript.
        assert_eq!(keys(schemas_only).await, ["node"]);
        // Settings of every family, no code : no image.
        assert_eq!(keys(plain).await, Vec::<String>::new());

        // The page shows every runtime in use, and which of them the code needs.
        let needed_of = async |id: bson::oid::ObjectId| -> Vec<(String, bool)> {
            overview(&app, &account(id))
                .await
                .expect("the overview")
                .get_array("environments")
                .expect("the environments")
                .iter()
                .filter_map(Bson::as_document)
                .map(|environment| {
                    (
                        environment.get_str("key").unwrap_or_default().to_owned(),
                        environment.get_bool("needed").unwrap_or(true),
                    )
                })
                .collect()
        };
        let needed = needed_of(coded).await;
        for (key, is_needed) in [("node", true), ("bun", true)] {
            assert!(needed.contains(&(key.to_owned(), is_needed)), "{key} : {needed:?}");
        }
        let needed = needed_of(plain).await;
        assert!(needed.contains(&("node".to_owned(), false)), "{needed:?}");
    }

    /// What a sandbox of each runtime and of each group may take, and how often code ran out of memory there : what the page
    /// of the sandboxes shows. With a scratch MongoDB and Redis (`crate::testing::installation`).
    #[tokio::test]
    async fn the_page_is_told_what_each_sandbox_may_take_and_how_often_code_ran_out_of_memory() {
        let Some((app, _root)) = crate::testing::installation("sandbox_env_resources").await else { return };
        let id = bson::oid::ObjectId::new();
        let account = doc! { "_id": id, "settings": { "sandbox": {
            "resources": { "memoryMb": 1024, "processors": 0.5 },
            "environments": { "javascript": { "runtime": "node", "resources": { "runners": 6 }, "runtimes": { "bun": { "version": "" } } } },
        } } };
        let group = |name: &str, resources: Document| {
            doc! {
                "user": id, "active": true, "name": name, "codeLanguage": "typescript", "functionCodeJS": "x",
                "separateSandboxSettings": { "enableSeparateSandboxForThis": "browser", "resources": resources },
            }
        };
        app.meta
            .database()
            .collection::<Document>(collection::CUSTOM_APIS)
            .insert_many([group("opens", doc! { "memoryMb": 2048 }), group("prints", doc! { "sharedMemoryMb": 1024 })])
            .await
            .expect("custom APIs");
        let of = |overview: &Document, list: &str, key: &str| -> Document {
            let found = overview.get_array(list).expect("a list").iter().filter_map(Bson::as_document);
            found
                .into_iter()
                .find(|one| one.get_str("key").ok() == Some(key))
                .cloned()
                .unwrap_or_else(|| panic!("{key}"))
        };
        let shown = overview(&app, &account).await.expect("the overview");
        let node = of(&shown, "environments", "node");
        assert_eq!(
            node.get_document("resources").ok(),
            Some(
                &doc! { "memoryMb": 1024_i64, "processors": 0.5, "runners": 6_i64, "runnerMemoryMb": Bson::Null, "sharedMemoryMb": Bson::Null }
            )
        );
        assert_eq!(node.get_i64("mostRunners").ok(), Some(6));
        assert_eq!(node.get_document("outOfMemory").ok(), Some(&doc! {}));
        // Half a processor keeps two runners busy at the most ; a server of one core has one.
        let bun = of(&shown, "environments", "bun");
        assert!(bun.get_i64("mostRunners").is_ok_and(|most| (1..=2).contains(&most)), "{bun}");
        // A group once, with what its custom APIs say together, over what its runtime has.
        assert_eq!(shown.get_array("groups").map(Vec::len).ok(), Some(1));
        let browser = of(&shown, "groups", "group:browser");
        assert_eq!((browser.get_str("name").ok(), browser.get_str("runtime").ok()), (Some("browser"), Some("node")));
        assert_eq!(browser.get_i64("sandboxCount").ok(), Some(1));
        assert_eq!(browser.get_document("own").ok(), Some(&doc! { "memoryMb": 2048_i64, "sharedMemoryMb": 1024_i64 }));
        assert_eq!(
            browser.get_document("resources").ok(),
            Some(
                &doc! { "memoryMb": 2048_i64, "processors": 0.5, "runners": 6_i64, "runnerMemoryMb": Bson::Null, "sharedMemoryMb": 1024_i64 }
            )
        );
        assert_eq!(browser.get_array("sandboxes").ok(), Some(&Vec::new()));

        // Code which ran out of memory is counted where it ran, with the words of the last time ; of this account alone.
        for mb in [1024, 2048] {
            sandbox_resources::ran_out(
                &app,
                &id.to_hex(),
                "group:browser",
                &am_sandbox::OutOfMemory::Sandbox(Some(mb)),
            );
            let started = std::time::Instant::now();
            loop {
                let told = sandbox_resources::told_of(&app, &id.to_hex(), "group:browser").await;
                let told = told
                    .get_document(&app.server.id)
                    .ok()
                    .and_then(|told| told.get_str("why").ok())
                    .unwrap_or_default();
                if told.contains(&format!("may take {} GB", mb / 1024)) {
                    break;
                }
                assert!(started.elapsed() < Duration::from_secs(10), "{told}");
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
        let shown = overview(&app, &account).await.expect("the overview");
        assert_eq!(of(&shown, "environments", "node").get_document("outOfMemory").ok(), Some(&doc! {}));
        let told = of(&shown, "groups", "group:browser").get_document("outOfMemory").cloned().unwrap_or_default();
        let here = told.get_document(&app.server.id).expect("this server");
        assert_eq!(here.get("times").and_then(as_number), Some(2.0), "{here}");
        assert!(here.get("at").and_then(as_number).is_some_and(|at| at > 1.7e12), "{here}");
        assert!(
            sandbox_resources::told_of(&app, &bson::oid::ObjectId::new().to_hex(), "group:browser").await.is_empty()
        );
    }

    #[tokio::test]
    async fn the_settings_of_an_account_use_no_environment() {
        let (app, _root) = crate::testing::app().await;
        // The settings of an account (its schemas, its secrets, the Basic Info of its APIs) are run by the server
        // itself : an account which runs its JavaScript on another runtime has no environment of Node.js for them.
        let javascript = |in_use: &[Environment]| -> Vec<String> {
            in_use
                .iter()
                .filter(|environment| environment.runtime.family() == Family::JavaScript)
                .map(|environment| environment.runtime.name().to_owned())
                .collect()
        };
        let on_bun = user(doc! { "environments": { "javascript": { "runtime": "bun" } } });
        assert_eq!(javascript(&environments_with(&app, &on_bun, Vec::new())), ["bun"]);
        // The runtimes its code names are the other ones it uses, each once.
        let named = vec![
            (Family::JavaScript, "node".to_owned()),
            (Family::JavaScript, "bun".to_owned()),
            (Family::JavaScript, "node".to_owned()),
        ];
        assert_eq!(javascript(&environments_with(&app, &on_bun, named)), ["bun", "node"]);
        // Code which names what is no runtime adds no environment.
        assert_eq!(
            javascript(&environments_with(&app, &on_bun, vec![(Family::JavaScript, "tinygo".to_owned())])),
            ["bun"]
        );
        // An account which says nothing runs its JavaScript on Node.js.
        assert_eq!(javascript(&environments_with(&app, &user(doc! { "environments": {} }), Vec::new())), ["node"]);
    }

    #[tokio::test]
    async fn the_settings_of_a_family_make_its_environment() {
        let (app, _root) = crate::testing::app().await;
        let account = user(doc! { "environments": {
            "javascript": {
                "runtime": "bun", "version": " 1.3 ",
                "packages": [{ "name": "lodash", "version": "4.17.21" }, { "name": "left-pad", "version": "1", "active": false }],
                "dockerfile": "FROM {{AM_BASE_IMAGE}}\n{{AM_RUNNER}}", "env": [{ "name": "TZ", "value": "UTC" }],
            },
            "python": { "runtime": "python", "packages": [{ "name": "requests" }] },
        } });
        let javascript = environment_of_family(&app, &account, Family::JavaScript).expect("JavaScript");
        assert_eq!(javascript.runtime.name(), "bun");
        assert_eq!(javascript.version(), "1.3");
        let packages: Vec<&str> = javascript.packages.iter().map(|package| package.name.as_str()).collect();
        assert_eq!(packages, ["lodash"], "a package which is not in use is not installed");
        assert_eq!(javascript.dockerfile.as_deref(), Some("FROM {{AM_BASE_IMAGE}}\n{{AM_RUNNER}}"));
        // Variables an account saved before (`env`) are no setting any more : nothing of them is in the image.
        let agent = am_sandbox::agent::Program::Image("am/sandbox-agent:test".to_owned());
        let dockerfile = javascript.dockerfile(&agent);
        assert!(!dockerfile.contains("TZ") && !dockerfile.contains("ENV "), "{dockerfile}");
        // A runtime of another family is the default one of this family.
        let wrong = user(doc! { "environments": { "javascript": { "runtime": "python" } } });
        assert_eq!(environment_of_family(&app, &wrong, Family::JavaScript).expect("JavaScript").runtime.name(), "node");
        // Every family the settings name, JavaScript first.
        let named: Vec<String> =
            named_environments(&app, &account).into_iter().map(|environment| environment.key).collect();
        assert_eq!(named, ["bun"]);
    }

    #[tokio::test]
    async fn an_account_of_api_maker_be_keeps_its_packages_of_javascript() {
        let (app, _root) = crate::testing::app().await;
        let legacy = user(doc! { "dependencies": { "nodeJS": [
            { "name": "moment", "version": "2.30.1", "active": true },
            { "name": "old", "version": "1" },
        ] } });
        let javascript = environment_of_family(&app, &legacy, Family::JavaScript).expect("JavaScript");
        let packages: Vec<&str> = javascript.packages.iter().map(|package| package.name.as_str()).collect();
        assert_eq!(packages, ["moment"], "the list of api_maker_be names the packages in use");
        // An environment of JavaScript wins over the list.
        let both = user(
            doc! { "dependencies": { "nodeJS": [{ "name": "moment", "active": true }] }, "environments": { "javascript": {} } },
        );
        assert!(environment_of_family(&app, &both, Family::JavaScript).expect("JavaScript").packages.is_empty());
    }

    #[tokio::test]
    async fn an_automatic_count_is_one_sandbox_whose_runners_grow_to_the_cores_of_the_server() {
        let (app, _root) = crate::testing::app().await;
        assert_eq!(AUTOMATIC_COUNT, 1);
        assert_eq!(app.sandboxes.most_runners(), am_settings::machine_cores(), "as many runners as cores");
        // A count of the account gives that many sandboxes, each of them with the runners of the cores.
        assert_eq!(sandbox_count(&app, &user(doc! { "sandboxCount": 3 }), None), 3);
        assert_eq!(sandbox_count(&app, &user(doc! { "sandboxCount": 0 }), None), 1);
    }

    #[tokio::test]
    async fn the_sandbox_count_is_the_group_then_the_server_then_the_account_then_automatic() {
        let (app, _root) = crate::testing::app().await;
        let automatic = AUTOMATIC_COUNT;
        assert_eq!(sandbox_count(&app, &doc! {}, None), automatic, "nothing said : one sandbox, its runners the cores");
        assert_eq!(sandbox_count(&app, &user(doc! {}), None), automatic);
        // The count of every server : 0 is automatic, what is no number says nothing, 50 at the most.
        let every = |count: Bson| user(doc! { "sandboxCount": count });
        assert_eq!(sandbox_count(&app, &every(Bson::Int32(3)), None), 3);
        assert_eq!(sandbox_count(&app, &every(Bson::Int64(0)), None), automatic);
        assert_eq!(sandbox_count(&app, &every(Bson::Null), None), automatic);
        assert_eq!(sandbox_count(&app, &every(Bson::String("3".to_owned())), None), automatic, "no number");
        assert_eq!(sandbox_count(&app, &every(Bson::Double(2.7)), None), 2);
        assert_eq!(sandbox_count(&app, &user(doc! { "sandboxCount": 70 }), None), 50);
        // The settings of this server win over the ones of every server ; another server's are not its own.
        let here = app.server.id.clone();
        let servers = |count: Bson| {
            user(doc! { "sandboxCount": 3, "servers": [
                { "server": "elsewhere:48246", "name": "other", "sandboxCount": 9 },
                { "server": format!(" {here} "), "name": "this one", "sandboxCount": count },
            ] })
        };
        assert_eq!(sandbox_count(&app, &servers(Bson::Int32(6)), None), 6);
        assert_eq!(sandbox_count(&app, &servers(Bson::Int32(0)), None), automatic, "0 : automatic on this server");
        assert_eq!(sandbox_count(&app, &servers(Bson::Null), None), 3, "nothing : the count of every server");
        assert_eq!(count_on_server(&servers(Bson::Null), "elsewhere:48246"), 9);
        assert_eq!(count_on_server(&servers(Bson::Null), "third:48246"), 3);
        assert_eq!(count_on_server(&user(doc! {}), "third:48246"), 1, "automatic : one sandbox");
        assert_eq!(count_on_server(&user(doc! { "servers": "no list" }), "third:48246"), 1);
        // A group of separate sandboxes keeps its own count.
        let account = servers(Bson::Int32(6));
        let group = |count: Bson| doc! { "enableSeparateSandboxForThis": "reports", "sandboxCount": count };
        assert_eq!(sandbox_count(&app, &account, Some(&group(Bson::Int32(4)))), 4);
        // What is no count is none.
        assert_eq!(sandbox_count(&app, &account, Some(&group(Bson::Int32(0)))), 6);
        // A count of settings which name no group is the count of no sandbox : the ones of the account keep theirs.
        assert_eq!(sandbox_count(&app, &account, Some(&doc! { "sandboxCount": 3 })), 6);
        assert_eq!(
            sandbox_count(&app, &account, Some(&doc! { "enableSeparateSandboxForThis": " ", "sandboxCount": 3 })),
            6
        );
    }

    #[test]
    fn the_page_edits_the_count_of_every_server_and_the_settings_of_each_server_it_can_read() {
        assert_eq!(count_of_every_server(&doc! {}), 0, "automatic");
        assert_eq!(count_of_every_server(&user(doc! { "sandboxCount": 0 })), 0);
        assert_eq!(count_of_every_server(&user(doc! { "sandboxCount": 4 })), 4);
        assert!(server_settings_of(&doc! {}).is_empty());
        assert!(server_settings_of(&user(doc! { "servers": { "a": 1 } })).is_empty());
        let kept = server_settings_of(&user(doc! { "servers": [
            { "server": " one:48246 ", "name": "one", "sandboxCount": 4, "removeSandboxInactiveSinceMinutes": 0 },
            { "server": "two:48246", "sandboxCount": "many", "removeSandboxInactiveSinceMinutes": -2 },
            { "server": "one:48246", "sandboxCount": 9 },
            { "name": "no server" },
            "no object",
            { "server": "three:48246", "sandboxCount": 0, "removeSandboxInactiveSinceMinutes": 2.5 },
        ] }));
        let expected = [
            doc! { "server": "one:48246", "name": "one", "sandboxCount": 4_i64, "removeSandboxInactiveSinceMinutes": 0.0 },
            doc! { "server": "two:48246", "name": "", "sandboxCount": Bson::Null, "removeSandboxInactiveSinceMinutes": Bson::Null },
            doc! { "server": "three:48246", "name": "", "sandboxCount": 0_i64, "removeSandboxInactiveSinceMinutes": 2.5 },
        ];
        assert_eq!(kept, expected.map(Bson::Document));
    }

    #[test]
    fn minutes_of_idle_sandboxes_are_a_time_and_0_is_for_ever() {
        for never in [0.0, -3.0, f64::NAN, f64::INFINITY, 1e300] {
            assert_eq!(idle_of_minutes(never), Duration::MAX, "{never}");
        }
        assert_eq!(idle_of_minutes(0.1), Duration::from_secs(30), "half a minute at the least");
        assert_eq!(idle_of_minutes(1.5), Duration::from_secs(90));
        assert_eq!(idle_of_minutes(5.0), Duration::from_secs(300));
        assert_eq!(idle_of_minutes(525_600.0), Duration::from_secs(525_600 * 60));
        assert!(minutes_of(Duration::MAX).abs() < f64::EPSILON, "0 : never");
        assert!((minutes_of(Duration::from_secs(90)) - 1.5).abs() < f64::EPSILON);
    }

    #[tokio::test]
    async fn an_idle_sandbox_stays_as_long_as_the_server_then_the_account_then_the_installation_says() {
        // The installation keeps idle sandboxes unless its settings say otherwise : an account which says nothing never
        // has one removed for being idle.
        let (keeps, _root) = crate::testing::app().await;
        assert_eq!(installation_idle(&keeps), Duration::MAX);
        assert_eq!(idle_after(&keeps, &doc! {}), Duration::MAX);
        assert_eq!(
            idle_after(&keeps, &user(doc! { "removeSandboxInactiveSinceMinutes": 10 })),
            Duration::from_secs(600)
        );
        let (app, _root) = crate::testing::app_with(&[("am__sandbox__removeSandboxInactiveSinceMinutes", "5")]).await;
        let minutes = |count: u64| Duration::from_secs(count * 60);
        // An installation whose settings say 5 minutes.
        assert_eq!(installation_idle(&app), minutes(5));
        assert_eq!(idle_after(&app, &doc! {}), minutes(5));
        // Every server of the account.
        let every = |said: Bson| user(doc! { "removeSandboxInactiveSinceMinutes": said });
        assert_eq!(idle_after(&app, &every(Bson::Int32(30))), minutes(30));
        assert_eq!(idle_after(&app, &every(Bson::Int32(0))), Duration::MAX, "0 : never removed");
        assert_eq!(idle_after(&app, &every(Bson::Double(1.5))), Duration::from_secs(90));
        assert_eq!(idle_after(&app, &every(Bson::Double(0.1))), Duration::from_secs(30));
        for none in [Bson::Null, Bson::Int32(-1), Bson::String("10".to_owned())] {
            assert_eq!(idle_after(&app, &every(none.clone())), minutes(5), "{none} : the installation");
        }
        // One server : its settings win, the others keep the ones of every server.
        let here = app.server.id.clone();
        let account = user(doc! { "removeSandboxInactiveSinceMinutes": 30, "servers": [
            { "server": here.clone(), "removeSandboxInactiveSinceMinutes": 0 },
            { "server": "elsewhere:48246", "removeSandboxInactiveSinceMinutes": 1 },
            { "server": "third:48246", "sandboxCount": 2, "removeSandboxInactiveSinceMinutes": Bson::Null },
        ] });
        assert_eq!(idle_after(&app, &account), Duration::MAX);
        assert_eq!(idle_minutes_on_server(&account, "elsewhere:48246"), Some(1.0));
        assert_eq!(idle_minutes_on_server(&account, "third:48246"), Some(30.0), "nothing : every server");
        assert_eq!(idle_minutes_on_server(&account, "fourth:48246"), Some(30.0));
        assert_eq!(idle_minutes_on_server(&doc! {}, "fourth:48246"), None, "the installation of that server");
        // An installation which keeps the idle sandboxes, as api_maker_be did with 0.
        let (keeps, _root) = crate::testing::app_with(&[("am__sandbox__removeSandboxInactiveSinceMinutes", "0")]).await;
        assert_eq!(installation_idle(&keeps), Duration::MAX);
        assert_eq!(idle_after(&keeps, &doc! {}), Duration::MAX);
        assert_eq!(idle_after(&keeps, &every(Bson::Int32(10))), minutes(10));
    }

    #[test]
    fn only_what_the_sandboxes_are_made_of_makes_them_anew() {
        let environments = doc! { "javascript": { "runtime": "node", "packages": [] } };
        let before = Bson::Document(doc! { "environments": environments.clone(), "sandboxCount": 2 });
        // How many there are and how long an idle one stays : the sandboxes follow it, none is made anew.
        let limits = Bson::Document(doc! {
            "environments": environments.clone(), "sandboxCount": 0,
            "removeSandboxInactiveSinceMinutes": 0, "servers": [{ "server": "a:48246", "sandboxCount": 4 }],
            // What the Edge Functions run in : the code of the account runs on, they follow it themselves.
            "edgeFunctions": { "sandboxMemoryMb": 1024, "permissions": { "net": false } },
            // What each may take of its server : one gives its place to a new one at its next run.
            "resources": { "memoryMb": 512, "processors": 1 },
        });
        assert!(!makes_sandboxes_anew(Some(&before), Some(&limits)));
        // Also what one runtime may take, wherever the page saves it : the entry of a runtime which says nothing else is none.
        let of_runtimes = Bson::Document(doc! { "sandboxCount": 2, "environments": { "javascript": {
            "runtime": "node", "packages": [], "resources": { "memoryMb": 2048 },
            "runtimes": { "bun": { "version": "", "dockerfile": "", "resources": { "runners": 2 } } },
        } } });
        assert!(!makes_sandboxes_anew(Some(&before), Some(&of_runtimes)));
        assert!(!makes_sandboxes_anew(Some(&of_runtimes), Some(&before)));
        assert!(!makes_sandboxes_anew(None, Some(&Bson::Document(doc! { "sandboxCount": 3, "servers": [] }))));
        assert!(!makes_sandboxes_anew(Some(&Bson::Null), Some(&Bson::Document(doc! {}))));
        assert!(!makes_sandboxes_anew(Some(&before), Some(&before)));
        // What they are made of, and their restart : they are made anew.
        let bun = Bson::Document(doc! { "environments": { "javascript": { "runtime": "bun" } }, "sandboxCount": 2 });
        assert!(makes_sandboxes_anew(Some(&before), Some(&bun)));
        let restart = Bson::Document(
            doc! { "environments": environments.clone(), "sandboxCount": 2, "automaticSandboxRestartInSeconds": 60 },
        );
        assert!(makes_sandboxes_anew(Some(&before), Some(&restart)));
        assert!(makes_sandboxes_anew(None, Some(&Bson::Document(doc! { "environments": environments }))));
        assert!(makes_sandboxes_anew(Some(&before), None));
    }

    #[tokio::test]
    async fn counts_minutes_and_servers_which_are_none_are_refused_in_words() {
        let (app, _root) = crate::testing::app().await;
        let refused = |sandbox: Document| refusal(&app, &sandbox);
        // What the page saves.
        let saved = doc! {
            "sandboxCount": 0, "removeSandboxInactiveSinceMinutes": Bson::Null,
            "servers": [
                { "server": "one:48246", "name": "one", "sandboxCount": 6, "removeSandboxInactiveSinceMinutes": 0 },
                { "server": "two:48246", "name": "two", "sandboxCount": 0, "removeSandboxInactiveSinceMinutes": 2.5 },
                { "server": "three:48246", "sandboxCount": Bson::Null },
            ],
        };
        assert_eq!(refused(saved), None);
        for fine in [Bson::Int32(0), Bson::Int64(50), Bson::Double(4.0), Bson::Null] {
            assert_eq!(refused(doc! { "sandboxCount": fine.clone() }), None, "{fine}");
        }
        for none in
            [Bson::Int32(-1), Bson::Int32(51), Bson::Double(2.5), Bson::String("2".to_owned()), Bson::Boolean(true)]
        {
            assert_eq!(refused(doc! { "sandboxCount": none.clone() }).as_deref(), Some(NO_COUNT), "{none}");
        }
        for fine in [Bson::Int32(0), Bson::Double(0.25), Bson::Double(90.5), Bson::Int32(525_600), Bson::Null] {
            assert_eq!(refused(doc! { "removeSandboxInactiveSinceMinutes": fine.clone() }), None, "{fine}");
        }
        for none in [Bson::Int32(-1), Bson::Int32(525_601), Bson::Double(f64::NAN), Bson::String("5".to_owned())] {
            let said = refused(doc! { "removeSandboxInactiveSinceMinutes": none.clone() });
            assert_eq!(said.as_deref(), Some(NO_MINUTES), "{none}");
        }
        let servers = |servers: Bson| refused(doc! { "servers": servers }).unwrap_or_default();
        assert!(servers(Bson::Document(doc! { "one": 1 })).starts_with("The settings of the servers are a list"));
        assert!(servers(Bson::Array(vec![Bson::Int32(1)])).starts_with("The settings of a server are an object"));
        assert_eq!(servers(Bson::Array(vec![Bson::Document(doc! { "sandboxCount": 2 })])), NO_SERVER);
        assert_eq!(servers(Bson::Array(vec![Bson::Document(doc! { "server": "  " })])), NO_SERVER);
        assert_eq!(servers(Bson::Array(vec![Bson::Document(doc! { "server": 5 })])), NO_SERVER);
        let twice = servers(bson::bson!([{ "server": "one" }, { "server": " one " }]));
        assert_eq!(twice, "The server 'one' has settings twice : keep one.");
        let long = servers(bson::bson!([{ "server": "x".repeat(201) }]));
        assert!(long.ends_with("is no id of a server : 200 characters at the most."), "{long}");
        assert_eq!(servers(bson::bson!([{ "server": "one", "name": 5 }])), "The name of the server 'one' is a text.");
        assert_eq!(
            servers(bson::bson!([{ "server": "one", "sandboxCount": 99 }])),
            format!("The server 'one' : {NO_COUNT}")
        );
        assert_eq!(
            servers(bson::bson!([{ "server": "one", "removeSandboxInactiveSinceMinutes": -5 }])),
            format!("The server 'one' : {NO_MINUTES}")
        );
        let many: Vec<Bson> =
            (0..=MOST_SERVERS).map(|at| Bson::Document(doc! { "server": format!("s{at}") })).collect();
        assert_eq!(servers(Bson::Array(many)), "An account keeps the settings of 100 servers at the most.");
        assert_eq!(refused(doc! { "servers": Bson::Null }), None);
        assert_eq!(refused(doc! { "servers": [] }), None);
    }

    #[tokio::test]
    async fn settings_which_can_not_be_built_are_refused_in_words() {
        let (app, _root) = crate::testing::app().await;
        let refused = |sandbox: Document| refusal(&app, &sandbox);
        assert_eq!(refused(doc! {}), None);
        assert!(
            refused(doc! { "environments": { "cobol": {} } })
                .expect("refused")
                .starts_with("'cobol' is no family of languages")
        );
        // A family of a language this server does not run is refused like any name which is none.
        for family in ["python", "go", "php"] {
            let mut environments = Document::new();
            environments.insert(family, doc! {});
            let said = refused(doc! { "environments": environments }).expect("refused");
            assert_eq!(said, format!("'{family}' is no family of languages : javascript."));
        }
        assert!(refused(doc! { "environments": { "javascript": 5 } }).expect("refused").contains("no object"));
        let version =
            refused(doc! { "environments": { "javascript": { "version": "24; rm -rf /" } } }).expect("refused");
        assert!(version.starts_with("JavaScript / TypeScript : '24; rm -rf /' is no version of Node.js"), "{version}");
        // A variable saved before is no setting any more : nothing refuses it, nothing reads it.
        assert_eq!(
            refused(doc! { "environments": { "javascript": { "env": [{ "name": "1BAD", "value": "x" }] } } }),
            None
        );
        // The other runtimes of a family are checked like the one it runs on by default.
        assert_eq!(
            refused(
                doc! { "environments": { "javascript": { "runtimes": { "bun": { "version": "1.3" }, "node": {} } } } }
            ),
            None
        );
        // What code may do is said of Deno, wherever its settings are, and of no other runtime.
        let deno =
            |own: Document| doc! { "environments": { "javascript": { "runtimes": { "bun": {}, "deno": own } } } };
        assert_eq!(
            refused(deno(doc! { "version": "2.9.9", "permissions": { "net": ["esm.sh"], "run": false } })),
            None
        );
        assert!(
            refused(deno(doc! { "permissions": { "net": ["https://esm.sh/x"] } }))
                .is_some_and(|said| said.starts_with("Network : 'https://esm.sh/x' is no host"))
        );
        assert!(
            refused(deno(doc! { "version": "1.46.3" })).is_some_and(|said| said.contains("Deno 1.46.3 is too old"))
        );
        let by_default =
            doc! { "environments": { "javascript": { "runtime": "deno", "permissions": { "fly": true } } } };
        assert!(refused(by_default).is_some_and(|said| said.starts_with("'fly' is no permission of Deno")));
        let on_node = doc! { "environments": { "javascript": { "permissions": { "net": false } } } };
        assert!(refused(on_node).is_some_and(|said| said.starts_with("Node.js has no permissions")));
        assert_eq!(
            refused(doc! { "environments": { "javascript": { "runtimes": { "python": {} } } } }).as_deref(),
            Some("'python' is no known runtime."),
        );
        assert_eq!(
            refused(doc! { "environments": { "javascript": { "runtimes": { "tinygo": {} } } } }).as_deref(),
            Some("'tinygo' is no known runtime.")
        );
        assert_eq!(
            refused(doc! { "environments": { "javascript": { "runtimes": { "bun": "1.3" } } } }).as_deref(),
            Some("The settings of Bun are no object.")
        );
        assert!(
            refused(doc! { "environments": { "javascript": { "runtimes": ["bun"] } } })
                .expect("refused")
                .starts_with("The runtimes of JavaScript / TypeScript are no object")
        );
        let version =
            refused(doc! { "environments": { "javascript": { "runtimes": { "bun": { "version": "1 3" } } } } })
                .expect("refused");
        assert!(version.starts_with("Bun : '1 3' is no version of"), "{version}");
    }

    #[tokio::test]
    async fn the_catalog_offers_every_family_with_its_runtimes() {
        let (app, _root) = crate::testing::app().await;
        let Bson::Array(families) = catalog(&app) else { panic!("a list") };
        let names: Vec<&str> =
            families.iter().filter_map(|family| family.as_document()?.get_str("family").ok()).collect();
        assert_eq!(names, ["javascript"]);
        let javascript = families[0].as_document().expect("a family");
        assert_eq!(javascript.get_str("language").ok(), Some("typescript"));
        assert_eq!(javascript.get_str("defaultRuntime").ok(), Some("node"));
        assert_eq!(javascript.get("template"), Some(&Bson::Null), "every kind of TypeScript code has its own default");
        let runtimes: Vec<&str> = javascript
            .get_array("runtimes")
            .expect("runtimes")
            .iter()
            .filter_map(|runtime| runtime.as_document()?.get_str("name").ok())
            .collect();
        assert_eq!(runtimes, ["node", "bun", "deno"]);
        // Deno alone asks before its code reaches out of itself : the page offers its permissions.
        let asks: Vec<bool> = javascript
            .get_array("runtimes")
            .expect("runtimes")
            .iter()
            .filter_map(|runtime| Some(runtime.as_document()?.get_array("permissions").is_ok()))
            .collect();
        assert_eq!(asks, [false, false, true]);
        // The families with one runtime name it as their own.
        for family in &families[1..] {
            let family = family.as_document().expect("a family");
            let runtimes: Vec<&str> = family
                .get_array("runtimes")
                .expect("runtimes")
                .iter()
                .filter_map(|runtime| runtime.as_document()?.get_str("name").ok())
                .collect();
            assert_eq!(runtimes, [family.get_str("defaultRuntime").expect("a default runtime")], "{family:?}");
        }
        for family in &families {
            let family = family.as_document().expect("a family");
            for runtime in family.get_array("runtimes").expect("runtimes") {
                let runtime = runtime.as_document().expect("a runtime");
                let dockerfile = runtime.get_str("dockerfile").expect("a Dockerfile");
                assert!(
                    dockerfile.contains("{{AM_BASE_IMAGE}}") && dockerfile.contains("{{AM_RUNNER}}"),
                    "{dockerfile}"
                );
                assert!(!runtime.get_array("versions").expect("versions").is_empty());
            }
            if family.get_str("family").ok() != Some("javascript") {
                assert!(
                    family.get_str("template").is_ok_and(|template| template.to_lowercase().contains("main")),
                    "{family:?}"
                );
            }
        }
    }

    #[tokio::test]
    async fn the_preview_is_the_dockerfile_the_image_is_built_from() {
        let (app, _root) = crate::testing::app().await;
        let shown = preview(
            &app,
            &doc! { "family": "javascript", "version": "22", "packages": [{ "name": "lodash", "version": "4.17.21" }] },
        )
        .await
        .expect("a preview");
        let dockerfile = shown.get_str("dockerfile").expect("a Dockerfile");
        assert!(dockerfile.contains("22"), "{dockerfile}");
        // Every marker is filled; the comments of the default Dockerfile still say what they were.
        let code: Vec<&str> = dockerfile.lines().filter(|line| !line.trim_start().starts_with('#')).collect();
        assert!(code.iter().all(|line| !line.contains("{{AM_")), "{dockerfile}");
        assert_eq!(shown.get_str("runtime").ok(), Some("node"));
        assert_eq!(shown.get_str("version").ok(), Some("22"));
        assert!(shown.get("error").is_none());
        // What can not be built is said with the preview.
        let refused =
            preview(&app, &doc! { "family": "javascript", "version": "bad version" }).await.expect("a preview");
        assert!(refused.get_str("error").is_ok_and(|error| error.contains("is no version")), "{refused:?}");
        // So is a version which is older than API Maker runs its runtime in.
        let old = preview(&app, &doc! { "family": "javascript", "version": "16" }).await.expect("a preview");
        assert!(old.get_str("error").is_ok_and(|error| error.contains("too old")), "{old:?}");
        // A family of another language has no preview.
        for family in ["cobol", "python"] {
            assert!(preview(&app, &doc! { "family": family }).await.is_err(), "{family}");
        }
        // The runtime it names is the one which is previewed, when it is one of the family.
        let bun = preview(&app, &doc! { "family": "javascript", "runtime": "bun", "version": "1.3" })
            .await
            .expect("a preview");
        assert_eq!(bun.get_str("runtime").ok(), Some("bun"));
        assert_eq!(bun.get_str("baseImage").ok(), Some("oven/bun:1.3-slim"));
        // Any other is refused in words : the Dockerfile of another runtime would be shown under its name.
        let said = |refused: Thrown| {
            crate::sites::instances::errors_of(refused)
                .first()
                .and_then(|error| error.get_str("message").ok().map(str::to_owned))
                .unwrap_or_default()
        };
        let deno = preview(&app, &doc! { "family": "javascript", "runtime": "deno", "version": "2.9.8" })
            .await
            .expect("a preview");
        assert_eq!(deno.get_str("baseImage").ok(), Some("denoland/deno:debian-2.9.8"));
        let none = preview(&app, &doc! { "family": "javascript", "runtime": "tinygo", "version": "1" })
            .await
            .expect_err("no runtime");
        assert_eq!(
            said(none),
            "'tinygo' is no known runtime. The runtimes of JavaScript / TypeScript : node, bun, deno."
        );
        let other =
            preview(&app, &doc! { "family": "javascript", "runtime": "python" }).await.expect_err("another family");
        assert!(said(other).starts_with("'python' is no known runtime."));
    }

    #[test]
    fn packages_of_a_list_are_the_ones_in_use() {
        let list = Bson::Array(vec![
            Bson::Document(doc! { "name": "lodash", "version": "4.17.21", "active": true }),
            Bson::Document(doc! { "name": "left-pad", "version": "1", "active": false }),
            Bson::Document(doc! { "name": "dayjs" }),
            Bson::Document(doc! { "version": "1" }),
            Bson::Int32(5),
        ]);
        let names = |packages: Vec<Package>| packages.into_iter().map(|package| package.name).collect::<Vec<_>>();
        // In the settings of today a package is in use unless it says otherwise; in the list of api_maker_be it has
        // to say so.
        assert_eq!(names(packages_of(Some(&list), true)), ["lodash", "dayjs"]);
        assert_eq!(names(packages_of(Some(&list), false)), ["lodash"]);
        assert!(packages_of(None, true).is_empty());
    }

    #[test]
    fn the_group_of_a_separate_sandbox_is_its_name() {
        assert_eq!(group_of(Some(&doc! { "enableSeparateSandboxForThis": " reports " })), Some("reports".to_owned()));
        assert_eq!(group_of(Some(&doc! { "enableSeparateSandboxForThis": "" })), None);
        assert_eq!(group_of(Some(&doc! {})), None);
        assert_eq!(group_of(None), None);
    }

    #[test]
    fn a_group_of_separate_sandboxes_has_an_environment_of_its_own() {
        let runtimes = am_sandbox::Runtimes::built_in();
        let mut bun = Environment::plain(Arc::clone(runtimes.get("bun").expect("bun")));
        bun.packages = vec![Package::new("lodash", "4"), Package::new("dayjs", "1")];
        // The group names its version and packages; the packages of the account come with them. Variables a group
        // names (`env`) are no setting any more : nothing of them is in its image.
        let separate = doc! {
            "runtime": "bun", "version": "1.4", "env": [{ "name": "MODE", "value": "reports" }],
            "packages": { "allowAllPackagesOfAdmin": true, "sandboxPackages": [{ "name": "dayjs", "version": "2" }, { "name": "pdfkit", "version": "" }] },
        };
        let group = of_group(bun.clone(), "reports", &separate, &runtimes);
        assert_eq!(group.key, "group:reports:bun", "the sandboxes of a group on another runtime are its own");
        assert_eq!((group.runtime.name(), group.version.as_str()), ("bun", "1.4"));
        let agent = am_sandbox::agent::Program::Image("am/sandbox-agent:test".to_owned());
        assert!(!group.dockerfile(&agent).contains("MODE"));
        let packages: Vec<(&str, &str)> =
            group.packages.iter().map(|package| (package.name.as_str(), package.version.as_str())).collect();
        assert_eq!(packages, [("lodash", "4"), ("dayjs", "2"), ("pdfkit", "")]);
        // On the default runtime of JavaScript the key names the group alone (what a group was before code named its
        // runtime), and the group has only its own packages unless it asks for the account's.
        let mut node = Environment::plain(Arc::clone(runtimes.get("node").expect("node")));
        node.packages = vec![Package::new("lodash", "4")];
        let other = of_group(node, "x", &doc! { "packages": { "sandboxPackages": [{ "name": "pdfkit" }] } }, &runtimes);
        assert_eq!((other.runtime.name(), other.key.as_str()), ("node", "group:x"));
        assert_eq!(other.packages.iter().map(|package| package.name.as_str()).collect::<Vec<_>>(), ["pdfkit"]);
        assert_eq!(of_group(bun, "y", &doc! {}, &runtimes).packages, []);
    }

    /// A group on another runtime of the family than the one of the account (Bun, for an account on Node.js 22) runs
    /// that runtime in the version and with the Dockerfile the account keeps for it, never in the ones of the other
    /// runtime : `oven/bun:22-slim` is no image, and the build of the sandboxes of the group failed on it.
    #[tokio::test]
    async fn a_group_on_another_runtime_takes_what_the_account_keeps_for_that_runtime() {
        let (app, _root) = crate::testing::app().await;
        let javascript = doc! {
            "runtime": "node", "version": "22", "dockerfile": "FROM {{AM_BASE_IMAGE}}\nRUN echo node\n{{AM_RUNNER}}",
            "packages": [{ "name": "lodash", "version": "4.17.21" }],
        };
        let on_node = user(doc! { "environments": { "javascript": javascript.clone() } });
        let of = |account: &Document, separate: Document| {
            environment_of(&app, account, Family::JavaScript, None, Some(&separate)).expect("an environment")
        };
        let bun = of(&on_node, doc! { "enableSeparateSandboxForThis": "reports", "runtime": "bun" });
        let default = bun.runtime.default_version();
        assert_eq!((bun.runtime.name(), bun.version(), bun.key.as_str()), ("bun", default, "group:reports:bun"));
        assert_eq!(bun.base_image(), format!("oven/bun:{default}-slim"));
        assert_eq!(bun.dockerfile, None, "the Dockerfile of Node.js is not the one of Bun");
        assert!(bun.packages.is_empty(), "a group has its own packages unless it asks for the account's");
        assert_eq!(
            refuse_separate(
                &app,
                &on_node,
                Family::JavaScript,
                None,
                Some(&doc! { "enableSeparateSandboxForThis": "reports", "runtime": "bun" }),
                None
            ),
            None
        );
        // With the packages of the account : the ones of the family, whatever runtime runs them.
        let all = doc! { "enableSeparateSandboxForThis": "reports", "runtime": "Bun", "packages": { "allowAllPackagesOfAdmin": true } };
        let bun = of(&on_node, all);
        assert_eq!((bun.runtime.name(), bun.packages.len()), ("bun", 1));
        // What the account keeps for Bun is what the group has, unless the group says otherwise.
        let mut keeps_bun = javascript;
        keeps_bun.insert(
            "runtimes",
            doc! { "bun": { "version": "1.3", "dockerfile": "FROM {{AM_BASE_IMAGE}}\nRUN echo bun\n{{AM_RUNNER}}" } },
        );
        let kept = user(doc! { "environments": { "javascript": keeps_bun } });
        let bun = of(&kept, doc! { "enableSeparateSandboxForThis": "reports", "runtime": "bun" });
        assert_eq!(bun.version(), "1.3");
        assert!(bun.dockerfile.as_deref().is_some_and(|dockerfile| dockerfile.contains("echo bun")), "{bun:?}");
        let own = doc! {
            "enableSeparateSandboxForThis": "reports", "runtime": "bun", "version": "1.4",
            "dockerFileOfSandbox": "FROM {{AM_BASE_IMAGE}}\nRUN echo reports\n{{AM_RUNNER}}",
        };
        let bun = of(&kept, own);
        assert_eq!(bun.version(), "1.4");
        assert!(bun.dockerfile.as_deref().is_some_and(|dockerfile| dockerfile.contains("echo reports")), "{bun:?}");
        // The other way round : an account on Bun 1.3, a group on Node.js : Node.js in its own version.
        let on_bun = user(doc! { "environments": { "javascript": { "runtime": "bun", "version": "1.3" } } });
        let node = of(&on_bun, doc! { "enableSeparateSandboxForThis": "reports", "runtime": "node" });
        let default = node.runtime.default_version();
        assert_eq!((node.runtime.name(), node.version(), node.key.as_str()), ("node", default, "group:reports"));
        // The code names a runtime too : the one of the group wins, in its own version.
        let node = environment_of(
            &app,
            &on_bun,
            Family::JavaScript,
            Some("bun"),
            Some(&doc! { "enableSeparateSandboxForThis": "reports", "runtime": "node" }),
        )
        .expect("an environment");
        assert_eq!((node.runtime.name(), node.version()), ("node", default));
        // A runtime of another family is none of the group's : it runs on the one of its code, as the account has it.
        let node = of(&on_node, doc! { "enableSeparateSandboxForThis": "reports", "runtime": "python" });
        assert_eq!((node.runtime.name(), node.version(), node.key.as_str()), ("node", "22", "group:reports"));
    }

    /// A custom API as it is stored : made in the order of `order`, in a language and on a runtime, with separate
    /// sandbox settings.
    fn api(order: u8, name: &str, written: (Option<&str>, Option<&str>), separate: Document) -> Arc<Document> {
        let mut bytes = [0_u8; 12];
        bytes[3] = order;
        let mut api =
            doc! { "_id": bson::oid::ObjectId::from_bytes(bytes), "name": name, "separateSandboxSettings": separate };
        if let Some(language) = written.0 {
            api.insert("codeLanguage", language);
        }
        if let Some(runtime) = written.1 {
            api.insert("codeRuntime", runtime);
        }
        Arc::new(api)
    }

    /// The custom APIs of a group share its sandboxes, so they share what the sandboxes are made of : the runtime,
    /// version, Dockerfile, sandbox count and restart the first of them names, the packages of all of them (the ones of
    /// the account too, as soon as one asks for them). The sandboxes of a group were made of the settings of the API
    /// which ran : two APIs of a group with other packages took the place of each other's sandboxes on every call.
    #[tokio::test]
    async fn the_custom_apis_of_a_group_share_what_its_sandboxes_are_made_of() {
        let (app, _root) = crate::testing::app().await;
        let account = user(
            doc! { "environments": { "javascript": { "runtime": "node", "version": "22", "packages": [{ "name": "lodash", "version": "4.17.21" }] } } },
        );
        let monthly = doc! {
            "enableSeparateSandboxForThis": "reports", "runtime": "bun", "version": "1.3",
            "packages": { "sandboxPackages": [{ "name": "pdfkit", "version": "0.15.0" }, { "name": "left-pad", "version": "1", "active": false }] },
        };
        let yearly = doc! {
            "enableSeparateSandboxForThis": " reports ", "sandboxCount": 2, "autoRestart": { "afterTheseMuchSeconds": 60 },
            "packages": { "allowAllPackagesOfAdmin": true, "sandboxPackages": [{ "name": "exceljs", "version": "4.4.0" }, { "name": "pdfkit", "version": "0.14.0" }] },
        };
        let stored = vec![
            api(2, "yearly", (Some("typescript"), None), yearly.clone()),
            api(1, "monthly", (None, None), monthly.clone()),
            api(3, "other group", (None, None), doc! { "enableSeparateSandboxForThis": "other", "version": "1.2" }),
            api(
                4,
                "in python",
                (Some("python"), None),
                doc! { "enableSeparateSandboxForThis": "reports", "version": "3.13" },
            ),
        ];
        let settings = |family: Family, runtime: Option<&str>, separate: &Document, saving: Option<&Bson>| {
            let group = group_of(Some(separate)).expect("a group");
            settings_of_group(&app, &account, family, (&group, runtime, separate), &stored, saving)
        };
        let reports = settings(Family::JavaScript, None, &yearly, None);
        assert_eq!(
            reports,
            doc! {
                "enableSeparateSandboxForThis": "reports", "runtime": "bun", "version": "1.3", "sandboxCount": 2.0,
                "autoRestart": { "afterTheseMuchSeconds": 60.0 },
                "packages": { "allowAllPackagesOfAdmin": true, "sandboxPackages": [{ "name": "pdfkit", "version": "0.15.0" }, { "name": "exceljs", "version": "4.4.0" }] },
            }
        );
        // What a sandbox of the group may take : of each kind what the first of its APIs says of it.
        let browser = vec![
            api(
                7,
                "opens",
                (None, None),
                doc! { "enableSeparateSandboxForThis": "browser", "resources": { "memoryMb": 2048 } },
            ),
            api(
                8,
                "prints",
                (None, None),
                doc! { "enableSeparateSandboxForThis": "browser", "resources": { "sharedMemoryMb": 1024, "processors": 1.5 } },
            ),
        ];
        let separate = doc! { "enableSeparateSandboxForThis": "browser" };
        let together =
            settings_of_group(&app, &account, Family::JavaScript, ("browser", None, &separate), &browser, None);
        assert_eq!(
            together.get_document("resources").ok(),
            Some(&doc! { "memoryMb": 2048_i64, "processors": 1.5, "sharedMemoryMb": 1024_i64 })
        );
        let may_take =
            environment_of(&app, &account, Family::JavaScript, None, Some(&together)).expect("a group").resources;
        assert_eq!((may_take.memory_mb, may_take.shared_memory_mb), (Some(2048), Some(1024)));
        // Every API of the group runs in one environment : the sandboxes of the one are the sandboxes of the other.
        let environment = environment_of(&app, &account, Family::JavaScript, None, Some(&reports)).expect("bun");
        assert_eq!(settings(Family::JavaScript, None, &monthly, None), reports);
        let packages: Vec<(&str, &str)> =
            environment.packages.iter().map(|package| (package.name.as_str(), package.version.as_str())).collect();
        assert_eq!(packages, [("lodash", "4.17.21"), ("pdfkit", "0.15.0"), ("exceljs", "4.4.0")]);
        assert_eq!(
            (environment.runtime.name(), environment.version(), environment.key.as_str()),
            ("bun", "1.3", "group:reports:bun")
        );
        assert_eq!(sandbox_count(&app, &account, Some(&reports)), 2);
        assert_eq!(restart_after(&account, Some(&reports)), Some(Duration::from_secs(60)));
        // An API being saved is in the group with the settings it is saved with, a new one after the others.
        let saved = doc! { "enableSeparateSandboxForThis": "reports", "packages": { "sandboxPackages": [{ "name": "qrcode", "version": "1.5.4" }] } };
        let id = stored[0].get("_id").cloned().expect("an id");
        let again = settings(Family::JavaScript, None, &saved, Some(&id));
        assert_eq!(again.get("sandboxCount"), None, "the stored copy of the API says nothing any more");
        let names = |settings: &Document| -> Vec<String> {
            settings
                .get_document("packages")
                .ok()
                .and_then(|packages| packages.get_array("sandboxPackages").ok())
                .into_iter()
                .flatten()
                .filter_map(|package| package.as_document()?.get_str("name").ok().map(str::to_owned))
                .collect()
        };
        assert_eq!(names(&again), ["pdfkit", "qrcode"]);
        let new = settings(Family::JavaScript, None, &saved, Some(&Bson::Null));
        assert_eq!(names(&new), ["pdfkit", "exceljs", "qrcode"]);
        // Code of a group no stored API names (tried before it is saved) : the group is what it says.
        let alone = doc! { "enableSeparateSandboxForThis": "drafts", "version": "24" };
        assert_eq!(
            settings(Family::JavaScript, None, &alone, None),
            doc! { "enableSeparateSandboxForThis": "drafts", "runtime": "node", "version": "24", "packages": { "allowAllPackagesOfAdmin": false, "sandboxPackages": [] } }
        );
        // A group which names no runtime : each API runs on the runtime of its code, with the APIs on the same one.
        let stored = vec![
            api(5, "on node", (None, Some("node")), doc! { "enableSeparateSandboxForThis": "split", "version": "22" }),
            api(6, "on bun", (None, Some("bun")), doc! { "enableSeparateSandboxForThis": "split", "version": "1.3" }),
        ];
        let split = |runtime: &str| {
            let separate = doc! { "enableSeparateSandboxForThis": "split" };
            settings_of_group(&app, &account, Family::JavaScript, ("split", Some(runtime), &separate), &stored, None)
        };
        let (node, bun) = (split("node"), split("bun"));
        assert_eq!((node.get_str("runtime").ok(), node.get_str("version").ok()), (Some("node"), Some("22")));
        assert_eq!((bun.get_str("runtime").ok(), bun.get_str("version").ok()), (Some("bun"), Some("1.3")));
    }

    /// Saving a custom API of a group which names another value of what the sandboxes of the group are made of than
    /// another API of the group is refused in words : what it named would change nothing, or would change the
    /// sandboxes of the others.
    #[tokio::test]
    async fn a_custom_api_which_says_otherwise_than_its_group_is_refused_in_words() {
        let (app, _root) = crate::testing::app().await;
        let account = user(doc! {});
        let stored = vec![api(
            1,
            "monthly",
            (None, None),
            doc! {
                "enableSeparateSandboxForThis": "reports", "runtime": "bun", "version": "1.3", "sandboxCount": 2,
                "autoRestart": { "afterTheseMuchSeconds": 60 }, "dockerFileOfSandbox": "FROM {{AM_BASE_IMAGE}}\n{{AM_RUNNER}}",
                "packages": { "sandboxPackages": [{ "name": "pdfkit", "version": "0.15.0" }] },
                "resources": { "memoryMb": 2048 },
            },
        )];
        let refused = |runtime: Option<&str>, separate: Document| {
            let others = stored_members(&app, &account, Family::JavaScript, "reports", &stored, None);
            conflict_of(&app, &account, Family::JavaScript, ("reports", runtime, &separate), &others)
        };
        let group = |more: Document| {
            let mut separate = doc! { "enableSeparateSandboxForThis": "reports" };
            separate.extend(more);
            separate
        };
        // Naming nothing, or the same : the API is one more of the group.
        assert_eq!(refused(None, group(doc! {})), None);
        assert_eq!(refused(None, group(doc! { "resources": { "memoryMb": 2048, "processors": 2 } })), None);
        let more = refused(None, group(doc! { "resources": { "memoryMb": 4096 } })).unwrap_or_default();
        assert!(
            more.starts_with(
                "The custom API 'monthly' of the group 'reports' names another memory of its sandboxes (2048) :"
            ),
            "{more}"
        );
        assert_eq!(
            refused(Some("node"), group(doc! {})),
            None,
            "the runtime of the group wins over the one of its code"
        );
        assert_eq!(
            refused(
                None,
                group(
                    doc! { "runtime": "BUN", "version": "1.3", "sandboxCount": 2.0, "packages": { "sandboxPackages": [{ "name": "pdfkit", "version": "0.15.0" }, { "name": "qrcode" }] } }
                )
            ),
            None
        );
        let said = "the custom APIs of a group share its sandboxes, and so what they are made of. Name it in one of them only, or the same in each.";
        for (more, what) in [
            (doc! { "runtime": "node" }, "the runtime 'bun'"),
            (doc! { "version": "1.4" }, "the version '1.3'"),
            (doc! { "sandboxCount": 3 }, "the sandbox count 2"),
            (doc! { "autoRestart": { "afterTheseMuchSeconds": 30 } }, "a restart after 60 seconds"),
            (doc! { "dockerFileOfSandbox": "FROM {{AM_BASE_IMAGE}}\nRUN echo\n{{AM_RUNNER}}" }, "another Dockerfile"),
            (
                doc! { "packages": { "sandboxPackages": [{ "name": "pdfkit", "version": "0.14.0" }] } },
                "the package 'pdfkit' in version '0.15.0'",
            ),
        ] {
            assert_eq!(
                refused(None, group(more.clone())).as_deref(),
                Some(format!("The custom API 'monthly' of the group 'reports' names {what} : {said}").as_str()),
                "{more:?}"
            );
        }
        // An API of the group on another runtime, when the group names none, is in other sandboxes : nothing differs.
        let stored = vec![api(
            2,
            "on node",
            (None, Some("node")),
            doc! { "enableSeparateSandboxForThis": "split", "version": "22" },
        )];
        let others = stored_members(&app, &account, Family::JavaScript, "split", &stored, None);
        let separate = doc! { "enableSeparateSandboxForThis": "split", "version": "1.3" };
        assert_eq!(conflict_of(&app, &account, Family::JavaScript, ("split", Some("bun"), &separate), &others), None);
        assert!(conflict_of(&app, &account, Family::JavaScript, ("split", Some("node"), &separate), &others).is_some());
        // The API being saved is not one of the others : its stored copy says what it said before.
        let id = stored[0].get("_id").cloned().expect("an id");
        assert!(stored_members(&app, &account, Family::JavaScript, "split", &stored, Some(&id)).is_empty());
    }

    /// The settings of a group are refused in words when its sandboxes can not be made of them, and a runtime, a
    /// version or a sandbox count named without a group (they would change nothing). The others are accepted without
    /// a group : a group emptied to turn its sandboxes off keeps them.
    #[tokio::test]
    async fn the_settings_of_a_group_which_can_not_be_made_are_refused_in_words() {
        let (app, _root) = crate::testing::app().await;
        let account = user(doc! {});
        let refused =
            |family: Family, separate: Document| refuse_separate(&app, &account, family, None, Some(&separate), None);
        let group = |more: Document| {
            let mut separate = doc! { "enableSeparateSandboxForThis": "reports" };
            separate.extend(more);
            separate
        };
        let javascript = |more: Document| refused(Family::JavaScript, group(more));
        assert_eq!(
            javascript(doc! { "runtime": "tinygo" }).as_deref(),
            Some("'tinygo' is no known runtime. The runtimes of JavaScript / TypeScript : node, bun, deno.")
        );
        // What its code may do : of a group on Deno, and of a group alone.
        assert_eq!(javascript(doc! { "runtime": "deno", "permissions": { "net": ["api.stripe.com"] } }), None);
        assert!(
            javascript(doc! { "permissions": { "net": ["api.stripe.com"] } })
                .is_some_and(|said| said.starts_with("Node.js has no permissions"))
        );
        assert!(
            refused(Family::JavaScript, doc! { "permissions": { "net": false } })
                .is_some_and(|said| said.starts_with("separateSandboxSettings names its permissions but no group"))
        );
        assert_eq!(
            javascript(doc! { "runtime": "python" }).as_deref(),
            Some("'python' is no known runtime. The runtimes of JavaScript / TypeScript : node, bun, deno.")
        );
        for count in [Bson::Int32(0), Bson::Int32(51), Bson::Double(2.5), Bson::String("many".to_owned())] {
            let said = javascript(doc! { "sandboxCount": count.clone() }).unwrap_or_default();
            assert!(said.contains("a whole number from 1 to 50"), "{count} : {said}");
        }
        assert_eq!(javascript(doc! { "sandboxCount": 3, "runtime": "Bun" }), None);
        for seconds in [Bson::Int32(-1), Bson::String("soon".to_owned())] {
            let said =
                javascript(doc! { "autoRestart": { "afterTheseMuchSeconds": seconds.clone() } }).unwrap_or_default();
            assert!(said.starts_with("autoRestart.afterTheseMuchSeconds is how long"), "{seconds} : {said}");
        }
        // At least a minute, as the restart of the sandboxes of an account.
        for seconds in [Bson::Int32(30), Bson::Double(0.5), Bson::Int32(59)] {
            assert_eq!(
                javascript(doc! { "autoRestart": { "afterTheseMuchSeconds": seconds.clone() } }).as_deref(),
                Some("Minimum value of 'autoRestart.afterTheseMuchSeconds' can be 60 (0 : never)."),
                "{seconds}"
            );
        }
        for seconds in [Bson::Int32(0), Bson::Int32(60), Bson::Double(3600.0), Bson::Null] {
            assert_eq!(
                javascript(doc! { "autoRestart": { "afterTheseMuchSeconds": seconds.clone() } }),
                None,
                "{seconds}"
            );
        }
        assert_eq!(
            javascript(
                doc! { "runtime": "bun", "packages": { "sandboxPackages": [{ "name": "bad name!", "version": "1" }] } }
            )
            .as_deref(),
            Some(
                "Bun : 'bad name!' is no name of a package of npm : letters, digits, '-', '.', '_' and '~', with a scope like '@scope/name'."
            )
        );
        assert!(
            javascript(doc! { "dockerFileOfSandbox": "FROM {{AM_BASE_IMAGE}}\nCMD [\"node\"]\n{{AM_RUNNER}}" })
                .is_some_and(|said| said.starts_with("dockerFileOfSandbox : CMD is set automatically"))
        );
        assert!(
            javascript(doc! { "dockerFileOfSandbox": "RUN echo" })
                .is_some_and(|said| said.starts_with("dockerFileOfSandbox : The Dockerfile has no FROM line"))
        );
        // Without a group : the runtime, the version and the sandbox count would change nothing.
        for key in ONLY_OF_A_GROUP {
            let mut separate = doc! { "enableSeparateSandboxForThis": "" };
            separate.insert(key, if key == "sandboxCount" { Bson::Int32(2) } else { Bson::String("bun".to_owned()) });
            let said = refused(Family::JavaScript, separate).unwrap_or_default();
            assert!(said.starts_with(&format!("separateSandboxSettings names its {key} but no group")), "{said}");
        }
        // What a group emptied keeps is accepted, and so are values which say nothing.
        let kept = doc! {
            "enableSeparateSandboxForThis": "", "runtime": "", "version": "", "sandboxCount": 0,
            "dockerFileOfSandbox": "FROM node\nCMD x", "autoRestart": { "afterTheseMuchSeconds": 60 },
            "packages": { "allowAllPackagesOfAdmin": false, "sandboxPackages": [{ "name": "bad name!" }] },
        };
        assert_eq!(refused(Family::JavaScript, kept), None);
    }

    #[tokio::test]
    async fn a_sandbox_gives_its_place_to_a_new_one_after_the_restart_of_its_group_else_of_its_account() {
        let (app, _root) = crate::testing::app().await;
        let account = user(doc! { "automaticSandboxRestartInSeconds": 3600 });
        assert_eq!(restart_after(&account, None), Some(Duration::from_secs(3600)));
        let group = |seconds: Bson| doc! { "enableSeparateSandboxForThis": "reports", "autoRestart": { "afterTheseMuchSeconds": seconds } };
        assert_eq!(restart_after(&account, Some(&group(Bson::Int32(30)))), Some(Duration::from_secs(30)));
        assert_eq!(restart_after(&account, Some(&group(Bson::Double(1.5)))), Some(Duration::from_millis(1500)));
        // A group says it for its sandboxes : without a restart of its own, they are not restarted (the restart of the
        // account is for the sandboxes of the account).
        assert_eq!(restart_after(&account, Some(&group(Bson::Int32(0)))), None);
        assert_eq!(restart_after(&account, Some(&doc! { "enableSeparateSandboxForThis": "reports" })), None);
        // Settings without a group are no group : the restart of the account.
        assert_eq!(
            restart_after(&account, Some(&doc! { "autoRestart": { "afterTheseMuchSeconds": 5 } })),
            Some(Duration::from_secs(3600))
        );
        for never in [Bson::Int32(0), Bson::Int32(-5), Bson::String("x".to_owned()), Bson::Null] {
            assert_eq!(
                restart_after(&user(doc! { "automaticSandboxRestartInSeconds": never.clone() }), None),
                None,
                "{never}"
            );
        }
        // What a run needs to know of its account says it.
        let ran = account_of(&app, &account, None, Family::JavaScript, None, Some(&group(Bson::Int32(30))))
            .expect("an account");
        assert_eq!((ran.restart, ran.environment.key.as_str()), (Some(Duration::from_secs(30)), "group:reports"));
    }

    #[test]
    fn a_request_can_ask_for_the_oldest_sandboxes() {
        assert_eq!(asked_sandboxes(&doc! { "x-am-run-in-sandbox": "1" }), Some(1));
        assert_eq!(asked_sandboxes(&doc! { "x-am-run-in-sandbox": 3 }), Some(3));
        assert_eq!(asked_sandboxes(&doc! { "x-am-run-in-sandbox": "0" }), None);
        assert_eq!(asked_sandboxes(&doc! {}), None);
    }

    #[test]
    fn versions_are_the_tags_of_the_pattern_newest_first() {
        let tags: Vec<String> =
            ["24-slim", "22-slim", "26.10.0-slim", "26-slim", "lts-slim", "22.23-slim", "24", "current-slim", "9-slim"]
                .iter()
                .map(|tag| (*tag).to_owned())
                .collect();
        let versions = versions_of_tags(&tags, "{version}-slim", &am_sandbox::Node);
        // Node.js 9 is older than API Maker runs : it is not offered.
        assert_eq!(versions, ["26.10.0", "26", "24", "22.23", "22"]);
        // What the runtime suggests is offered whatever the registry listed : a version nothing was pushed for lately
        // is far down its list.
        let node = versions_of_tags(&tags, "{version}-slim", &am_sandbox::Node);
        assert_eq!(with_suggested(node, &am_sandbox::Node), ["26.10.0", "26", "24", "22.23", "22", "20"]);
        // Every runtime suggests its oldest version, or a newer one of the same line : what is offered ends there.
        for runtime in am_sandbox::Runtimes::built_in().all() {
            let offered = with_suggested(Vec::new(), runtime.as_ref());
            assert!(
                !offered.is_empty() && offered.iter().all(|version| runtime.refuse_version(version).is_none()),
                "{} {offered:?}",
                runtime.name()
            );
        }
        // A pattern which has words before the version too.
        let before: Vec<String> =
            ["slim-26.1.0", "26.1.0", "slim", "slim-24", "slim-18"].iter().map(|tag| (*tag).to_owned()).collect();
        assert_eq!(versions_of_tags(&before, "slim-{version}", &am_sandbox::Node), ["26.1.0", "24"]);
        // Many tags : the versions among them, at most a hundred, every short one kept.
        let mut many: Vec<String> = (0..300).map(|patch| format!("24.0.{patch}")).collect();
        many.extend(["24.0", "22", "24.0-alpine", "latest", "25.0-rc"].iter().map(|tag| (*tag).to_owned()));
        let versions = versions_of_tags(&many, "{version}", &am_sandbox::Node);
        assert_eq!(versions.len(), 100);
        assert_eq!(&versions[..2], ["24.0.299", "24.0.298"]);
        assert!(versions.contains(&"24.0".to_owned()) && versions.contains(&"22".to_owned()), "{versions:?}");
    }

    #[test]
    fn the_sandboxes_of_an_environment_are_said_without_it() {
        let list = vec![
            doc! { "environment": "node", "name": "a", "port": 41234 },
            doc! { "environment": "bun", "name": "b", "port": 41235 },
            doc! { "environment": "node", "name": "c", "port": 41236 },
            doc! { "name": "d", "port": 41237 },
        ];
        assert_eq!(
            sandboxes_of_environment(&list, "node"),
            vec![
                Bson::Document(doc! { "name": "a", "port": 41234 }),
                Bson::Document(doc! { "name": "c", "port": 41236 })
            ]
        );
        assert!(sandboxes_of_environment(&list, "group:reports").is_empty());
    }

    #[tokio::test]
    async fn a_server_says_the_sandboxes_of_an_account_when_another_asks() {
        let (app, _root) = crate::testing::app().await;
        let account = bson::oid::ObjectId::new().to_hex();
        assert!(sandboxes_here(&app, &account).await.is_empty());
        let asked = Bson::Document(doc! { "operationType": OPERATION, "userId": &account });
        let answer = crate::server_ops::run_here(&app, &asked).await;
        assert!(answer.get("error").is_none(), "{answer:?}");
        assert_eq!(answer.get_array("sandboxes").ok(), Some(&Vec::new()), "{answer:?}");
        assert_eq!(answer.get_str("serverId").ok(), Some(app.server.id.as_str()));
    }

    /// Every server which is there says the sandboxes of the account it runs : the page shows them server by server. A
    /// server which does not answer in time is left out, and the others are shown all the same. With a scratch MongoDB
    /// and Redis only (`crate::testing::installation`).
    #[tokio::test]
    async fn the_overview_says_the_sandboxes_of_every_server_which_answers() {
        let unique = uuid::Uuid::new_v4().simple().to_string();
        let here = format!("sandboxes-here-{unique}");
        let other = format!("sandboxes-other-{unique}");
        let silent = format!("sandboxes-silent-{unique}");
        let Some((app, _root)) =
            crate::testing::installation_with("sandboxes_of_every_server", &[("uniqueServerId", here.as_str())]).await
        else {
            return;
        };
        assert_eq!(app.server.id, here);
        // The other server says it is there and answers ; the silent one says it is there and answers nothing.
        let (answering, _answering_root) =
            crate::testing::another_server(&app, &[("uniqueServerId", other.as_str())]).await;
        crate::servers::start(&answering);
        crate::servers::answer_questions(&answering);
        let (quiet, _quiet_root) = crate::testing::another_server(&app, &[("uniqueServerId", silent.as_str())]).await;
        crate::servers::start(&quiet);

        let user = doc! { "_id": bson::oid::ObjectId::new(), "settings": {} };
        let started = std::time::Instant::now();
        // The other server listens to the questions a moment after it starts : the page asks again until it answered.
        let (answer, took) = loop {
            let asked = std::time::Instant::now();
            let answer = overview(&app, &user).await.expect("the overview");
            let first = answer.get_array("environments").ok().and_then(|list| list.first()).and_then(Bson::as_document);
            if first.and_then(|first| first.get_document("sandboxesOn").ok()).is_some_and(|on| on.contains_key(&other))
            {
                break (answer, asked.elapsed());
            }
            assert!(started.elapsed() < Duration::from_secs(40), "the other server answered : {answer:?}");
            tokio::time::sleep(Duration::from_millis(200)).await;
        };
        let environments = answer.get_array("environments").expect("the environments");
        assert!(!environments.is_empty());
        for environment in environments.iter().filter_map(Bson::as_document) {
            // (Other servers of the scratch Redis, of other tests, may answer too.)
            let on = environment.get_document("sandboxesOn").expect("the sandboxes of every server");
            assert!(on.contains_key(&here) && on.contains_key(&other), "{environment:?}");
            assert!(!on.contains_key(&silent), "the server which did not answer is left out : {environment:?}");
            assert_eq!(on.get_array(&other).ok(), Some(&Vec::new()), "it runs no sandbox of the account");
            assert_eq!(
                on.get_array(&here).ok(),
                environment.get_array("sandboxes").ok(),
                "this server : the sandboxes"
            );
        }
        // The silent server is waited for no longer than the page waits.
        assert!(took < SANDBOXES_WAIT + Duration::from_secs(3), "{took:?}");
        let servers = answer.get_document("servers").expect("the servers");
        for id in [&here, &other, &silent] {
            assert_eq!(
                servers.get_document(id).ok().and_then(|server| server.get_bool("live").ok()),
                Some(true),
                "{id}"
            );
        }
        crate::servers::leave(&answering).await;
        crate::servers::leave(&quiet).await;
    }
}
