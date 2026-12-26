//! Running the code of an account : its hooks, its custom APIs, the functions of its schemas
//! (`SandboxUtils.runCode`).
//!
//! The pieces of code of one run share `g.req` and `g.res`. Pieces which follow each other and run in the same
//! place go to their runner together; what a piece left in `g.req` and `g.res` is what the next one finds.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use am_meta::Is;
use am_sandbox::{Account, Code, Error as SandboxError, Family, Job, Place};
use am_value::js::value::{as_number, id_text, is_truthy, strict_equals, to_text};
use bson::{Bson, Document, doc};
use parking_lot::Mutex;

use crate::app::{App, collection};
use crate::consts::{header, status};
use crate::error::{Exception, Outcome, Thrown};
use crate::request::Sender;
use crate::sys::Sys;

/// One piece of code, and where it runs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CodeToRun {
    /// The code.
    pub code: Code,
    /// `runOnNativeProcess` of the code, as it is stored : a value JavaScript takes as true runs the code on
    /// this machine, not in the sandbox of the account. Pieces which follow each other run together only when
    /// they have the very same value : nothing and `false` are not the same.
    pub native: Bson,
    /// The language the code is written in (`codeLanguage` : `typescript`, `javascript`). TypeScript when absent.
    pub language: Option<String>,
    /// The runtime which runs the code (`codeRuntime` : `node`, `bun`). The one the settings of the account name when
    /// absent.
    pub runtime: Option<String>,
    /// The separate sandboxes the code asks for (`separateSandboxSettings` of a custom API or of a hook) : code of a
    /// group runs in the sandboxes of that group, with their runtime, packages and Dockerfile.
    pub separate: Option<Document>,
}

impl CodeToRun {
    /// The family of languages of the code.
    ///
    /// # Errors
    ///
    /// A language API Maker does not run, in words.
    pub fn family(&self) -> Result<Family, Thrown> {
        Family::of_language(self.language.as_deref()).ok_or_else(|| {
            let mut exception = Exception::new(format!(
                "'{}' is no supported language : typescript or javascript.",
                self.language.as_deref().unwrap_or_default()
            ));
            exception.fields.insert("code", status::BAD_REQUEST);
            Thrown::from(exception)
        })
    }

    /// The group of separate sandboxes the code asks for.
    #[must_use]
    pub fn group(&self) -> Option<String> {
        crate::sandbox_env::group_of(self.separate.as_ref())
    }

    /// The language and the runtime of the code, as what holds it names them ([`language_of`], [`runtime_of`]).
    #[must_use]
    pub fn written_in(mut self, holder: &Document) -> Self {
        self.language = language_of(holder);
        self.runtime = runtime_of(holder);
        self
    }
}

/// A name a field of what holds code gives, trimmed : none for a field which is empty or no text.
fn named(holder: &Document, field: &str) -> Option<String> {
    holder.get_str(field).ok().map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned)
}

/// The language what holds code names (`codeLanguage` of a custom API, a hook, a scheduler…) : none for what names
/// none, which is TypeScript.
#[must_use]
pub fn language_of(holder: &Document) -> Option<String> {
    named(holder, "codeLanguage")
}

/// The runtime what holds code names (`codeRuntime`) : none for what names none, which is the runtime the settings
/// of its account name for the family of its language.
#[must_use]
pub fn runtime_of(holder: &Document) -> Option<String> {
    named(holder, "codeRuntime").map(|runtime| runtime.to_ascii_lowercase())
}

/// The language a piece of code is written in, and the runtime which runs it : what its holder names for it.
///
/// This is for code which runs (a custom API, a hook, a scheduler…). Settings, the code which describes something
/// to API Maker and runs once when it is saved, name neither : they are TypeScript for every item, whatever language
/// the code of the item is written in, and the server runs them itself, without a sandbox and so without a runtime
/// ([`crate::sites::hooks::code`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Written {
    /// `codeLanguage` : TypeScript when none.
    pub language: Option<String>,
    /// `codeRuntime` : the runtime of the family of the language in the settings of the account when none.
    pub runtime: Option<String>,
}

impl Written {
    /// The language and the runtime of the code of what holds it (`codeLanguage`, `codeRuntime`).
    #[must_use]
    pub fn of(holder: &Document) -> Self {
        Self { language: language_of(holder), runtime: runtime_of(holder) }
    }

    /// Why code can not be saved as written so, in the words of a person : a language API Maker does not run, a
    /// runtime it does not know, or one which runs another family of languages. `None` for what can be saved.
    #[must_use]
    pub fn refusal(&self, app: &App) -> Option<String> {
        let Some(family) = Family::of_language(self.language.as_deref()) else {
            return Some(format!(
                "'{}' is no supported language : typescript or javascript.",
                self.language.as_deref().unwrap_or_default()
            ));
        };
        let runtime = self.runtime.as_deref()?;
        crate::sandbox_env::runtime_of(app, &Document::new(), family, Some(runtime)).err()
    }
}

/// Everything in an item which holds code and names its language and runtime : the item itself, its versions, its
/// hooks, its listeners, and the versions and hooks of those. Nothing else of the item is looked at : a column of a
/// schema, or a value of a request, may be called `codeLanguage` too.
#[must_use]
pub fn holders_of(item: &Document) -> Vec<&Document> {
    fn walk<'a>(holder: &'a Document, found: &mut Vec<&'a Document>) {
        found.push(holder);
        for list in ["versions", "eventListeners", "preHooks", "postHooks"] {
            for inner in
                holder.get_array(list).map(Vec::as_slice).unwrap_or_default().iter().filter_map(Bson::as_document)
            {
                walk(inner, found);
            }
        }
    }
    let mut found = Vec::new();
    walk(item, &mut found);
    found
}

/// Why an item can not be saved with the languages and the runtimes its code names ([`Written::refusal`]) : the
/// first of them which can not run. `None` for an item which can be saved.
#[must_use]
pub fn refusal_of(app: &App, item: &Document) -> Option<String> {
    holders_of(item).into_iter().find_map(|holder| Written::of(holder).refusal(app))
}

// ───────────────────────────────────────── one language for the code of an API ─────────────────────────────────────────
//
// The code of an API and all its hooks are written in one language and run on one runtime : a request is then
// answered in one place, the sandbox of that runtime, with everything its code needs right there. A custom API is
// one such group (its own code and the hooks of its versions) ; the hooks of an instance, of its databases, of
// their tables and of each API of a table are another, wherever they run for the same API ; the hooks of a system
// API a third.

/// What a piece of code is written in, and what runs it : the family of its language (TypeScript and JavaScript are
/// one, as they are everywhere in API Maker) and the runtime (`codeRuntime`, else the one the settings of the account
/// name for the family).
#[derive(Debug, Clone)]
pub struct Spoken {
    /// The family of the language.
    pub family: Family,
    /// The runtime.
    pub runtime: Arc<dyn am_sandbox::Runtime>,
}

impl PartialEq for Spoken {
    fn eq(&self, other: &Self) -> bool {
        self.family == other.family && self.runtime.name() == other.runtime.name()
    }
}

impl Spoken {
    /// What the code of a holder (a custom API, a hook) is written in. `None` for a language API Maker does not run
    /// or a runtime which is none of the language : that is refused for itself ([`refusal_of`]).
    #[must_use]
    pub fn of(app: &App, user: &Document, holder: &Document) -> Option<Self> {
        let family = Family::of_language(language_of(holder).as_deref())?;
        let runtime = crate::sandbox_env::runtime_of(app, user, family, runtime_of(holder).as_deref()).ok()?;
        Some(Self { family, runtime: Arc::clone(runtime) })
    }

    /// In the words of a person : `JavaScript / TypeScript on Bun`.
    #[must_use]
    pub fn label(&self) -> String {
        format!("{} on {}", self.family.label(), self.runtime.label())
    }
}

/// A piece of the code of an API : what it is in the words of a person (`the API`, `pre hook 2 'audit'`), and what
/// holds its code.
#[derive(Debug, Clone)]
pub struct Piece<'a> {
    /// What the piece is.
    pub what: String,
    /// What holds its code, and names its language and its runtime.
    pub holder: &'a Document,
}

/// The hooks a document holds (`preHooks`, `postHooks`), each as a piece : `of` says whose they are (` of version
/// 'v2'`, ` of the database 'shop'`), nothing for the hooks of what is saved itself.
#[must_use]
pub fn hook_pieces<'a>(holder: &'a Document, of: &str) -> Vec<Piece<'a>> {
    let mut pieces = Vec::new();
    for (list, kind) in [("preHooks", "pre hook"), ("postHooks", "post hook")] {
        let hooks = holder.get_array(list).map(Vec::as_slice).unwrap_or_default();
        for (index, hook) in hooks.iter().enumerate() {
            let Some(hook) = hook.as_document() else { continue };
            let name = hook
                .get_str("name")
                .ok()
                .filter(|name| !name.is_empty())
                .map(|name| format!(" '{name}'"))
                .unwrap_or_default();
            pieces.push(Piece { what: format!("{kind} {}{name}{of}", index + 1), holder: hook });
        }
    }
    pieces
}

/// The pieces of the code of a custom API : its own code, and the hooks of every version of it.
#[must_use]
pub fn custom_api_pieces(api: &Document) -> Vec<Piece<'_>> {
    let mut pieces = vec![Piece { what: "the code of the API".to_owned(), holder: api }];
    for version in api.get_array("versions").map(Vec::as_slice).unwrap_or_default().iter().filter_map(Bson::as_document)
    {
        let named = ["name", "version"]
            .iter()
            .find_map(|field| version.get(*field).filter(|name| is_truthy(name)).map(to_text));
        let of = named.map(|name| format!(" of version '{name}'")).unwrap_or_default();
        pieces.extend(hook_pieces(version, &of));
    }
    pieces
}

/// Whether holders of code name their language and their runtime the same way, letter for letter : they are one
/// language on one runtime then, which is seen without working out what runs them. Holders which name them in other
/// words can still be ([`mixed_refusal`] says).
#[must_use]
pub fn written_alike<'a>(holders: impl IntoIterator<Item = &'a Document>) -> bool {
    let named =
        |holder: &'a Document, field: &str| holder.get_str(field).ok().map(str::trim).filter(|name| !name.is_empty());
    let mut holders = holders.into_iter().map(|holder| (named(holder, "codeLanguage"), named(holder, "codeRuntime")));
    let Some(first) = holders.next() else { return true };
    holders.all(|written| written == first)
}

/// Why pieces of code can not be the code of one API : the first of them which is written in another language, or
/// runs on another runtime, than the first one. `None` when they are one language on one runtime (and for pieces
/// whose language or runtime API Maker does not know : those are refused for themselves).
#[must_use]
pub fn mixed_refusal(app: &App, user: &Document, pieces: &[Piece<'_>]) -> Option<String> {
    let mut spoken =
        pieces.iter().filter_map(|piece| Spoken::of(app, user, piece.holder).map(|spoken| (piece, spoken)));
    let (first, wanted) = spoken.next()?;
    let (other, found) = spoken.find(|(_, spoken)| *spoken != wanted)?;
    Some(format!(
        "The code of an API and all its hooks are written in one language and run on one runtime : {} is {}, {} is {}.",
        first.what,
        wanted.label(),
        other.what,
        found.label(),
    ))
}

/// `String.prototype.hashCode` as API Maker has it (`SGeneralUtils.hc`) : the names what was compiled is kept
/// under are made with it.
#[must_use]
pub fn hash_code(text: &str) -> String {
    let mut hash: i32 = 0;
    for unit in text.encode_utf16() {
        hash = hash.wrapping_shl(5).wrapping_sub(hash).wrapping_add(i32::from(unit));
    }
    hash.to_string()
}

/// The timeout of the code of a request : its `x-am-sandbox-timeout` header, else `sandbox.sandboxReqTimeout`.
#[must_use]
pub fn timeout_of(app: &App, headers: &Document) -> u64 {
    let asked = headers.get(header::SANDBOX_TIMEOUT).map(to_text).and_then(|text| text.trim().parse::<f64>().ok());
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a positive number of milliseconds")]
    let asked = asked.filter(|asked| *asked >= 1.0).map(|asked| asked as u64);
    asked.unwrap_or(app.settings.am.sandbox.sandbox_req_timeout)
}

/// The milliseconds code of an account may run when what holds it names none and nothing else says how long : a
/// scheduler, a migration script (`DEFAULT_UNDICI_TIMEOUT` of api_maker_be, ten minutes).
pub const DEFAULT_CODE_TIMEOUT_MS: u64 = 600_000;

/// What holds code of an account and says itself how long its code may run. Its code is given that time wherever it
/// runs : in a sandbox of the account, in a runner of the machine of the server (`runOnNativeProcess`), in the server
/// itself ([`crate::lean`]), and in each runner of a sandbox which starts (a process initializer). The time a sandbox
/// takes to start is not counted : the code did not run yet.
///
/// The field holds a positive number of its unit. A value which is no such number (none, `0`, a negative number, a
/// text) names no time : the code is given [`Timed::default_ms`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timed {
    /// A custom API (`customApiTimeoutInSeconds` of its Basic Info) : its code and the hooks of its versions, which
    /// run for the same request. A request which names a time itself (`x-am-sandbox-timeout`) is given that one.
    CustomApi,
    /// A listener of an event (`eventListenerTimeoutInMinutes`).
    EventListener,
    /// A scheduler (`schedulerTimeoutInMinutes`).
    Scheduler,
    /// A migration script of the databases (`dbMigrationTimeoutInMinutes`).
    MigrationScript,
    /// A process initializer (`processInitializerTimeoutInMinutes`).
    ProcessInitializer,
}

impl Timed {
    /// Every kind, for the tests and for who lists them.
    pub const ALL: [Self; 5] =
        [Self::CustomApi, Self::EventListener, Self::Scheduler, Self::MigrationScript, Self::ProcessInitializer];

    /// The field of what holds the code which says how long the code may run.
    #[must_use]
    pub fn field(self) -> &'static str {
        match self {
            Self::CustomApi => "customApiTimeoutInSeconds",
            Self::EventListener => "eventListenerTimeoutInMinutes",
            Self::Scheduler => "schedulerTimeoutInMinutes",
            Self::MigrationScript => "dbMigrationTimeoutInMinutes",
            Self::ProcessInitializer => "processInitializerTimeoutInMinutes",
        }
    }

    /// The milliseconds of one unit of the field : seconds for a custom API, minutes for the others.
    fn unit_ms(self) -> f64 {
        if self == Self::CustomApi { 1000.0 } else { 60_000.0 }
    }

    /// The milliseconds what holds the code names for it : `None` when it names none.
    #[must_use]
    pub fn named_ms(self, holder: &Document) -> Option<u64> {
        let named = holder.get(self.field()).and_then(as_number).filter(|named| named.is_finite() && *named > 0.0)?;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a positive number of milliseconds"
        )]
        let ms = (named * self.unit_ms()) as u64;
        Some(ms.max(1))
    }

    /// The milliseconds the code may run when what holds it names none : as long as any code of a request
    /// (`sandbox.sandboxReqTimeout`) for a custom API, a listener and a process initializer, which a request or a
    /// sandbox waits for ; [`DEFAULT_CODE_TIMEOUT_MS`] for a scheduler and a migration script, which run on their own.
    #[must_use]
    pub fn default_ms(self, app: &App) -> u64 {
        match self {
            Self::Scheduler | Self::MigrationScript => DEFAULT_CODE_TIMEOUT_MS,
            Self::CustomApi | Self::EventListener | Self::ProcessInitializer => {
                app.settings.am.sandbox.sandbox_req_timeout
            }
        }
    }

    /// How long the code of what holds it may run, in milliseconds : the time it names, else [`Timed::default_ms`].
    #[must_use]
    pub fn timeout_ms(self, app: &App, holder: &Document) -> u64 {
        self.named_ms(holder).unwrap_or_else(|| self.default_ms(app))
    }
}

/// What a run works on : `g.req` and `g.res`, which are changed the way the code changed them, and how long
/// the run waited for its sandboxes.
#[derive(Debug, Default)]
pub struct Exchange {
    /// `g.req`
    pub req: Document,
    /// `g.res`
    pub res: Document,
    /// The milliseconds the pieces of code waited for a sandbox : for a free one, for a new one to start.
    pub waited_ms: u64,
    /// The code sees the values as they are (a date as a date, what is `undefined` as that), also in a sandbox.
    /// So it is for the code of an API which code called : in the Node.js backend such an API is served inside
    /// the sandbox of the code which called it, and its own code runs right there, on the values as they are.
    /// Code of a request which arrived is reached over JSON.
    pub as_is: bool,
    /// Nobody keeps what the code logs (`g.logger`, and the logs of the calls it makes) : the request is no request
    /// of the admin panel, and leaves no entry in the logs of its account. The runner keeps none of it then, and
    /// `g.res.logs` stays empty : a log nobody can read costs what it is written with.
    pub quiet: bool,
    /// Who runs the code writes rows as they are : rows the code hands back without looking at them
    /// (`return await g.sys.db.getAll(…)`, run in the server itself, [`crate::lean`]) are not made values, but left
    /// in [`Exchange::rows`], and the `output` of `g.res` says `null` in their place.
    pub keeps_rows: bool,
    /// The rows the code handed back, written as JSON already, for who asked for them so ([`Exchange::keeps_rows`]).
    pub rows: Option<crate::response::Rendered>,
    /// What a part of `g.req` which is an object for the API (`params`, `query`, `headers`, `auth`) was before code
    /// left something which is no object in its place : such a part stays what it was for the API
    /// ([`changed_into`]). Who hands a run the parts of its request without keeping a copy of them finds them
    /// here then.
    pub was: Vec<(String, Bson)>,
    /// The parts of `g.req` which are kept ([`am_sandbox::Kept`]) : `req` holds `null` at the place of each, and a
    /// run is told what they are from here. A part code changed is no longer kept : `req` has what the code left.
    pub kept: Vec<am_sandbox::Kept>,
    /// The answers the code runs for, which are kept once they are made ([`crate::cache::for_answers`]).
    pub for_answers: Option<Arc<str>>,
    /// Where the tables are noted whose rows the code reads ([`crate::cache::noted_by_code`]) : its answer is given only
    /// while they do not change.
    pub made_of: Option<Arc<crate::cache::MadeOf>>,
    /// The request the code runs for, by its number ([`crate::request::Sender::request`]), when `req` does not say it : the
    /// one of the code which called the API whose code this is.
    pub for_request: Option<u64>,
}

/// The parts of `g.req` which are objects for an API : what code leaves in their place only counts when it is one.
const OBJECTS_OF_A_REQUEST: [&str; 4] = ["params", "query", "headers", "auth"];

/// Takes what a run changed of `g.req` over (`Object.assign(sandboxReq, returnValue.req)`). A part which is an object
/// for the API and is replaced by something which is none is kept in `was` first, once, as it was before any code
/// touched it.
pub(crate) fn changed_into(
    req: &mut Document,
    changed: Document,
    was: &mut Vec<(String, Bson)>,
    kept: &mut Vec<am_sandbox::Kept>,
) {
    for (name, value) in changed {
        // A part which was kept is what the code left of it from now on.
        kept.retain(|part| part.name != name);
        if !matches!(value, Bson::Document(_))
            && OBJECTS_OF_A_REQUEST.contains(&name.as_str())
            && !was.iter().any(|(part, _)| *part == name)
            && let Some(before @ Bson::Document(_)) = req.get_mut(&name).map(std::mem::take)
        {
            was.push((name.clone(), before));
        }
        req.insert(name, value);
    }
}

/// The groups of items which follow each other with the same value (`GroupArrayByContinuityOfField`) : an item
/// joins the group of the item before it when it is the same as the first of that group. Nothing is one empty
/// group, as in the Node.js backend.
pub(crate) fn continuous_groups<T>(items: &[T], same: impl Fn(&T, &T) -> bool) -> Vec<std::ops::Range<usize>> {
    #[expect(clippy::single_range_in_vec_init, reason = "one empty group, to which the first item is added")]
    let mut groups = vec![0..0];
    for (at, item) in items.iter().enumerate() {
        let Some(current) = groups.last_mut() else { continue };
        let empty = current.start == current.end;
        if empty || same(item, &items[current.start]) {
            if empty {
                *current = at..at;
            }
            current.end = at + 1;
        } else {
            groups.push(at..at + 1);
        }
    }
    groups
}

/// Runs pieces of code of an account on one request.
///
/// # Errors
///
/// The errors the code left in `g.res.errors` (what it threw is among them), and an exception when the code
/// could not be run or did not end in time.
pub async fn run(
    app: &Arc<App>,
    category: &str,
    user: &Document,
    codes: &[CodeToRun],
    exchange: &mut Exchange,
    timeout_ms: u64,
) -> Outcome<()> {
    run_on(app, category, user, codes, exchange, timeout_ms, None).await
}

/// [`run`] of pieces of code another server of the installation handed to this one ([`crate::oldest`]) : they run in
/// one of the `count` oldest sandboxes of their account on this server, and are handed to no other server.
///
/// # Errors
///
/// See [`run`].
pub(crate) async fn run_handed(
    app: &Arc<App>,
    category: &str,
    user: &Document,
    codes: &[CodeToRun],
    exchange: &mut Exchange,
    timeout_ms: u64,
    count: usize,
) -> Outcome<()> {
    run_on(app, category, user, codes, exchange, timeout_ms, Some(count)).await
}

/// [`run`], here when the pieces were `handed` to this server by another one (among how many of the oldest sandboxes
/// of their account on this server they run).
async fn run_on(
    app: &Arc<App>,
    category: &str,
    user: &Document,
    codes: &[CodeToRun],
    exchange: &mut Exchange,
    timeout_ms: u64,
    handed: Option<usize>,
) -> Outcome<()> {
    // Code which has no request is one sender by itself, wherever its pieces run.
    let is_alone = exchange.for_request.is_none() && !exchange.req.get("requestId").is_some_and(is_truthy);
    if is_alone {
        exchange.for_request = Some(Sender::number_of_a_run());
    }
    let ran = run_pieces(app, category, user, codes, exchange, timeout_ms, handed).await;
    if app.is_anything_open() {
        ended(app, exchange, is_alone, handed.is_some());
    }
    if is_alone {
        exchange.for_request = None;
    }
    ran
}

/// Code ended. A transaction it left open waits for more of its request, when more can come.
fn ended(app: &App, exchange: &Exchange, is_alone: bool, is_handed: bool) {
    let id = exchange.req.get("requestId").map(to_text).unwrap_or_default();
    let number = exchange.for_request.unwrap_or_else(|| Sender::number_of(&id));
    if is_alone {
        app.request_is_over(number);
    } else if is_handed {
        // (The server which handed it over knows when its request is over.)
        app.engines.request_can_be_over(number);
    } else if exchange.for_request.is_none() && app.agent.is_none() && !app.cycles.is_held(&id) {
        app.request_is_over(number);
    }
}

#[am_boxed::boxed]
async fn run_pieces(
    app: &Arc<App>,
    category: &str,
    user: &Document,
    codes: &[CodeToRun],
    exchange: &mut Exchange,
    timeout_ms: u64,
    handed: Option<usize>,
) -> Outcome<()> {
    let Exchange { req, res, waited_ms, as_is, quiet, keeps_rows, rows, was, kept, for_answers, made_of, for_request } =
        exchange;
    let for_request = *for_request;
    let admin_path = user.get_str("apiPath").unwrap_or_default().to_owned();
    let admin = user.get_object_id("_id").map(|id| id_text(&id)).unwrap_or_default();
    let with_meta = req
        .get_document("headers")
        .ok()
        .and_then(|headers| headers.get(header::META))
        .is_some_and(|value| to_text(value).eq_ignore_ascii_case("true"));

    // Pieces which follow each other in the same place run together (`GroupArrayByContinuityOfField`) : on the same
    // side of the machine, in the same language, on the same runtime, in the same group of separate sandboxes.
    let same = |code: &CodeToRun, first: &CodeToRun| {
        strict_equals(&code.native, &first.native)
            && code.language == first.language
            && code.runtime == first.runtime
            && code.group() == first.group()
    };
    for range in continuous_groups(codes, same) {
        // Rows which stay the text they are written as are the answer of the last pieces : no code runs after them.
        let keeps_rows = *keeps_rows && range.end == codes.len();
        let group = &codes[range];
        let Some(first) = group.first() else { continue };

        let place = if is_truthy(&first.native) { Place::Native } else { Place::Sandbox };
        let family = first.family()?;
        // The sandboxes of a group of separate sandboxes are made of what all its custom APIs say of it. Code which
        // runs on the machine of the server is in none : it runs on the runtime of its group, nothing else of the group
        // is anything to it.
        let (mut account, of_group) = crate::sandbox_env::account_of_code(
            app,
            user,
            req.get_document("headers").ok(),
            family,
            first.runtime.as_deref(),
            first.separate.as_ref(),
        )
        .await?;
        // The agent of a sandbox runs code in the runner it is in. What does not run there (code on another runtime, of
        // another group of sandboxes, or marked for the machine of the server) its server runs, on the request as the
        // pieces before left it.
        if let Some(agent) = &app.agent
            && !agent.runs_here(place, &account)
        {
            // The server is sent the request whole.
            am_sandbox::Kept::fill(kept, req);
            agent
                .run_elsewhere(
                    category,
                    user,
                    group,
                    (&mut *req, &mut *res, &mut *waited_ms, &mut *was),
                    (*as_is, for_answers.as_deref(), made_of.as_deref(), for_request),
                    timeout_ms,
                )
                .await?;
            if let Some(errors) = errors_of(res) {
                return Err(Thrown::Errors(errors));
            }
            if res.get("returnEvenIfOutputIsGenerated").is_some_and(is_truthy) {
                break;
            }
            continue;
        }
        let user_id = user.get("_id").map(to_text).unwrap_or_default();
        // A request which asks for one of the oldest sandboxes of its account (`x-am-run-in-sandbox`) meets them on every
        // server of the installation ([`crate::oldest`]) : its code runs among the oldest ones of this server, or goes to
        // the server which has the one whose turn it is. A run another server handed here runs here. A run which
        // collects coverage (kept by this process) and a request with files (on this machine) stay here.
        let asked_oldest = account.among_oldest.filter(|_| place == Place::Sandbox && app.agent.is_none());
        if let Some(asked) = asked_oldest {
            if let Some(count) = handed {
                account.among_oldest = Some(count);
            } else if !app.coverage.is_on(&user_id) && !crate::files::carries_uploads(req) {
                match crate::oldest::place_of(app, &account, asked).await {
                    crate::oldest::Where::Here(count) => {
                        if let Some(count) = count {
                            account.among_oldest = Some(count);
                        }
                    }
                    crate::oldest::Where::There(server, count) => {
                        // The other server is sent the request whole.
                        am_sandbox::Kept::fill(kept, req);
                        let handing = crate::oldest::Handing {
                            category,
                            user,
                            codes: group,
                            req,
                            res,
                            as_is: *as_is,
                            quiet: *quiet,
                            for_answers: for_answers.as_deref(),
                            made_of: made_of.as_deref(),
                            for_request,
                            timeout_ms,
                        };
                        // A run the other server did not take runs here.
                        if let Some(answered) = crate::oldest::relay(app, &server, count, &handing).await {
                            changed_into(req, answered.req, was, kept);
                            *res = answered.res;
                            *waited_ms = waited_ms.saturating_add(answered.waited_ms);
                            let runtime = account.environment.runtime.name();
                            if with_meta
                                && let Some(entry) = handed_on(&app.server, category, runtime, of_group.as_ref(), res)
                                && let Some(Bson::Array(list)) = res.get_mut("runBy")
                            {
                                list.push(entry);
                            }
                            if let Some(thrown) = answered.thrown {
                                return Err(thrown);
                            }
                            if let Some(errors) = errors_of(res) {
                                return Err(Thrown::Errors(errors));
                            }
                            if res.get("returnEvenIfOutputIsGenerated").is_some_and(is_truthy) {
                                break;
                            }
                            continue;
                        }
                    }
                }
            }
        }
        // The pieces may run `timeout_ms` wherever they run : here, then in their runner with what is left of it.
        let mut patience = Duration::from_millis(timeout_ms.max(1));
        // Code which needs nothing of a sandbox runs here, in this process ([`crate::lean`]) : the request never
        // leaves the server for it. What such a run leaves is what the runner of a sandbox leaves ; a run which is
        // given up left nothing, and the code goes to its sandbox as before, with what the run was answered by
        // `g.sys` until then : no call is made twice.
        let mut answered = Vec::new();
        if place == Place::Sandbox && family == Family::JavaScript && !*as_is {
            let asked = tokio::time::Instant::now();
            let lean = crate::lean::run(
                app,
                &account,
                &user_id,
                category,
                &admin_path,
                group,
                (&mut *req, kept.as_slice()),
                res,
                (*quiet, keeps_rows),
                made_of.as_ref(),
                for_request,
                patience,
            );
            // What the code asked of `g.sys` here is waited for no longer than the code may run, as in a sandbox.
            let Ok(lean) = tokio::time::timeout(patience, lean).await else {
                return Err(could_not_run(&SandboxError::TimedOut(timeout_ms), timeout_ms));
            };
            patience = patience.saturating_sub(asked.elapsed()).max(Duration::from_millis(1));
            match lean {
                Ok(left) => {
                    changed_into(req, left.changed, was, kept);
                    res.extend(left.res);
                    *rows = left.rows;
                    if let Some(errors) = errors_of(res) {
                        // The answer of an error has what the code returned, as a value.
                        rows_as_values(res, rows);
                        return Err(Thrown::Errors(errors));
                    }
                    if res.get("returnEvenIfOutputIsGenerated").is_some_and(is_truthy) {
                        break;
                    }
                    continue;
                }
                Err(before) => answered = before,
            }
        }
        // A run of the test cases of the account collects coverage : the runner counts what this code runs.
        app.coverage.attach(&user_id, req);
        let sys = Arc::new(
            Sys::new(Arc::clone(app), category, &admin_path, req)
                .quiet(*quiet)
                .for_answers(for_answers.clone())
                .made_of(made_of.clone())
                .for_request(for_request)
                .on_the_machine(place == Place::Native)
                .answered(answered),
        );
        // A runner takes the utility classes of the account which are written in its family of languages.
        let classes = Classes::of(app, user, family).await?;
        // The files a form sent are where the runner finds them : a container sees the folder of the uploads of its
        // account at a place of its own, code on this machine works with the folder of this server. What the run leaves
        // in the request is put back as it was before it.
        let sandboxes = &app.sandboxes;
        let on_the_machine = match user.get_object_id("_id") {
            Ok(id) if place == Place::Native => {
                let uploads = crate::files::folder_of(&app.settings.app_root);
                crate::files::for_the_machine(req, &uploads, &crate::files::own_folder(&uploads, id))
            }
            _ => Vec::new(),
        };
        let moved =
            crate::files::move_uploaded(req, |path| sandboxes.seen_at(place, &admin, std::path::Path::new(path)))
                || !on_the_machine.is_empty();
        let back = |req: &mut Document| {
            crate::files::move_uploaded(req, |path| match place {
                Place::Native => on_the_machine.iter().find(|(now, _)| now == path).map(|(_, before)| before.clone()),
                Place::Sandbox => {
                    sandboxes.of_this_machine(place, &admin, path).map(|found| found.display().to_string())
                }
            })
        };
        let mut job = Job {
            admin: admin.clone(),
            admin_path: admin_path.clone(),
            codes: codes_for(group),
            // The request and what was made of it so far go to the job as they are, and come back once it ran.
            req: std::mem::take(req),
            res: std::mem::take(res),
            classes: None,
            classes_version: Some(classes.version.to_string()),
            // A sandbox is reached over JSON : its code sees dates as texts. Code of an API code called sees the values
            // as they are, as code which ran inside api_maker_be did.
            plain: place == Place::Sandbox && !*as_is,
            kept: std::mem::take(kept),
            // Rows which stay the text they are written as : a list the code answers with comes back as its runner
            // wrote it, when the runner writes as this server does.
            keeps_output: keeps_rows,
        };
        // A runner which does not have the utility classes of the account as they are now runs nothing, and is sent
        // the job again with them : that very runner, which has them from then on.
        let for_runner = || classes.for_runner();
        let ran = app.sandboxes.run_with_classes(place, &account, &job, &for_runner, sys, patience).await;
        if let Err(SandboxError::OutOfMemory(why)) = &ran {
            crate::sandbox_resources::ran_out(app, &account.id, &account.environment.key, why);
        }
        // A sandbox this run started is told to the other servers at once : their runs meet it from then on.
        if asked_oldest.is_some() && handed.is_none() {
            crate::oldest::ran_here(app, &account);
        }
        (*req, *res, *kept) =
            (std::mem::take(&mut job.req), std::mem::take(&mut job.res), std::mem::take(&mut job.kept));
        if moved {
            back(req);
        }
        // What the code printed is in the console of its account when its request is answered.
        if app.console.has_waiting(&admin) {
            app.console.flush(app, &admin).await;
        }
        let (mut ran, by) = ran.map_err(|error| could_not_run(&error, timeout_ms))?;
        // A file the code put in the request in its sandbox (one it wrote to the folder of the uploads) is named as this
        // machine has it, as the files of the form are.
        back(&mut ran.req);
        // What was counted goes to the session of the account, never further than that.
        app.coverage.collect(&user_id, &mut ran.res);
        *waited_ms = waited_ms.saturating_add(u64::try_from(by.waited.as_millis()).unwrap_or(u64::MAX));

        // What the code changed (`Object.assign(sandboxReq, returnValue.req)`).
        changed_into(req, ran.req, was, kept);
        res.extend(ran.res);
        // A list the code answered with, as JSON : `output` says `null` in its place.
        if let Some(output) = ran.output {
            *rows = Some(crate::response::Rendered { json: output.json, rows: output.items, tagged: output.tagged });
        }
        if with_meta {
            // A run another server handed here says that this server ran it : the one which handed it on says the rest.
            let by = am_sandbox::RanBy { handed: by.handed && handed.is_none(), ..by };
            let entries = ran_by(&app.server, category, account.environment.runtime.name(), of_group.as_ref(), &by);
            match res.get_mut("runBy") {
                Some(Bson::Array(list)) => list.extend(entries),
                _ => {
                    res.insert("runBy", entries);
                }
            }
        }
        if let Some(errors) = errors_of(res) {
            // The answer of an error has what the code returned, as a value.
            rows_as_values(res, rows);
            return Err(Thrown::Errors(errors));
        }
        if res.get("returnEvenIfOutputIsGenerated").is_some_and(is_truthy) {
            break;
        }
    }
    Ok(())
}

/// The pieces of code of a group as their runner takes them.
fn codes_for(group: &[CodeToRun]) -> Vec<Code> {
    group.iter().map(|piece| piece.code.clone()).collect()
}

/// What ran a group of pieces of code, for the caller who asks with `x-am-meta` (`runBy` of the meta data of the
/// answer, `insertRunByMetaInfo`) : this server, the runtime the code ran on (`node`, `bun`), and the
/// sandbox of the account, or the runner of the machine of the server (`runOnNativeProcess`). That runner has no
/// port : `port` is `null` for it. Code of a group of separate sandboxes (`group`, its settings) names the group and
/// whether its sandboxes have the packages of the account too ; on the machine of the server it ran in no sandbox
/// of the group.
fn ran_by(
    server: &crate::servers::Server,
    category: &str,
    runtime: &str,
    group: Option<&Document>,
    by: &am_sandbox::RanBy,
) -> Vec<Bson> {
    let native = by.port.is_none();
    let group = group.filter(|_| !native);
    let name = crate::sandbox_env::group_of(group).map_or(Bson::Undefined, Bson::String);
    let all = group
        .and_then(|group| group.get_document("packages").ok())
        .and_then(|packages| packages.get("allowAllPackagesOfAdmin"))
        .is_some_and(is_truthy);
    let by_this = |handed: bool| {
        Bson::Document(doc! {
            "apiCategory": category,
            "serverId": &server.id,
            "serverName": &server.name,
            "processId": &server.process,
            "port": by.port.map_or(Bson::Null, |port| Bson::Int32(i32::from(port))),
            "runtime": runtime,
            "runOnNativeProcess": native,
            "publishToRedis": handed,
            "enableSeparateSandboxForThis": name.clone(),
            "allowAllPackagesOfAdmin": all,
        })
    };
    // A run which was handed to one of the oldest sandboxes of its account (`runByRedis`) says so after the sandbox
    // said it ran it : the one who ran it, and the one who handed it on. The runner of the machine is no sandbox : no
    // run is handed to it.
    let mut ran_by = vec![by_this(false)];
    if by.handed && !native {
        ran_by.push(by_this(true));
    }
    ran_by
}

/// The entry of `runBy` of a run this server handed to another server of the installation ([`crate::oldest`]), after
/// the one of the server which ran it (the last one of `res`) : this server, with the port of the sandbox it handed the
/// run to. `None` when the other server said no port.
fn handed_on(
    server: &crate::servers::Server,
    category: &str,
    runtime: &str,
    group: Option<&Document>,
    res: &Document,
) -> Option<Bson> {
    let port = match res.get_array("runBy").ok()?.last()?.as_document()?.get("port")? {
        Bson::Int32(port) => u16::try_from(*port).ok()?,
        Bson::Int64(port) => u16::try_from(*port).ok()?,
        _ => return None,
    };
    let by = am_sandbox::RanBy { port: Some(port), handed: true, waited: Duration::ZERO };
    ran_by(server, category, runtime, group, &by).pop()
}

/// Makes the rows code handed back the `output` of `g.res` they are ([`Exchange::rows`]) : for who needs them as
/// values after all.
pub(crate) fn rows_as_values(res: &mut Document, rows: &mut Option<crate::response::Rendered>) {
    if let Some(kept) = rows.take() {
        res.insert("output", kept.values().unwrap_or(Bson::Null));
    }
}

/// The errors of `g.res`, when there are any.
#[must_use]
pub fn errors_of(res: &Document) -> Option<Vec<Document>> {
    let errors = res.get_array("errors").ok().filter(|errors| !errors.is_empty())?;
    Some(
        errors
            .iter()
            .map(|error| match error {
                Bson::Document(error) => error.clone(),
                // What the code put there as an error and is none : it is answered as it is.
                other => doc! { "message": other.clone() },
            })
            .collect(),
    )
}

/// What is thrown when code could not be run, in the words of the Node.js backend (`runInsideDockerContainer`).
pub(crate) fn could_not_run(error: &SandboxError, timeout_ms: u64) -> Thrown {
    let message = match error {
        SandboxError::TimedOut(_) => format!("API didn't respond in {timeout_ms}ms."),
        SandboxError::Gone => "The sandbox stopped before the API responded.".to_owned(),
        other => other.to_string(),
    };
    let mut exception = Exception::new(message);
    exception.fields.insert("code", status::INTERNAL_SERVER_ERROR);
    Thrown::from(exception)
}

/// The runners of the sandbox of the account on this server which a piece of code runs in once each : a scheduler which
/// runs in every runner ([`am_sandbox::Sandboxes::every_runner`]). Each is given its run with [`run_in_fresh`]. Code
/// which runs on the machine of the server has one runner : `None` then, the code runs as any code does ([`run`]).
///
/// # Errors
///
/// The sandbox of the account could not be made ready : in the words of a run which could not be made.
pub async fn runners_of_every_run(
    app: &Arc<App>,
    user: &Document,
    code: &CodeToRun,
    timeout_ms: u64,
) -> Outcome<Option<Vec<am_sandbox::Fresh>>> {
    if is_truthy(&code.native) {
        return Ok(None);
    }
    let (account, _) = crate::sandbox_env::account_of_code(
        app,
        user,
        None,
        code.family()?,
        code.runtime.as_deref(),
        code.separate.as_ref(),
    )
    .await?;
    let runners = app.sandboxes.every_runner(&account).await.map_err(|error| could_not_run(&error, timeout_ms))?;
    Ok(Some(runners))
}

/// Runs code of an account in a sandbox which just started, before it takes runs (the process initializers of
/// `runAllProcessInitializers`), or in one runner of the runners of a sandbox which run it once each
/// ([`runners_of_every_run`]).
///
/// # Errors
///
/// The errors the code left in `g.res.errors`, and an exception when the code could not be run in time.
pub async fn run_in_fresh(
    app: &Arc<App>,
    category: &str,
    user: &Document,
    code: &CodeToRun,
    exchange: &mut Exchange,
    timeout_ms: u64,
    sandbox: &am_sandbox::Fresh,
) -> Outcome<()> {
    let admin_path = user.get_str("apiPath").unwrap_or_default().to_owned();
    let admin = user.get_object_id("_id").map(|id| id_text(&id)).unwrap_or_default();
    let sys = Arc::new(Sys::new(Arc::clone(app), category, &admin_path, &exchange.req));
    let classes = Classes::of(app, user, code.family()?).await?;
    let codes = vec![code.code.clone()];
    let mut job = Job {
        admin: admin.clone(),
        admin_path,
        codes,
        req: exchange.req.clone(),
        res: exchange.res.clone(),
        classes: None,
        classes_version: Some(classes.version.to_string()),
        plain: true,
        kept: Vec::new(),
        keeps_output: false,
    };
    let patience = Duration::from_millis(timeout_ms.max(1));
    let mut ran = app.sandboxes.run_in(sandbox, &job, sys.clone(), patience).await.map(|(ran, _)| ran);
    if let Ok(done) = &ran
        && done.missing_classes
    {
        job.classes = Some(classes.for_runner());
        ran = app.sandboxes.run_in(sandbox, &job, sys, patience).await.map(|(ran, _)| ran);
    }
    if app.console.has_waiting(&admin) {
        app.console.flush(app, &admin).await;
    }
    if let Err(SandboxError::OutOfMemory(why)) = &ran {
        crate::sandbox_resources::ran_out(app, &admin, sandbox.environment(), why);
    }
    let ran = ran.map_err(|error| could_not_run(&error, timeout_ms))?;
    exchange.req.extend(ran.req);
    exchange.res.extend(ran.res);
    match errors_of(&exchange.res) {
        Some(errors) => Err(Thrown::Errors(errors)),
        None => Ok(()),
    }
}

/// The process initializers of the accounts (`runAllProcessInitializers`) : the code an account wants run in each
/// runner of its sandboxes when the runner starts, in their order, before the runner takes runs. They run once in every
/// runner ([`am_sandbox::Starting`]), which is a process of its own : in the first one of a sandbox when the sandbox
/// starts, and in each one a busy sandbox opens later. An initializer runs in the sandboxes which can run it : the ones
/// of the runtime it names (`codeRuntime`), else the ones of every runtime of the family of its language (an
/// initializer in TypeScript which names none runs on Node.js, Bun and Deno alike).
#[derive(Debug)]
pub struct Initializers {
    /// The state of the process : the initializers are read and run with it.
    pub app: std::sync::Weak<App>,
}

/// The collection of the process initializers.
const PROCESS_INITIALIZERS: &str = "am_process_initializers";

impl am_sandbox::Starting for Initializers {
    fn started<'a>(
        &'a self,
        account: &'a Account,
        sandbox: &'a am_sandbox::Fresh,
    ) -> futures_util::future::BoxFuture<'a, ()> {
        Box::pin(async move {
            let runtime = Arc::clone(&account.environment.runtime);
            let Some(app) = self.app.upgrade() else { return };
            let Ok(user_id) = bson::oid::ObjectId::parse_str(&account.id) else { return };
            let Ok(Some(user)) = app.find_one(collection::USERS, doc! { "_id": user_id }).await else { return };
            let Ok(found) = app.find(PROCESS_INITIALIZERS, doc! { "user": user_id, "active": true }).await else {
                return;
            };
            let initializers = initializers_for(&found, runtime.as_ref());
            if initializers.is_empty() {
                return;
            }
            tracing::info!("⛏️ Initialize sandbox : {}, runner {}", sandbox.port(), sandbox.runner());
            for initializer in initializers {
                let code = CodeToRun {
                    code: Code {
                        api_category: "PROCESS_INITIALIZER".to_owned(),
                        code: initializer.get_str("processInitializerCodeJS").unwrap_or_default().to_owned(),
                        hash: None,
                        source_map: initializer.get_str("processInitializerCodeMap").ok().map(str::to_owned),
                        kind: None,
                        name: initializer.get_str("name").ok().map(str::to_owned),
                        source_file: None,
                        do_not_return_on_output: false,
                    },
                    native: Bson::Boolean(false),
                    language: language_of(initializer),
                    runtime: Some(runtime.name().to_owned()),
                    separate: None,
                };
                let request_id = uuid::Uuid::new_v4().to_string();
                let mut exchange = Exchange {
                    req: doc! { "body": {}, "params": {}, "query": {}, "requestId": request_id },
                    res: Document::new(),
                    ..Exchange::default()
                };
                let timeout_ms = timeout_of_initializer(&app, initializer);
                // A process initializer which fails is told in the log; the runner takes runs all the same.
                if let Err(thrown) =
                    run_in_fresh(&app, "PROCESS_INITIALIZER", &user, &code, &mut exchange, timeout_ms, sandbox).await
                {
                    let name = initializer.get_str("name").unwrap_or_default();
                    tracing::warn!(?thrown, initializer = name, admin = %account.id, "a process initializer failed");
                }
            }
        })
    }
}

/// The active process initializers of an account (`found`) which run in a runner of `runtime` when it starts
/// ([`runs_on`]), in their order : the lowest `order` first, one without a number for its order before all the others
/// (as MongoDB sorts one without an order, `{ order: 1 }`), one whose order is NaN after them, two of the same order as
/// they were found.
fn initializers_for<'a>(found: &'a [Arc<Document>], runtime: &dyn am_sandbox::Runtime) -> Vec<&'a Arc<Document>> {
    let mut initializers: Vec<&Arc<Document>> =
        found.iter().filter(|initializer| runs_on(initializer, runtime)).collect();
    // A total order : a sort may panic on one which is not, and NaN is equal to nothing.
    let order = |initializer: &Document| initializer.get("order").and_then(as_number).unwrap_or(f64::NEG_INFINITY);
    initializers.sort_by(|a, b| order(a).total_cmp(&order(b)));
    initializers
}

/// Whether a piece of code which holds its language and its runtime (`codeLanguage`, `codeRuntime`) runs on a
/// runtime : the one it names, else any runtime of the family of its language.
fn runs_on(holder: &Document, runtime: &dyn am_sandbox::Runtime) -> bool {
    let written = Written::of(holder);
    Family::of_language(written.language.as_deref()) == Some(runtime.family())
        && written.runtime.is_none_or(|named| named == runtime.name())
}

/// How long a process initializer may run, in milliseconds : the minutes it gives itself
/// (`processInitializerTimeoutInMinutes`) when they are a positive number, else as long as any code of a request
/// (`sandbox.sandboxReqTimeout`). It is the time the Node.js backend gives an initializer tried from the admin panel
/// (`((minutes || 0) * 60 * 1000) || sandboxReqTimeout`).
fn timeout_of_initializer(app: &App, initializer: &Document) -> u64 {
    Timed::ProcessInitializer.timeout_ms(app, initializer)
}

/// The utility classes of an account which are written in one family of languages, with a name for the state they
/// are in : a runner which has them under that name has them as they are.
///
/// A utility class is used by the code of its own family : the runners of JavaScript take the ones written in
/// TypeScript or JavaScript.
#[derive(Clone)]
struct Classes {
    documents: Arc<[Arc<Document>]>,
    version: Arc<str>,
}

/// The utility classes of an account for one family of languages, as they were made of the list the cache of API
/// Maker's own data holds (`of`) : every run of code of the account asks for them, and their version is a hash of
/// all their code. They are made again when the cache holds another list, which it does once a class changed.
struct KeptClasses {
    of: Arc<[Arc<Document>]>,
    classes: Classes,
}

static KEPT_CLASSES: LazyLock<Mutex<HashMap<(bson::oid::ObjectId, Family), KeptClasses>>> =
    LazyLock::new(Mutex::default);

impl Classes {
    async fn of(app: &App, user: &Document, family: Family) -> Outcome<Self> {
        let Ok(user_id) = user.get_object_id("_id") else {
            return Ok(Self { documents: Arc::default(), version: Arc::from("0") });
        };
        let found = app.find_by(collection::UTILITY_CLASSES, &[("user", Is::Id(user_id))]).await?;
        // The list which is kept is the one these classes were made of, for as long as it is kept here : another
        // list is never at its place.
        if let Some(kept) = KEPT_CLASSES.lock().get(&(user_id, family))
            && Arc::ptr_eq(&kept.of, &found)
        {
            return Ok(kept.classes.clone());
        }
        let classes = Self::made_of(&found, family);
        KEPT_CLASSES.lock().insert((user_id, family), KeptClasses { of: found, classes: classes.clone() });
        Ok(classes)
    }

    /// The classes of a family among the utility classes of an account, and what names them as they are now.
    fn made_of(found: &[Arc<Document>], family: Family) -> Self {
        let documents: Arc<[Arc<Document>]> = found
            .iter()
            .filter(|class| Family::of_language(language_of(class).as_deref()) == Some(family))
            .cloned()
            .collect();
        let mut state = String::new();
        for class in documents.iter() {
            state.push_str(&class.get_object_id("_id").map(|id| id.to_hex()).unwrap_or_default());
            state.push_str(class.get_str("folderPath").unwrap_or_default());
            state.push_str(class.get_str("name").unwrap_or_default());
            state.push_str(&hash_code(class.get_str("utilityClassCodeJS").unwrap_or_default()));
            state.push(';');
        }
        Self { version: Arc::from(format!("{}:{}", documents.len(), hash_code(&state))), documents }
    }

    /// The classes as their runner takes them : the documents as they are (the code compiled, its source map).
    fn for_runner(&self) -> Vec<Document> {
        self.documents.iter().map(|class| (**class).clone()).collect()
    }
}

/// The utility classes of an account as its settings ask for them ([`crate::sites::hooks::code`]) : the ones written
/// in TypeScript or JavaScript, by the name code asks for them with, their folder and their name (`utils/Tax`).
/// Settings are TypeScript : a class of another language is none they could use.
///
/// # Errors
///
/// When the classes of the account can not be read.
pub(crate) async fn classes_for_settings(app: &App, user: &Document) -> Outcome<am_jslib::settings::Classes> {
    let classes = Classes::of(app, user, Family::JavaScript).await?.documents;
    Ok(Arc::new(move |asked: &str| {
        let class = classes.iter().find(|class| {
            let (folder, name) =
                (class.get_str("folderPath").unwrap_or_default(), class.get_str("name").unwrap_or_default());
            asked.len() == folder.len() + name.len() && asked.starts_with(folder) && asked.ends_with(name)
        })?;
        Some(am_jslib::settings::Class {
            code: class.get_str("utilityClassCodeJS").unwrap_or_default().to_owned(),
            map: class.get_str("utilityClassCodeMap").unwrap_or_default().to_owned(),
        })
    }))
}

/// What a piece of code which was saved is : its account, language, group of separate sandboxes and name, for
/// [`warm_up`].
#[derive(Debug, Clone)]
pub struct Saved {
    /// The id of the account.
    pub user: Bson,
    /// `codeLanguage`
    pub language: Option<String>,
    /// `codeRuntime`
    pub runtime: Option<String>,
    /// `separateSandboxSettings`
    pub separate: Option<Document>,
    /// The id of the custom API which is saved (`null` for a new one) : its group of separate sandboxes is the one it
    /// makes with the other custom APIs of the group once it is saved ([`crate::sandbox_env::group_settings`]).
    pub saving: Option<Bson>,
    /// What the code is, for the console : `custom API orders`.
    pub what: String,
    /// `runOnNativeProcess` : the code runs on the machine of the server, in no sandbox.
    pub native: bool,
}

/// A piece of code which was saved starts in a moment : the image of its group of separate sandboxes, or of the runtime
/// it names, is made ready in the background. Code which runs on the machine of the server (`runOnNativeProcess`) needs
/// no sandbox : no image is downloaded or built for it.
pub fn warm_up(app: &Arc<App>, saved: Saved) {
    let Some(family) = Family::of_language(saved.language.as_deref()) else { return };
    if saved.native {
        return;
    }
    // The image of the runtime a language runs on by default is made when the settings of the account are saved (for
    // the languages its code is written in), else when its code first runs.
    let own_image = crate::sandbox_env::group_of(saved.separate.as_ref()).is_some() || saved.runtime.is_some();
    if !own_image {
        return;
    }
    let app = Arc::clone(app);
    tokio::spawn(async move {
        let Ok(filter) =
            crate::sites::generic::cast_filter(crate::sites::models::Model::Users, &doc! { "_id": saved.user.clone() })
        else {
            return;
        };
        let Ok(Some(user)) = app.find_one(collection::USERS, filter).await else { return };
        // The group as it is once the code is saved : what it says with the other custom APIs of the group.
        let runtime = saved.runtime.as_deref();
        let Ok(group) = crate::sandbox_env::group_settings(
            &app,
            &user,
            family,
            runtime,
            saved.separate.as_ref(),
            saved.saving.as_ref(),
        )
        .await
        else {
            return;
        };
        let Ok(account) = crate::sandbox_env::account_of(&app, &user, None, family, runtime, group.as_ref()) else {
            return;
        };
        if let Err(error) = app.sandboxes.prepare(&account).await {
            tracing::warn!(%error, what = %saved.what, "the image of a group of separate sandboxes could not be built");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_code_changed_of_a_request_is_taken_over() {
        let mut req = doc! { "body": { "a": 1 }, "params": { "id": "5" }, "query": { "find": {} }, "headers": { "x": "y" }, "auth": { "u": 1 }, "apiUser": Bson::Null, "more": 1 };
        let mut was = Vec::new();
        let mut kept = vec![
            am_sandbox::Kept::new("apiUser", bson::bson!({ "name": "a" })),
            am_sandbox::Kept::new("other", Bson::Int32(1)),
        ];
        // What code leaves in the place of a part is that part from then on.
        changed_into(
            &mut req,
            doc! { "body": Bson::Null, "query": { "find": { "a": 1 } }, "more": "2", "new": true },
            &mut was,
            &mut kept,
        );
        assert_eq!(
            req,
            doc! { "body": Bson::Null, "params": { "id": "5" }, "query": { "find": { "a": 1 } }, "headers": { "x": "y" }, "auth": { "u": 1 }, "apiUser": Bson::Null, "more": "2", "new": true }
        );
        assert!(was.is_empty() && kept.len() == 2);
        // A part which is an object for the API and is one no more : what it was is kept, once, as it was at first.
        changed_into(
            &mut req,
            doc! { "params": Bson::Null, "headers": "none", "auth": 5, "query": [1] },
            &mut was,
            &mut kept,
        );
        changed_into(&mut req, doc! { "params": "again", "query": { "find": {} } }, &mut was, &mut kept);
        assert_eq!(req.get("params"), Some(&Bson::String("again".to_owned())));
        let names: Vec<&str> = was.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["params", "headers", "auth", "query"]);
        assert_eq!(was[0].1, bson::bson!({ "id": "5" }));
        assert_eq!(was[3].1, bson::bson!({ "find": { "a": 1 } }));
        // A part which was kept and which code changed is what the code left : it is not kept any more.
        changed_into(&mut req, doc! { "apiUser": { "name": "b" } }, &mut was, &mut kept);
        assert_eq!(req.get("apiUser"), Some(&bson::bson!({ "name": "b" })));
        assert_eq!(kept.iter().map(|part| part.name).collect::<Vec<_>>(), ["other"]);
    }

    #[test]
    fn the_hash_of_a_text_is_the_one_javascript_counts() {
        // `SGeneralUtils.hc` of the Node.js backend.
        assert_eq!(hash_code(""), "0");
        assert_eq!(hash_code("a"), "97");
        assert_eq!(hash_code("abc"), "96354");
        assert_eq!(hash_code("608ea15e890e0c4d20101a4dmodule.exports = 1;"), "1100090675");
        assert_eq!(hash_code("€uro"), "249288006");
        // Two units of UTF-16 for one letter.
        assert_eq!(hash_code("😀x"), "54959989");
    }

    #[test]
    fn what_holds_code_names_its_language_and_its_runtime() {
        let holder = doc! { "codeLanguage": " TypeScript ", "codeRuntime": " Bun " };
        assert_eq!(
            Written::of(&holder),
            Written { language: Some("TypeScript".to_owned()), runtime: Some("bun".to_owned()) }
        );
        // What names nothing, or names it with what is no text, names none.
        assert_eq!(Written::of(&doc! { "codeLanguage": "", "codeRuntime": 5 }), Written::default());
        let run = CodeToRun::default().written_in(&holder);
        assert_eq!((run.language.as_deref(), run.runtime.as_deref()), (Some("TypeScript"), Some("bun")));
    }

    #[tokio::test]
    async fn code_is_saved_in_a_language_api_maker_runs_for_a_runtime_of_it() {
        let (app, _root) = crate::testing::app().await;
        let refused = |item: Document| refusal_of(&app, &item);
        assert_eq!(refused(doc! {}), None);
        assert_eq!(refused(doc! { "codeLanguage": "typescript", "codeRuntime": "bun" }), None);
        assert_eq!(refused(doc! { "codeLanguage": " JS ", "codeRuntime": "Node" }), None);
        assert_eq!(refused(doc! { "codeLanguage": "typescript", "codeRuntime": "deno" }), None);
        // A runtime API Maker does not run is none, whatever runs JavaScript elsewhere.
        assert_eq!(
            refused(doc! { "codeLanguage": "typescript", "codeRuntime": "txiki" }).as_deref(),
            Some("'txiki' is no known runtime. The runtimes of JavaScript / TypeScript : node, bun, deno.")
        );
        assert!(
            refused(doc! { "versions": [{ "postHooks": [{ "codeRuntime": "Txiki" }] }] })
                .is_some_and(|refused| refused.starts_with("'txiki' is no known runtime."))
        );
        // Code is written in JavaScript or TypeScript, and runs on one of their runtimes.
        for language in ["csharp", "python", "php", "go", "rust", "java", "kotlin", "cobol"] {
            assert_eq!(
                refused(doc! { "codeLanguage": language }),
                Some(format!("'{language}' is no supported language : typescript or javascript.")),
                "{language}"
            );
        }
        assert!(
            refused(doc! { "codeRuntime": "python" })
                .is_some_and(|refused| refused.starts_with("'python' is no known runtime."))
        );
        // The versions, the hooks and the listeners of an item are looked at, wherever they are.
        let item = doc! { "versions": [{ "preHooks": [{ "codeLanguage": "php", "codeRuntime": "bun" }] }] };
        assert_eq!(refused(item).as_deref(), Some("'php' is no supported language : typescript or javascript."));
        let item = doc! { "eventListeners": [{ "versions": [{ "codeLanguage": "ruby" }] }] };
        assert!(refused(item).expect("refused").starts_with("'ruby' is no supported language"));
        // What only looks like it is not : a column of a schema called `codeLanguage`.
        assert_eq!(refused(doc! { "properties": { "codeLanguage": "string", "codeRuntime": "string" } }), None);
        assert_eq!(holders_of(&doc! { "versions": [{ "postHooks": [{}, {}] }, 5], "preHooks": [{}] }).len(), 5);
    }

    #[tokio::test]
    async fn the_code_of_an_api_and_all_its_hooks_are_one_language_on_one_runtime() {
        let (app, _root) = crate::testing::app().await;
        let user = doc! {};
        let refused = |api: &Document| mixed_refusal(&app, &user, &custom_api_pieces(api));
        let said = "The code of an API and all its hooks are written in one language and run on one runtime : ";
        // The code alone, and hooks written in its language for its runtime : in the same words or in others.
        assert_eq!(refused(&doc! {}), None);
        let alike = doc! { "codeLanguage": "typescript", "versions": [
            { "preHooks": [{}, { "codeLanguage": "javascript" }], "postHooks": [{ "codeLanguage": " TS ", "codeRuntime": "Node" }] },
            { "isActive": false, "preHooks": [{ "codeRuntime": "node" }] },
        ] };
        assert_eq!(refused(&alike), None);
        assert_eq!(custom_api_pieces(&alike).len(), 5);
        // Another runtime of the same language. A hook which is not in use counts : turning it on changes nothing then.
        let other_runtime = doc! { "versions": [{ "postHooks": [{}, { "codeRuntime": "bun", "isActive": false }] }] };
        assert_eq!(
            refused(&other_runtime),
            Some(format!(
                "{said}the code of the API is JavaScript / TypeScript on Node.js, post hook 2 is JavaScript / TypeScript on Bun."
            ))
        );
        // The runtime the settings of the account name for the family is the one of code which names none.
        let on_bun = doc! { "settings": { "sandbox": { "environments": { "javascript": { "runtime": "bun" } } } } };
        let names_bun = doc! { "versions": [{ "preHooks": [{ "codeRuntime": "bun" }] }] };
        assert_eq!(
            Spoken::of(&app, &on_bun, &doc! {}).map(|spoken| spoken.label()).as_deref(),
            Some("JavaScript / TypeScript on Bun")
        );
        assert_eq!(mixed_refusal(&app, &on_bun, &custom_api_pieces(&names_bun)), None);
        assert!(
            refused(&names_bun)
                .is_some_and(|refused| refused.ends_with("pre hook 1 is JavaScript / TypeScript on Bun."))
        );
        // Settings which name a runtime API Maker does not run : the default one of the family runs the code. Code
        // which names such a runtime itself is no piece of any language : it is refused for itself.
        let on_none = doc! { "settings": { "sandbox": { "environments": { "javascript": { "runtime": "txiki" } } } } };
        assert_eq!(
            Spoken::of(&app, &on_none, &doc! {}).map(|spoken| spoken.label()).as_deref(),
            Some("JavaScript / TypeScript on Node.js")
        );
        assert!(Spoken::of(&app, &user, &doc! { "codeRuntime": "txiki" }).is_none());
        // Hooks alone : the ones of a table, of a system API.
        let hooks = doc! { "preHooks": [{ "codeRuntime": "bun" }], "postHooks": [{ "codeRuntime": "bun" }, { "codeRuntime": "node" }] };
        assert_eq!(
            mixed_refusal(&app, &user, &hook_pieces(&hooks, " of the table 'orders'")),
            Some(format!(
                "{said}pre hook 1 of the table 'orders' is JavaScript / TypeScript on Bun, post hook 2 of the table 'orders' is JavaScript / TypeScript on Node.js."
            ))
        );
        assert_eq!(
            mixed_refusal(
                &app,
                &user,
                &hook_pieces(&doc! { "preHooks": [{ "codeRuntime": "node" }, { "codeRuntime": " Node " }] }, "")
            ),
            None
        );
        assert_eq!(mixed_refusal(&app, &user, &[]), None);
        // A language API Maker does not run is refused for itself, not here.
        assert_eq!(refused(&doc! { "versions": [{ "preHooks": [{ "codeLanguage": "cobol" }] }] }), None);
        assert!(refusal_of(&app, &doc! { "versions": [{ "preHooks": [{ "codeLanguage": "cobol" }] }] }).is_some());
    }

    #[test]
    fn holders_written_the_same_way_are_seen_at_once() {
        let none: [&Document; 0] = [];
        assert!(written_alike(none));
        assert!(written_alike([
            &doc! {},
            &doc! { "codeLanguage": "", "codeRuntime": " " },
            &doc! { "codeLanguage": 5 }
        ]));
        assert!(written_alike([
            &doc! { "codeLanguage": "javascript", "codeRuntime": "bun" },
            &doc! { "codeLanguage": " javascript", "codeRuntime": "bun " }
        ]));
        // Other words for the same language are looked at closer.
        assert!(!written_alike([&doc! {}, &doc! { "codeLanguage": "typescript" }]));
        assert!(!written_alike([&doc! { "codeRuntime": "node" }, &doc! { "codeRuntime": "bun" }]));
    }

    #[test]
    fn an_initializer_runs_on_the_runtimes_which_can_run_it() {
        let runtimes = am_sandbox::Runtimes::built_in();
        let on = |holder: Document, runtime: &str| runs_on(&holder, runtimes.get(runtime).expect("a runtime").as_ref());
        // TypeScript which names no runtime : every runtime of JavaScript.
        assert!(on(doc! {}, "node") && on(doc! {}, "bun") && on(doc! { "codeLanguage": "typescript" }, "deno"));
        // The runtime it names only.
        assert!(on(doc! { "codeRuntime": "bun" }, "bun") && !on(doc! { "codeRuntime": "bun" }, "node"));
        // Another language runs on none of them.
        assert!(!on(doc! { "codeLanguage": "python" }, "node") && !on(doc! { "codeLanguage": "python" }, "bun"));
        assert!(!on(doc! { "codeLanguage": "cobol" }, "node"));
    }

    #[test]
    fn a_runner_runs_the_initializers_of_its_runtime_in_their_order() {
        let runtimes = am_sandbox::Runtimes::built_in();
        let found: Vec<Arc<Document>> = [
            doc! { "name": "warm", "order": 2 },
            doc! { "name": "on bun", "order": 1, "codeLanguage": "typescript", "codeRuntime": "bun" },
            doc! { "name": "in python", "order": 1, "codeLanguage": "python", "codeRuntime": "python" },
            doc! { "name": "no order" },
            doc! { "name": "in javascript", "order": 1, "codeLanguage": "javascript" },
            doc! { "name": "half", "order": 1.5 },
            doc! { "name": "not a number", "order": f64::NAN },
            doc! { "name": "order in words", "order": "3" },
            doc! { "name": "in go", "order": 0, "codeLanguage": "go" },
        ]
        .into_iter()
        .map(Arc::new)
        .collect();
        let names = |runtime: &str| -> Vec<String> {
            let runtime = runtimes.get(runtime).expect("a runtime");
            initializers_for(&found, runtime.as_ref())
                .iter()
                .map(|initializer| initializer.get_str("name").unwrap_or_default().to_owned())
                .collect()
        };
        // Code of JavaScript which names no runtime runs on Node.js and on Bun ; what names Bun on Bun alone. The lowest
        // order first ; an order which is no number first (MongoDB sorts one without an order so), NaN last ; two of
        // the same order as they were found.
        assert_eq!(names("node"), ["no order", "order in words", "in javascript", "half", "warm", "not a number"]);
        assert_eq!(
            names("bun"),
            ["no order", "order in words", "on bun", "in javascript", "half", "warm", "not a number"]
        );
        // Code of another language runs on neither : "in python" and "in go" are on no list.
        // Many whose orders are no number, or none : they are sorted by a total order, which a sort needs (it may panic
        // on one which is not).
        let many: Vec<Arc<Document>> = (0..64)
            .map(|at| {
                Arc::new(match at % 3 {
                    0 => doc! { "order": f64::NAN },
                    1 => doc! { "order": 64 - at },
                    _ => doc! {},
                })
            })
            .collect();
        let node = runtimes.get("node").expect("a runtime");
        let sorted = initializers_for(&many, node.as_ref());
        assert_eq!(sorted.len(), 64);
        let orders: Vec<f64> = sorted
            .iter()
            .map(|initializer| initializer.get("order").and_then(as_number).unwrap_or(f64::NEG_INFINITY))
            .collect();
        assert!(orders.windows(2).all(|pair| pair[0].total_cmp(&pair[1]).is_le()), "{orders:?}");
    }

    #[tokio::test]
    async fn an_initializer_stops_after_its_minutes_else_after_the_timeout_of_the_sandbox() {
        let (app, _root) = crate::testing::app_with(&[("am__sandbox__sandboxReqTimeout", "9000")]).await;
        let timeout = |minutes: Option<Bson>| {
            let mut initializer = doc! { "name": "warm", "order": 1 };
            if let Some(minutes) = minutes {
                initializer.insert("processInitializerTimeoutInMinutes", minutes);
            }
            timeout_of_initializer(&app, &initializer)
        };
        // Minutes which are a positive number, as MongoDB holds a number.
        assert_eq!(timeout(Some(Bson::Int32(2))), 120_000);
        assert_eq!(timeout(Some(Bson::Int64(3))), 180_000);
        assert_eq!(timeout(Some(Bson::Double(1.5))), 90_000);
        // No minutes, or minutes which are no positive number : as long as any code of a request. A number in words is
        // none (the panel saves a number).
        let no_minutes = [
            None,
            Some(Bson::Int32(0)),
            Some(Bson::Double(0.0)),
            Some(Bson::Int32(-1)),
            Some(Bson::Double(f64::NAN)),
            Some(Bson::Null),
            Some(Bson::String("5".to_owned())),
            Some(Bson::Boolean(true)),
        ];
        for minutes in no_minutes {
            assert_eq!(timeout(minutes.clone()), 9000, "{minutes:?}");
        }
    }

    #[tokio::test]
    async fn every_item_gives_its_code_the_time_it_names_else_the_default_of_its_kind() {
        let (app, _root) = crate::testing::app_with(&[("am__sandbox__sandboxReqTimeout", "9000")]).await;
        let fields: Vec<&str> = Timed::ALL.iter().map(|timed| timed.field()).collect();
        assert_eq!(
            fields,
            [
                "customApiTimeoutInSeconds",
                "eventListenerTimeoutInMinutes",
                "schedulerTimeoutInMinutes",
                "dbMigrationTimeoutInMinutes",
                "processInitializerTimeoutInMinutes",
            ]
        );
        for timed in Timed::ALL {
            let with = |value: Bson| {
                let mut holder = doc! { "name": "x" };
                holder.insert(timed.field(), value);
                holder
            };
            // A custom API names seconds, the others minutes.
            let unit = if timed == Timed::CustomApi { 1000 } else { 60_000 };
            assert_eq!(timed.timeout_ms(&app, &with(Bson::Int32(2))), 2 * unit, "{timed:?}");
            assert_eq!(timed.timeout_ms(&app, &with(Bson::Int64(3))), 3 * unit, "{timed:?}");
            assert_eq!(timed.timeout_ms(&app, &with(Bson::Double(1.5))), 3 * unit / 2, "{timed:?}");
            // An item which names no time : as long as a request for what a request or a sandbox waits for, ten
            // minutes for what runs on its own.
            let default = match timed {
                Timed::Scheduler | Timed::MigrationScript => DEFAULT_CODE_TIMEOUT_MS,
                Timed::CustomApi | Timed::EventListener | Timed::ProcessInitializer => 9000,
            };
            assert_eq!(timed.default_ms(&app), default, "{timed:?}");
            assert_eq!(timed.timeout_ms(&app, &doc! { "name": "x" }), default, "{timed:?}");
            let no_time = [
                Bson::Int32(0),
                Bson::Double(-1.0),
                Bson::Double(f64::NAN),
                Bson::Double(f64::INFINITY),
                Bson::Null,
                Bson::String("5".to_owned()),
                Bson::Boolean(true),
            ];
            for none in no_time {
                assert_eq!(timed.named_ms(&with(none.clone())), None, "{timed:?} {none:?}");
                assert_eq!(timed.timeout_ms(&app, &with(none.clone())), default, "{timed:?} {none:?}");
            }
            // The field of another kind names no time for this one.
            for other in Timed::ALL.into_iter().filter(|other| *other != timed) {
                let mut holder = doc! {};
                holder.insert(other.field(), 7);
                assert_eq!(timed.named_ms(&holder), None, "{timed:?} {other:?}");
            }
        }
        // A time shorter than a millisecond is one millisecond.
        assert_eq!(Timed::CustomApi.named_ms(&doc! { "customApiTimeoutInSeconds": 0.0001 }), Some(1));
    }

    /// What a run of a piece of code is given : a request with every part of it, for an account the run reads nothing
    /// of (it has no id : no utility class is asked for).
    fn exchange() -> Exchange {
        Exchange { req: doc! { "body": {}, "params": {}, "query": {}, "headers": {} }, ..Exchange::default() }
    }

    /// Code of an item which runs on the runner of the machine of the server (`runOnNativeProcess`) is given the time
    /// of its item, as in a sandbox : the run ends in the words of the API when the time is over, the runner which held
    /// the code is ended, and the next code meets a new runner. It does nothing on a machine without Node.js.
    #[tokio::test]
    async fn code_on_the_runner_of_the_machine_ends_in_the_time_of_its_item() {
        if !has("node") {
            return;
        }
        let (app, _root) = crate::testing::app_with(&[("am__port", "47993")]).await;
        let user = doc! { "apiPath": "timeouts" };
        let native = |text: &str| CodeToRun {
            code: Code { api_category: "CUSTOM_APIS".to_owned(), code: text.to_owned(), ..Code::default() },
            native: Bson::Boolean(true),
            ..CodeToRun::default()
        };
        let pid = native("module.exports = async () => process.pid;");
        let runner_of = |exchange: &Exchange| exchange.res.get("output").and_then(as_number).expect("a process");
        let mut first = exchange();
        run(&app, "CUSTOM_APIS", &user, std::slice::from_ref(&pid), &mut first, 20_000).await.expect("a run");
        let before = runner_of(&first);

        let slow = native(
            "module.exports = async () => { await new Promise(done => setTimeout(done, 5000)); return 'late'; };",
        );
        let started = std::time::Instant::now();
        let late = run(&app, "CUSTOM_APIS", &user, &[slow], &mut exchange(), 400).await;
        match late {
            Err(Thrown::Exception(exception)) => assert_eq!(exception.message, "API didn't respond in 400ms."),
            other => panic!("the code did not end in its time : {other:?}"),
        }
        assert!(started.elapsed() < Duration::from_secs(4), "{:?}", started.elapsed());

        let mut next = exchange();
        run(&app, "CUSTOM_APIS", &user, std::slice::from_ref(&pid), &mut next, 20_000).await.expect("a run after");
        assert_ne!(runner_of(&next), before, "the runner which held the code was ended");
        app.sandboxes.shutdown().await;
    }

    /// What ran the code, for a caller who asks with `x-am-meta` : a sandbox says its port, and a run handed on to one
    /// of the oldest sandboxes of its account says who handed it on too. The runner of the machine of the server
    /// (`runOnNativeProcess`) is said as well : this server and the runtime, with no port, and never handed on.
    #[test]
    fn what_ran_the_code_is_said_for_a_sandbox_and_for_the_runner_of_the_machine() {
        let server = crate::servers::Server {
            id: "server-1".to_owned(),
            name: "primary".to_owned(),
            process: "process-1".to_owned(),
            ..crate::servers::Server::default()
        };
        let by = |port: Option<u16>, handed: bool| am_sandbox::RanBy { port, handed, waited: Duration::ZERO };
        let entry = |port: Bson, runtime: &str, native: bool, handed: bool| {
            Bson::Document(doc! {
                "apiCategory": "CUSTOM_APIS",
                "serverId": "server-1",
                "serverName": "primary",
                "processId": "process-1",
                "port": port,
                "runtime": runtime,
                "runOnNativeProcess": native,
                "publishToRedis": handed,
                "enableSeparateSandboxForThis": Bson::Undefined,
                "allowAllPackagesOfAdmin": false,
            })
        };
        let port = Bson::Int32(49731);

        // A sandbox of the account.
        assert_eq!(
            ran_by(&server, "CUSTOM_APIS", "node", None, &by(Some(49731), false)),
            [entry(port.clone(), "node", false, false)]
        );
        // Handed on to one of the oldest sandboxes : the one which ran it, then the one which handed it on.
        assert_eq!(
            ran_by(&server, "CUSTOM_APIS", "bun", None, &by(Some(49731), true)),
            [entry(port.clone(), "bun", false, false), entry(port, "bun", false, true)]
        );
        // The runner of the machine of the server : no port, and no run is handed on to it.
        for handed in [false, true] {
            assert_eq!(
                ran_by(&server, "CUSTOM_APIS", "node", None, &by(None, handed)),
                [entry(Bson::Null, "node", true, false)],
                "handed : {handed}"
            );
        }
        // Code of a group of separate sandboxes names its group, and whether the sandboxes of the group have the
        // packages of the account too (`insertRunByMetaInfo`).
        let group = doc! { "enableSeparateSandboxForThis": "reports", "runtime": "bun", "packages": { "allowAllPackagesOfAdmin": true, "sandboxPackages": [] } };
        let mut of_group = entry(Bson::Int32(49731), "bun", false, false);
        if let Bson::Document(of_group) = &mut of_group {
            of_group.insert("enableSeparateSandboxForThis", "reports");
            of_group.insert("allowAllPackagesOfAdmin", true);
        }
        assert_eq!(ran_by(&server, "CUSTOM_APIS", "bun", Some(&group), &by(Some(49731), false)), [of_group]);
        let own = doc! { "enableSeparateSandboxForThis": "pdf" };
        let ran = ran_by(&server, "CUSTOM_APIS", "node", Some(&own), &by(Some(49731), true));
        assert_eq!(ran.len(), 2, "{ran:?}");
        for entry in &ran {
            let entry = entry.as_document().expect("an entry");
            assert_eq!(entry.get_str("enableSeparateSandboxForThis").ok(), Some("pdf"), "{entry:?}");
            assert_eq!(entry.get_bool("allowAllPackagesOfAdmin").ok(), Some(false), "{entry:?}");
        }
        // On the machine of the server the code ran in no sandbox of its group : it names none.
        assert_eq!(
            ran_by(&server, "CUSTOM_APIS", "bun", Some(&group), &by(None, false)),
            [entry(Bson::Null, "bun", true, false)]
        );
    }

    /// Code which runs on the runner of the machine of the server (`runOnNativeProcess`) says what ran it to a caller
    /// who asks with `x-am-meta`, as code in a sandbox does : this server and the runtime, with no port. Without the
    /// header, or with `false`, nothing is said. It does nothing on a machine without Node.js.
    #[tokio::test]
    async fn code_on_the_runner_of_the_machine_says_what_ran_it_when_the_meta_is_asked_for() {
        if !has("node") {
            return;
        }
        let (app, _root) = crate::testing::app_with(&[("am__port", "47994")]).await;
        let user = doc! { "apiPath": "meta" };
        let code = CodeToRun {
            code: Code {
                api_category: "CUSTOM_APIS".to_owned(),
                code: "module.exports = async () => 'ran';".to_owned(),
                ..Code::default()
            },
            native: Bson::Boolean(true),
            runtime: Some("node".to_owned()),
            ..CodeToRun::default()
        };
        let with = |headers: Document| Exchange {
            req: doc! { "body": {}, "params": {}, "query": {}, "headers": headers },
            ..Exchange::default()
        };

        for asked in [doc! { "x-am-meta": "true" }, doc! { "x-am-meta": "TRUE" }] {
            let mut exchange = with(asked.clone());
            run(&app, "CUSTOM_APIS", &user, std::slice::from_ref(&code), &mut exchange, 20_000).await.expect("a run");
            assert_eq!(exchange.res.get_str("output").ok(), Some("ran"), "{asked}");
            let said = exchange.res.get_array("runBy").unwrap_or_else(|_| panic!("what ran the code : {asked}"));
            let expected = doc! {
                "apiCategory": "CUSTOM_APIS",
                "serverId": &app.server.id,
                "serverName": &app.server.name,
                "processId": &app.server.process,
                "port": Bson::Null,
                "runtime": "node",
                "runOnNativeProcess": true,
                "publishToRedis": false,
                "enableSeparateSandboxForThis": Bson::Undefined,
                "allowAllPackagesOfAdmin": false,
            };
            assert_eq!(said, &[Bson::Document(expected)], "{asked}");
        }

        for not_asked in [doc! {}, doc! { "x-am-meta": "false" }] {
            let mut exchange = with(not_asked.clone());
            run(&app, "CUSTOM_APIS", &user, std::slice::from_ref(&code), &mut exchange, 20_000).await.expect("a run");
            assert_eq!(exchange.res.get_str("output").ok(), Some("ran"), "{not_asked}");
            assert_eq!(exchange.res.get("runBy"), None, "{not_asked}");
        }
        app.sandboxes.shutdown().await;
    }

    /// Code which runs in the server itself ([`crate::lean`]) is given the time of its item too : what it asked of
    /// `g.sys` is not waited for longer. The database of the application of the tests never answers.
    #[tokio::test]
    async fn code_in_the_server_ends_in_the_time_of_its_item() {
        let (app, _root) = crate::testing::app().await;
        // An account whose instance waits for a server which never answers : the call outlives the time of its item.
        let user_id = bson::oid::ObjectId::new();
        let database = app.meta.database();
        database
            .collection::<Document>(crate::app::collection::USERS)
            .insert_one(doc! { "_id": user_id, "apiPath": "timeouts", "userType": "ADMIN", "active": true })
            .await
            .expect("the account");
        database
            .collection::<Document>(crate::app::collection::INSTANCES)
            .insert_one(doc! {
                "user": user_id, "active": true, "name": "shop", "type": "MONGO_DB",
                "connectionStringForTesting": "mongodb://10.255.255.1:27017/?directConnection=true&serverSelectionTimeoutMS=5000",
            })
            .await
            .expect("the instance");
        database
            .collection::<Document>(crate::app::collection::SCHEMAS)
            .insert_one(doc! {
                "user": user_id, "instanceName": "shop", "databaseName": "shop", "collectionName": "orders",
                "properties": { "total": { "type": "number" } },
            })
            .await
            .expect("the schema");
        let text = "\"use strict\";\nasync function main(g) { return await g.sys.db.getAll({ instance: 'shop', database: 'shop', collection: 'orders' }); }\nmodule.exports = main;";
        assert!(crate::lean::known(text).is_lean(), "the code runs in the server");
        let code = CodeToRun {
            code: Code { api_category: "CUSTOM_APIS".to_owned(), code: text.to_owned(), ..Code::default() },
            native: Bson::Boolean(false),
            ..CodeToRun::default()
        };
        let started = std::time::Instant::now();
        let ran = run(&app, "CUSTOM_APIS", &doc! { "apiPath": "timeouts" }, &[code], &mut exchange(), 300).await;
        match ran {
            Err(Thrown::Exception(exception)) => assert_eq!(exception.message, "API didn't respond in 300ms."),
            other => panic!("the code did not end in its time : {other:?}"),
        }
        assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
    }

    #[test]
    fn errors_of_the_code_are_objects() {
        assert_eq!(errors_of(&doc! { "errors": [] }), None);
        assert_eq!(errors_of(&doc! {}), None);
        assert_eq!(
            errors_of(&doc! { "errors": [{ "code": 400, "message": "no" }, "text"] }),
            Some(vec![doc! { "code": 400, "message": "no" }, doc! { "message": "text" }])
        );
    }

    #[test]
    fn what_could_not_run_is_said_in_the_words_of_the_api() {
        let Thrown::Exception(exception) = could_not_run(&SandboxError::TimedOut(400), 13_000) else {
            panic!("an exception")
        };
        assert_eq!(exception.message, "API didn't respond in 13000ms.");
        assert_eq!(exception.fields.get_i32("code").ok(), Some(500));
        let Thrown::Exception(exception) = could_not_run(&SandboxError::Gone, 13_000) else { panic!("an exception") };
        assert_eq!(exception.message, "The sandbox stopped before the API responded.");
        // Code which needed more memory than it may take : the limit it met, and where a person gives it more.
        let full = SandboxError::OutOfMemory(am_sandbox::OutOfMemory::Sandbox(Some(512)));
        let Thrown::Exception(exception) = could_not_run(&full, 13_000) else { panic!("an exception") };
        assert_eq!(
            exception.message,
            "The code ran out of memory : its sandbox may take 512 MB. Give it more in Sandbox Settings, on the tab Resources, or keep less in memory at a time."
        );
        assert_eq!(exception.fields.get_i32("code").ok(), Some(500));
    }

    /// Whether a program is installed on this machine.
    fn has(program: &str) -> bool {
        std::process::Command::new(program).arg("--version").output().is_ok_and(|output| output.status.success())
    }

    /// The runners of the sandboxes of the environment of an account, by sandbox.
    async fn runners_of(app: &App, account: &Account) -> Vec<usize> {
        let seen = app.sandboxes.snapshot(Some(account.id.as_str())).await;
        seen.iter()
            .filter(|sandbox| sandbox.environment == account.environment.key)
            .map(|sandbox| sandbox.runners)
            .collect()
    }

    /// The runners of the sandboxes of the environment of an account which are being opened.
    async fn opening_of(app: &App, account: &Account) -> usize {
        let seen = app.sandboxes.snapshot(Some(account.id.as_str())).await;
        seen.iter()
            .filter(|sandbox| sandbox.environment == account.environment.key)
            .map(|sandbox| sandbox.opening)
            .sum()
    }

    /// The id of a process, as a runner sent it.
    fn process_of(value: Option<&Bson>) -> Option<i64> {
        match value? {
            Bson::Int32(id) => Some(i64::from(*id)),
            Bson::Int64(id) => Some(*id),
            _ => None,
        }
    }

    /// Runs `job` in the sandbox of `account`, eight runs at once, twice : the first ones keep the first runner of the
    /// sandbox busy and it opens more runners meanwhile, the next ones are spread over all of them. Gives the processes
    /// the runs of the second time ran in (what `job` answers).
    async fn twice_eight_at_once(app: &App, account: &Account, job: &Job) -> Vec<i64> {
        let mut processes = Vec::new();
        for time in 0..2 {
            let runs = (0..8).map(|_| {
                app.sandboxes.run(Place::Sandbox, account, job, Arc::new(am_sandbox::NoCalls), Duration::from_secs(60))
            });
            for outcome in futures_util::future::join_all(runs).await {
                let (ran, _) = outcome.expect("a run");
                processes.push(process_of(ran.res.get("output")).expect("a process"));
            }
            if time == 0 {
                processes.clear();
                let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
                while runners_of(app, account).await.first().is_none_or(|runners| *runners < 2)
                    && tokio::time::Instant::now() < deadline
                {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            }
        }
        processes
    }

    /// The process initializers of an account, for real : a scratch MongoDB holds them (`AM_TEST_MONGODB`, see
    /// [`crate::testing::app_on_store_with`]) and the sandboxes are processes of this machine
    /// (`AM_SANDBOX_HOST=local`). Every runner of a sandbox runs the active ones of its runtime, in their order, once :
    /// the first one when the sandbox starts, and each one the sandbox opens because it is busy. Nothing is done
    /// without the variable ; a runtime which is not installed on this machine is passed over.
    ///
    /// ```sh
    /// AM_TEST_MONGODB='mongodb://127.0.0.1:27117/am_core_test?replicaSet=rs0' cargo test -p am-core --lib initializers_of_an_account
    /// ```
    #[tokio::test]
    async fn the_initializers_of_an_account_run_once_in_each_runner_of_their_runtime() {
        let settings = [("AM_SANDBOX_HOST", "local"), ("am__port", "47991")];
        let Some((app, root)) = crate::testing::app_on_store_with("initializers_once", &settings).await else {
            return;
        };
        // Each initializer writes a line when it runs : its name, the runtime it ran on, the process of its runner.
        let marks = root.path().join("initialized.txt");
        let path = serde_json::to_string(&marks.to_string_lossy()).expect("a text");
        let javascript = |name: &str| {
            format!(
                "module.exports = async () => {{ require('fs').appendFileSync({path}, '{name} ' + (typeof Bun === 'undefined' ? 'node' : 'bun') + ' ' + process.pid + '\\n'); }};"
            )
        };
        let python = format!(
            "import os\n\n\nasync def main(g):\n    with open({path}, 'a') as marks:\n        marks.write('in python python ' + str(os.getpid()) + '\\n')\n"
        );
        let user_id = bson::oid::ObjectId::new();
        let user = doc! {
            "_id": user_id,
            "apiPath": "initializers",
            "settings": { "sandbox": { "sandboxCount": 1 } },
        };
        let database = app.meta.database();
        database.collection::<Document>(collection::USERS).insert_one(&user).await.expect("the account");
        let initializers = [
            doc! { "name": "warm", "order": 2, "active": true, "processInitializerCodeJS": javascript("warm") },
            doc! { "name": "on bun", "order": 1, "active": true, "codeLanguage": "typescript", "codeRuntime": "bun", "processInitializerCodeJS": javascript("on bun") },
            doc! { "name": "in python", "order": 3, "active": true, "codeLanguage": "python", "processInitializerCodeJS": python },
            doc! { "name": "off", "order": 0, "active": false, "processInitializerCodeJS": javascript("off") },
        ];
        let initializers = initializers.into_iter().map(|mut initializer| {
            initializer.insert("user", user_id);
            initializer
        });
        database.collection::<Document>(PROCESS_INITIALIZERS).insert_many(initializers).await.expect("initializers");
        let lines = || -> Vec<String> {
            std::fs::read_to_string(&marks).unwrap_or_default().lines().map(str::to_owned).collect()
        };
        let job = |code: &str| Job {
            admin: user_id.to_hex(),
            admin_path: "initializers".to_owned(),
            codes: vec![Code { api_category: "CUSTOM_API".to_owned(), code: code.to_owned(), ..Code::default() }],
            req: doc! { "body": {}, "params": {}, "query": {} },
            res: doc! { "errors": [] },
            ..Job::default()
        };
        let slow = job(
            "module.exports = async () => { await new Promise(done => setTimeout(done, 200)); return process.pid; };",
        );
        let cases = [
            ("node", Family::JavaScript, &slow, vec!["warm node"]),
            ("bun", Family::JavaScript, &slow, vec!["on bun bun", "warm bun"]),
        ];
        for (program, family, job, expected) in cases {
            if !has(program) {
                continue;
            }
            let runtime = program.trim_end_matches('3');
            let account =
                crate::sandbox_env::account_of(&app, &user, None, family, Some(runtime), None).expect("an account");
            let before = lines().len();
            let processes = twice_eight_at_once(&app, &account, job).await;
            // The sandbox opened more runners, and the runs met them.
            let mut distinct = processes.clone();
            distinct.sort_unstable();
            distinct.dedup();
            assert!(distinct.len() > 1, "{runtime} : {processes:?}");
            // What each runner ran, by its process : once a runner is there, it ran them. Runners may still be opening
            // when the runs are over : they are waited for. A runner runs the initializers before it is open, so the
            // lines and the runners are read once none is being opened : read while one was, the lines held one runner
            // more than the sandbox (seen 2026-11-08 : 9 lines for 8 runners).
            let by_runner = || {
                let mut by_runner: std::collections::BTreeMap<i64, Vec<String>> = std::collections::BTreeMap::new();
                for line in lines().split_off(before) {
                    let (said, process) = line.rsplit_once(' ').expect("a process");
                    by_runner.entry(process.parse().expect("a process")).or_default().push(said.to_owned());
                }
                by_runner
            };
            let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
            let (runners, by_runner) = loop {
                // None is opened once the runs are over : what is read after a look which found none stays.
                let settled = opening_of(&app, &account).await == 0;
                let (runners, by_runner) = (runners_of(&app, &account).await, by_runner());
                if (settled && runners.first().copied() == Some(by_runner.len()))
                    || tokio::time::Instant::now() >= deadline
                {
                    break (runners, by_runner);
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            };
            // Every runner of the sandbox ran the initializers of its runtime, once, in their order ; the runs met
            // only runners which had.
            assert_eq!(runners, [by_runner.len()], "{runtime} : {by_runner:?}");
            assert!(by_runner.values().all(|said| *said == expected), "{runtime} : {by_runner:?}");
            assert!(distinct.iter().all(|process| by_runner.contains_key(process)), "{processes:?} {by_runner:?}");
        }
        app.sandboxes.shutdown().await;
        crate::testing::drop_database(&app).await;
    }
}
