//! The actions the page takes on a finding (`SecurityActionUtils`).
//!
//! Every change goes through the routes of the models (their checks, the compile of a hook, the sync of the local
//! client), never straight to a collection; then the account is scanned again, so the report shows what the change
//! achieved. What was done, and what was refused, is written into the action log of the report.

use std::sync::Arc;

use am_sandbox::Family;
use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use super::code::place::{self, Place};
use super::code::{lexer, patch};
use super::{fix_templates, hook_analyzer, report, rules, scan};
use crate::app::{App, collection};
use crate::error::{Outcome, Thrown};
use crate::git::write::lean_document;
use crate::sites::generic::{self, Call, Operation};
use crate::sites::models::Model;

/// The flags of a group which reach everything of a kind (`BROAD_FLAGS`).
const BROAD_FLAGS: [&str; 8] = [
    "allInstances",
    "allDatabases",
    "allCollections",
    "allInstanceApis",
    "allFields",
    "allCustomApis",
    "allSystemApis",
    "allWebSocketEvents",
];
/// The lists of what a group reaches by name (`GRANT_FIELDS`).
const GRANT_FIELDS: [&str; 8] = [
    "instanceNames",
    "databaseNames",
    "collectionNames",
    "supportedApiNames",
    "fields",
    "customApiNames",
    "systemApiNames",
    "webSocketEventNames",
];
/// The actions which change code : the page shows the change before it is made ([`preview`]).
const CODE_ACTIONS: [&str; 11] = [
    "SET_ROW_ACCESS",
    "MARK_WRITABLE_COLUMNS",
    "SET_SERVER_WRITES",
    "SET_DATABASE_PURPOSE",
    "SET_PUBLIC_ACCESS",
    "ADD_ROW_SCOPE_HOOK",
    "REPLACE_HOOK_CODE",
    "ADD_INTERNAL_GUARD",
    "REQUIRE_TOKEN_ACCESS",
    "APPLY_CODE_FIX",
    "ADD_TOKEN_FIELD",
];
/// The collections whose code a fix of the code scan changes (the code units of the snapshot).
const CODE_COLLECTIONS: [&str; 13] = [
    collection::CUSTOM_APIS,
    collection::INSTANCE_HOOKS,
    collection::DATABASE_HOOKS,
    collection::COLLECTION_HOOKS,
    collection::INSTANCE_API_HOOKS,
    collection::SYSTEM_API_HOOKS,
    collection::SCHEDULERS,
    collection::WEB_SOCKET_EVENTS,
    collection::UTILITY_CLASSES,
    collection::EVENTS,
    collection::PROCESS_INITIALIZERS,
    collection::DATABASE_MIGRATIONS,
    collection::AUTH_PROVIDERS,
];

/// What an action says when it could not be done : it is written into the log of the report, the request succeeds.
type Done<T> = Result<T, String>;

/// What a finished action leaves.
enum Applied {
    /// The answer as a whole : the report was saved by the action itself (`SKIP`, `UNSKIP`).
    Answer(Document),
    /// What the action did, in words : the account is scanned again.
    Message(String),
}

/// `errorMessage` : what was thrown, as one text.
fn said(thrown: Thrown) -> String {
    match thrown {
        Thrown::Exception(exception) => exception.message,
        Thrown::Errors(errors) => messages_of(errors.iter()),
        Thrown::NotDone(what) => format!("This request needs what this server does not do yet : {what}."),
    }
}

/// The messages of a list of errors, joined as `errorMessage` joins them.
fn messages_of<'a>(errors: impl Iterator<Item = &'a Document>) -> String {
    errors
        .map(|error| {
            error
                .get("message")
                .filter(|message| is_truthy(message))
                .map_or_else(|| "[object Object]".to_owned(), to_text)
        })
        .collect::<Vec<_>>()
        .join(" ; ")
}

/// A text of the parameters of an action, trimmed : empty when it is not given.
fn text_of(params: &Document, name: &str) -> String {
    params.get(name).filter(|value| is_truthy(value)).map(to_text).unwrap_or_default().trim().to_owned()
}

/// The texts of a list of the parameters.
fn texts_of(params: &Document, name: &str) -> Vec<String> {
    params.get_array(name).map(|items| items.iter().map(to_text).collect()).unwrap_or_default()
}

/// A text of the parameters as it is, blanks and all : code.
fn raw_text(params: &Document, name: &str) -> String {
    params.get_str(name).unwrap_or_default().to_owned()
}

/// A place in a text the parameters name : a number which is no less than zero.
fn offset_of(params: &Document, name: &str) -> Option<usize> {
    match params.get(name)? {
        Bson::Int32(number) => usize::try_from(*number).ok(),
        Bson::Int64(number) => usize::try_from(*number).ok(),
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a whole number no less than zero")]
        Bson::Double(number) if number.fract() == 0.0 && *number >= 0.0 => Some(*number as usize),
        _ => None,
    }
}

/// The family of a language code is written in (`codeLanguage`, TypeScript for none), or why API Maker does not run it.
fn family_named(language: &str) -> Done<Family> {
    Family::of_language(Some(language)).ok_or_else(|| format!("Code written in \"{language}\" is not supported."))
}

/// The model of the documents of hooks of a level of the report (`hookLevel`).
fn hook_model(level: &str) -> Model {
    match level {
        "INSTANCE" => Model::InstanceHooks,
        "DATABASE" => Model::DatabaseHooks,
        "COLLECTION" => Model::CollectionHooks,
        _ => Model::InstanceApiHooks,
    }
}

/// What is sent to the route of a model to save code changed in one of its documents : a document of hooks, its list
/// of hooks (as the page of the hooks sends it) ; any other document whole, as the panel saves it.
fn body_for(model: Model, place: &Place, changed: Document) -> Document {
    let of_hooks = matches!(
        model,
        Model::InstanceHooks
            | Model::DatabaseHooks
            | Model::CollectionHooks
            | Model::InstanceApiHooks
            | Model::SystemApiHooks
    );
    match &place.list {
        Some(list) if of_hooks && place.version_name.is_none() => {
            doc! { list: changed.get(list).cloned().unwrap_or_else(|| Bson::Array(Vec::new())) }
        }
        _ => changed,
    }
}

/// One document of a model of the account, read from the database as the panel reads it : ids as their texts.
async fn found(app: &App, model: Model, filter: Document) -> Done<Option<Document>> {
    Ok(generic::find_one(app, model, &filter, None).await.map_err(said)?.map(lean_document))
}

/// A route of a model run for the action (`modelPut`, `modelPost`) : the data it answers, or what it refused.
async fn model_call(
    app: &Arc<App>,
    model: Model,
    operation: Operation,
    id: Option<String>,
    body: Document,
) -> Done<Bson> {
    let mut call = Call::new(model, operation);
    call.id = id;
    call.body = Bson::Document(body);
    let answer = generic::run(app, &mut call).await;
    if answer.get("success").is_some_and(is_truthy) {
        return Ok(answer.get("data").cloned().unwrap_or(Bson::Null));
    }
    match answer.get_array("errors") {
        Ok(errors) if !errors.is_empty() => Err(messages_of(errors.iter().filter_map(Bson::as_document))),
        _ => Err("The change was refused.".to_owned()),
    }
}

/// What a request of the page names : the report, the finding, the action and its parameters.
struct Requested {
    user_id: bson::oid::ObjectId,
    report: Document,
    findings: Vec<Document>,
    finding: Document,
    /// The option of the finding the request names.
    option: Option<Document>,
    /// The parameters of the option, with the ones of the request over them.
    params: Document,
    kind: String,
}

/// The finding and the action a request names, read from the report of the account.
async fn requested(app: &Arc<App>, user: &Arc<Document>, body: &Document) -> Outcome<Requested> {
    let finding_key = body.get("findingKey").filter(|key| is_truthy(key)).map(to_text);
    let kind = body.get("kind").filter(|kind| is_truthy(kind)).map(to_text);
    let is_of_a_database = kind.as_deref() == Some("SET_DATABASE_PURPOSE");
    let (finding_key, Some(kind)) = (finding_key.or_else(|| is_of_a_database.then(String::new)), kind) else {
        return Err(Thrown::exception("Please provide the finding and the action to apply."));
    };
    let Some(finding_key) = finding_key else {
        return Err(Thrown::exception("Please provide the finding and the action to apply."));
    };
    let user_id = user.get_object_id("_id").map_err(|_| Thrown::exception("The account has no id."))?;
    let Some(report) = scan::get_report(app, user_id).await? else {
        return Err(Thrown::exception("Run a scan first."));
    };
    // What a database is for is said of the database : there is no finding about it.
    if let (true, Ok(params)) = (is_of_a_database && finding_key.is_empty(), body.get_document("params")) {
        let database = text_of(params, "databaseName");
        let target = doc! { "instanceName": text_of(params, "instanceName"), "databaseName": &database };
        let finding = doc! { "key": format!("DATABASE|{database}"), "title": format!("What \"{database}\" is for"), "target": target };
        return Ok(Requested {
            user_id,
            report,
            findings: Vec::new(),
            finding,
            option: None,
            params: params.clone(),
            kind,
        });
    }
    let findings: Vec<Document> = report
        .get_array("findings")
        .map(|items| items.iter().filter_map(Bson::as_document).cloned().collect())
        .unwrap_or_default();
    let Some(finding) =
        findings.iter().find(|finding| finding.get_str("key").ok() == Some(finding_key.as_str())).cloned()
    else {
        return Err(Thrown::exception(format!(
            "Finding \"{finding_key}\" is not in the report. Run a scan and try again."
        )));
    };
    let given = body.get_document("params").ok();
    let option = finding.get_array("actions").ok().and_then(|actions| option_of(actions, &kind, given));
    let mut params = option.as_ref().and_then(|option| option.get_document("params").ok()).cloned().unwrap_or_default();
    if let Some(given) = given {
        params.extend(given.clone());
    }
    Ok(Requested { user_id, report, findings, finding, option, params, kind })
}

/// The action of a finding a request names : the one of its kind. Several actions of one kind differ by their params
/// (a broad flag of a group : "Freeze to an explicit allow-list" and "Turn the flag off", both `NARROW_GROUP`, `mode`
/// freeze or off) : the one whose params the request agrees with, so that the record of the action and the note of
/// the fixed finding name what was done. The first of the kind when none agrees.
fn option_of(actions: &[Bson], kind: &str, given: Option<&Document>) -> Option<Document> {
    let of_kind: Vec<&Document> = actions
        .iter()
        .filter_map(Bson::as_document)
        .filter(|action| action.get_str("kind").ok() == Some(kind))
        .collect();
    let agrees = |action: &Document| {
        given.is_some_and(|given| {
            action
                .get_document("params")
                .is_ok_and(|params| params.iter().all(|(key, value)| given.get(key).is_none_or(|asked| asked == value)))
        })
    };
    of_kind.iter().find(|action| agrees(action)).or_else(|| of_kind.first()).map(|action| (*action).clone())
}

/// What an action of the page would change in the code, nothing saved (`preview`) : the code before and after for the
/// dialog of the action, and what the report reads in the code after. What the action would refuse is the answer
/// too (`refused`), as is an action which finds nothing to change (`unchanged`).
///
/// # Errors
///
/// As [`apply`] ; an action which changes no code.
pub(super) async fn preview(app: &Arc<App>, user: &Arc<Document>, body: &Document) -> Outcome<Document> {
    let asked = requested(app, user, body).await?;
    if !CODE_ACTIONS.contains(&asked.kind.as_str()) {
        return Err(Thrown::exception(format!("\"{}\" changes no code : there is nothing to preview.", asked.kind)));
    }
    let action = Action {
        app,
        user,
        user_id: asked.user_id,
        report: &asked.report,
        finding: &asked.finding,
        params: &asked.params,
        option: asked.option.as_ref(),
    };
    Ok(match action.plan(&asked.kind).await {
        Ok(Planned::Change(plan)) => plan.preview(),
        Ok(Planned::Already(message)) => doc! { "unchanged": true, "message": message },
        Err(refused) => doc! { "refused": refused },
    })
}

/// Applies an action of the page to a finding of the report of an account (`apply`).
///
/// # Errors
///
/// A request which names no finding or no action, an account without a report, a finding the report does not have,
/// and what MongoDB throws. What the action itself refuses is no error : it is the record of the answer.
pub(super) async fn apply(
    app: &Arc<App>,
    user: &Arc<Document>,
    requested_by: &str,
    body: &Document,
) -> Outcome<Document> {
    let Requested { user_id, report, findings, finding, option, params, kind } = requested(app, user, body).await?;
    let now = bson::DateTime::now();
    let mut record = doc! {
        "at": now,
        "by": requested_by,
        "findingKey": shown(&finding, "key"),
        "findingTitle": shown(&finding, "title"),
        "kind": &kind,
        "params": params_for_log(&params),
        "success": true,
        "message": "",
    };

    let action =
        Action { app, user, user_id, report: &report, finding: &finding, params: &params, option: option.as_ref() };
    let applied = match kind.as_str() {
        "SKIP" => action.skip(findings, &mut record).await,
        "UNSKIP" => action.unskip(findings, &mut record).await,
        _ => action.done_everywhere(&kind, body.get_document("params").ok()).await.map(Applied::Message),
    };
    let message = match applied {
        Ok(Applied::Answer(answer)) => return Ok(answer),
        Ok(Applied::Message(message)) => message,
        Err(refused) => {
            // What was refused is kept with the report (`appendRecord`).
            record.insert("success", false);
            record.insert("message", refused);
            let failed = append_record(app, &report, &record).await?;
            return Ok(doc! { "report": failed, "record": record });
        }
    };
    record.insert("message", &message);

    let label = option
        .as_ref()
        .and_then(|option| option.get("label"))
        .filter(|label| is_truthy(label))
        .map_or_else(|| kind.clone(), to_text);
    let fixed_notes = doc! { shown(&finding, "key"): format!("Fixed by \"{label}\" : {message}") };
    let rescanned = if matches!(body.get("rescan"), Some(Bson::Boolean(false))) {
        append_record(app, &report, &record).await?
    } else {
        // The action may have changed the user itself (the switches of security) : the scan reads it again.
        let users = app.meta.database().collection::<Document>(collection::USERS);
        let fresh =
            users.find_one(doc! { "_id": user_id }).await.map_err(|error| Thrown::exception(error.to_string()))?;
        let fresh = fresh.map_or_else(|| Arc::clone(user), Arc::new);
        let settings = report.get_document("settings").ok();
        scan::scan(app, &fresh, requested_by, settings, vec![Bson::Document(record.clone())], &fixed_notes)
            .await?
            .report
    };
    Ok(doc! { "report": rescanned, "record": record })
}

fn shown(document: &Document, name: &str) -> String {
    document.get(name).map_or_else(|| "undefined".to_owned(), to_text)
}

/// A record written into the log of the report as it is (`appendRecord`).
async fn append_record(app: &Arc<App>, report: &Document, record: &Document) -> Outcome<Document> {
    let changes =
        doc! { "actionLog": log_with(report, record), "user": report.get("user").cloned().unwrap_or(Bson::Null) };
    scan::save_report(app, Some(report), changes).await
}

/// The log of the report with a record put first, as long as it may be.
fn log_with(report: &Document, record: &Document) -> Vec<Bson> {
    let mut log = vec![Bson::Document(record.clone())];
    log.extend(report.get_array("actionLog").cloned().unwrap_or_default());
    log.truncate(super::ACTION_LOG_LIMIT);
    log
}

/// The parameters as the log keeps them (`paramsForLog`) : the code of a hook only by its length.
fn params_for_log(params: &Document) -> Document {
    let mut out = params.clone();
    if let Some(code) = params.get("hookCode").filter(|code| is_truthy(code)) {
        out.insert("hookCode", format!("({} characters)", to_text(code).encode_utf16().count()));
    }
    out
}

/// The grants of a group as lists which can be changed : every list of [`GRANT_FIELDS`] is there.
fn grants_of(group: &Document) -> Document {
    let mut grants = group.get_document("queryParams").cloned().unwrap_or_default();
    for field in GRANT_FIELDS {
        let list = grants.get_array(field).cloned().unwrap_or_default();
        grants.insert(field, list);
    }
    grants
}

/// Adds a grant to a list of the grants unless it is there : whether it was added.
fn grant(grants: &mut Document, field: &str, value: &str) -> bool {
    let Some(Bson::Array(list)) = grants.get_mut(field) else { return false };
    if list.iter().any(|granted| granted.as_str() == Some(value)) {
        return false;
    }
    list.push(Bson::String(value.to_owned()));
    true
}

/// What an action which changes code is about to do.
enum Planned {
    /// Nothing to change : what the action says.
    Already(String),
    /// A change of code.
    Change(Box<Plan>),
}

/// A change of code before it is saved : the code before and after (the page shows them in the dialog of the action),
/// and the save which makes it, through the route of the model.
struct Plan {
    /// The language of the code.
    family: Family,
    /// What the code is, in words : `Hook "Row scope - orders"`.
    what: String,
    before: String,
    after: String,
    model: Model,
    /// The document changed, `None` for one the save creates.
    id: Option<String>,
    body: Document,
    /// Where the code is read back once saved, to be sure the route kept the change.
    read_back: Option<Place>,
    /// What the report reads in the code after, for a hook which scopes rows : a hook which does not parse is not
    /// saved.
    analysis: Option<hook_analyzer::Analysis>,
    /// What the action says once the code is saved.
    done: String,
}

impl Plan {
    /// The change as the dialog of the action shows it.
    fn preview(&self) -> Document {
        let mut out = doc! {
            "what": &self.what,
            "codeLanguage": self.family.language().0,
            "editor": self.family.language().1,
            "languageLabel": self.family.label(),
            "before": &self.before,
            "after": &self.after,
        };
        if let Some(line) = place::first_changed_line(&self.before, &self.after) {
            out.insert("line", i64::try_from(line).unwrap_or(i64::MAX));
        }
        if let Some(analysis) = &self.analysis {
            out.insert("verdict", analysis.verdict());
            out.insert("covered", analysis.covered_families());
            out.insert("guardsInternalCalls", analysis.guards_internal_calls);
            if let Some(error) = &analysis.parse_error {
                out.insert("parseError", error);
            }
        }
        out
    }

    /// Saves the change through the route of the model, and reads the code back.
    async fn save(self, app: &Arc<App>, account: &str) -> Done<String> {
        if let Some(error) = self.analysis.as_ref().and_then(|analysis| analysis.parse_error.as_ref()) {
            return Err(format!("The hook code does not parse : {error}"));
        }
        let operation = if self.id.is_some() { Operation::Change } else { Operation::Create };
        model_call(app, self.model, operation, self.id.clone(), self.body).await?;
        if let (Some(id), Some(place)) = (&self.id, &self.read_back) {
            let stored = found(app, self.model, doc! { "_id": id, "user": account }).await?;
            if stored.as_ref().and_then(|stored| place::code_at(stored, place)).as_deref() != Some(self.after.as_str())
            {
                return Err(format!(
                    "{} was saved, but its route did not keep the change of the code : open it in the panel to check it.",
                    self.what
                ));
            }
        }
        Ok(self.done)
    }
}

/// A hook the parameters of an action name, as its document holds it.
struct HookAt {
    model: Model,
    /// `INSTANCE`, `DATABASE`, `COLLECTION` or `API`.
    level: String,
    /// The document of hooks, as the panel reads it.
    stored: Document,
    place: Place,
    hook: Document,
}

impl HookAt {
    fn name(&self) -> String {
        shown(&self.hook, "name")
    }

    fn code(&self) -> String {
        place::code_at(&self.stored, &self.place).unwrap_or_default()
    }

    fn language(&self) -> String {
        place::language_at(&self.stored, &self.place)
    }

    /// The change of the code of the hook to `after` (and of its language to `family` when it was another one).
    fn plan(self, family: Family, after: String, analysis: Option<hook_analyzer::Analysis>, done: String) -> Plan {
        let mut changed = self.stored.clone();
        place::set_code_at(&mut changed, &self.place, &after);
        if Family::of_language(Some(&self.language())) != Some(family) {
            place::set_field_at(&mut changed, &self.place, "codeLanguage", family.language().0);
        }
        Plan {
            family,
            what: format!("Hook \"{}\"", self.name()),
            before: self.code(),
            after,
            model: self.model,
            id: Some(shown(&self.stored, "_id")),
            body: body_for(self.model, &self.place, changed),
            read_back: Some(self.place),
            analysis,
            done,
        }
    }
}

/// What the report reads in a hook, said after what an action did : nothing when it scopes rows.
fn verdict_note(analysis: &hook_analyzer::Analysis) -> &'static str {
    match analysis.verdict() {
        "SCOPES" => "",
        "PARTIAL" => " ; note : the code reads as scoping only part of the APIs",
        _ => " ; note : the code reads as not scoping rows",
    }
}

/// Code which holds a secret : the document it is in and where, the places of the secret in it, and what a person knows
/// it as.
struct Holder {
    model: Model,
    id: String,
    place: Place,
    stored: Document,
    spans: Vec<(usize, usize)>,
    what: String,
}

/// One action on one finding.
struct Action<'a> {
    app: &'a Arc<App>,
    user: &'a Arc<Document>,
    user_id: bson::oid::ObjectId,
    report: &'a Document,
    finding: &'a Document,
    /// The parameters of the option of the finding, with the ones of the request over them.
    params: &'a Document,
    /// The option of the finding the request names.
    option: Option<&'a Document>,
}

impl Action<'_> {
    /// The id of the account, as the bodies of the routes carry it.
    fn account(&self) -> String {
        self.user_id.to_hex()
    }

    /// An action of a finding made, in words.
    async fn done(&self, kind: &str) -> Done<String> {
        match kind {
            "ACTIVATE_HOOK" => self.activate_hook().await,
            "SET_HOOK_GROUPS" => self.set_hook_groups().await,
            "REQUIRE_PERSON_TOKEN" => self.require_person_token().await,
            "NARROW_GROUP" => self.narrow_group().await,
            "REVOKE_GRANT" => self.revoke_grant().await,
            "SET_COLUMN_RULES" => self.set_column_rules().await,
            "DELETE_GROUP" => self.delete_group().await,
            "MOVE_SECRET" => self.move_secret().await,
            "OPEN_PAGE" => Err("Opening a page is done by the admin panel, there is nothing to apply.".to_owned()),
            code if CODE_ACTIONS.contains(&code) => self.change_code(code).await,
            other => Err(format!("Unknown action \"{other}\".")),
        }
    }

    /// An action made for the table of the finding, and for the same table of the other databases the finding is about
    /// (`also` : [`super::combine`]), each with its own parameters and what the person chose (`given`).
    async fn done_everywhere(&self, kind: &str, given: Option<&Document>) -> Done<String> {
        let mut said = self.done(kind).await?;
        let also = self
            .option
            .and_then(|option| option.get_array("also").ok())
            .into_iter()
            .flatten()
            .filter_map(Bson::as_document);
        let own = self.option.and_then(|option| option.get_document("params").ok()).cloned().unwrap_or_default();
        for other in also {
            let mut finding = self.finding.clone();
            finding.insert("target", other.get_document("target").cloned().unwrap_or_default());
            let mut params = other.get_document("params").cloned().unwrap_or_default();
            let chosen = given.into_iter().flatten().filter(|(name, value)| own.get(*name) != Some(*value));
            params.extend(chosen.map(|(name, value)| (name.clone(), value.clone())));
            let there = Action {
                app: self.app,
                user: self.user,
                user_id: self.user_id,
                report: self.report,
                finding: &finding,
                params: &params,
                option: self.option,
            };
            let database =
                finding.get_document("target").map(|target| text_of(target, "databaseName")).unwrap_or_default();
            match there.done(kind).await {
                Ok(more) => said.push_str(&format!(" In \"{database}\" : {more}")),
                Err(refused) => return Err(format!("{said} In \"{database}\" it was refused : {refused}")),
            }
        }
        Ok(said)
    }

    /// The instance, database and collection the finding is about.
    fn target(&self) -> Done<(String, String, String)> {
        let target = self.finding.get_document("target").cloned().unwrap_or_default();
        let (instance, database, collection) =
            (text_of(&target, "instanceName"), text_of(&target, "databaseName"), text_of(&target, "collectionName"));
        if instance.is_empty() || database.is_empty() || collection.is_empty() {
            return Err("The finding names no collection.".to_owned());
        }
        Ok((instance, database, collection))
    }

    /// The report saved with what an action changed of it, and the record of the action first in its log.
    async fn save_with_record(&self, changes: Document, record: &Document) -> Done<Document> {
        let mut changes = changes;
        changes.insert("actionLog", log_with(self.report, record));
        changes.insert("user", self.user_id);
        scan::save_report(self.app, Some(self.report), changes).await.map_err(said)
    }

    /// `SKIP` : the finding is accepted as it is, with the reason.
    async fn skip(&self, findings: Vec<Document>, record: &mut Document) -> Done<Applied> {
        let reason = text_of(self.params, "reason");
        if reason.is_empty() {
            return Err(
                "Please give the reason this finding is acceptable. It is kept with the report, in git too.".to_owned()
            );
        }
        let key = shown(self.finding, "key");
        let (at, by) =
            (record.get("at").cloned().unwrap_or(Bson::Null), record.get("by").cloned().unwrap_or(Bson::Null));
        let mut skipped = self.report.get_document("skipped").cloned().unwrap_or_default();
        // A finding of several databases is accepted for each of them.
        for of in std::iter::once(key.clone()).chain(texts_of(self.finding, "alsoKeys")) {
            skipped.insert(
                of.clone(),
                doc! {
                    "key": of,
                    "type": self.finding.get("type").cloned().unwrap_or(Bson::Undefined),
                    "title": self.finding.get("title").cloned().unwrap_or(Bson::Undefined),
                    "target": self.finding.get("target").cloned().unwrap_or(Bson::Undefined),
                    "reason": &reason,
                    "at": at.clone(),
                    "by": by.clone(),
                },
            );
        }
        let findings: Vec<Document> = findings
            .into_iter()
            .map(|mut each| {
                if each.get_str("key").ok() == Some(key.as_str()) {
                    each.insert("status", "SKIPPED");
                    each.insert("statusAt", at.clone());
                    each.insert("statusBy", by.clone());
                    each.insert("statusNote", &reason);
                }
                each
            })
            .collect();
        record.insert("message", format!("Skipped : {reason}"));
        self.decided(findings, skipped, record).await
    }

    /// `UNSKIP` : the finding is open again.
    async fn unskip(&self, findings: Vec<Document>, record: &mut Document) -> Done<Applied> {
        let key = shown(self.finding, "key");
        let mut skipped = self.report.get_document("skipped").cloned().unwrap_or_default();
        skipped.remove(&key);
        let findings: Vec<Document> = findings
            .into_iter()
            .map(|mut each| {
                if each.get_str("key").ok() == Some(key.as_str()) {
                    each.insert("status", "OPEN");
                    for name in ["statusAt", "statusBy", "statusNote"] {
                        each.insert(name, Bson::Undefined);
                    }
                }
                each
            })
            .collect();
        record.insert("message", "The finding is open again.");
        self.decided(findings, skipped, record).await
    }

    /// The report saved with the findings as a decision of the page left them.
    async fn decided(&self, findings: Vec<Document>, skipped: Document, record: &Document) -> Done<Applied> {
        let mut summary = report::summary(&findings);
        // How far the work is stays with it, as a scan tells it.
        let history = self.report.get_array("history").map(Vec::as_slice).unwrap_or_default();
        if let Some(progress) = super::causes::progress(history, &summary) {
            summary.insert("progress", progress);
        }
        let changes = doc! {
            "findings": findings.iter().cloned().map(Bson::Document).collect::<Vec<_>>(),
            "skipped": skipped,
            "summary": summary,
        };
        let saved = self.save_with_record(changes, record).await?;
        Ok(Applied::Answer(doc! { "report": saved, "record": record.clone() }))
    }

    /// What an action which changes code would change ([`CODE_ACTIONS`]).
    async fn plan(&self, kind: &str) -> Done<Planned> {
        match kind {
            "SET_ROW_ACCESS" | "MARK_WRITABLE_COLUMNS" | "SET_SERVER_WRITES" | "SET_DATABASE_PURPOSE" => {
                self.plan_settings(kind).await
            }
            "SET_PUBLIC_ACCESS" => self.plan_public_access().await,
            "ADD_ROW_SCOPE_HOOK" => self.plan_row_scope_hook().await,
            "REPLACE_HOOK_CODE" => self.plan_replace_hook_code().await,
            "ADD_INTERNAL_GUARD" => self.plan_internal_guard().await,
            "REQUIRE_TOKEN_ACCESS" => self.plan_token_access().await,
            "APPLY_CODE_FIX" => self.plan_code_fix().await,
            "ADD_TOKEN_FIELD" => self.plan_token_field().await,
            other => Err(format!("\"{other}\" changes no code.")),
        }
    }

    /// An action which changes code, made : what it planned, saved.
    async fn change_code(&self, kind: &str) -> Done<String> {
        match self.plan(kind).await? {
            Planned::Already(message) => Ok(message),
            Planned::Change(plan) => plan.save(self.app, &self.account()).await,
        }
    }

    /// The code of a row scoping hook the parameters ask for : the one the person wrote in the dialog, else the one of
    /// the report, made for the collection of the finding in `family` ([`fix_templates::row_scope_code_of_action`]).
    fn row_scope_code(&self, level: &str, family: Family) -> Done<String> {
        let code = text_of(self.params, "hookCode");
        if !code.is_empty() {
            return Ok(code);
        }
        let (instance, database, collection) = self.target()?;
        fix_templates::row_scope_code_of_action(self.params, (&instance, &database, &collection), level, family, None)
    }

    /// `ADD_ROW_SCOPE_HOOK` : a hook before the APIs of the collection (or of its database) which narrows every
    /// request to the rows of the person, written in the language of the hooks which run there (`codeLanguage`,
    /// `codeRuntime`).
    async fn plan_row_scope_hook(&self) -> Done<Planned> {
        let (instance, database, collection) = self.target()?;
        let level = Some(text_of(self.params, "level"))
            .filter(|level| !level.is_empty())
            .unwrap_or_else(|| "COLLECTION".to_owned());
        if level != "COLLECTION" && level != "DATABASE" {
            return Err("A row scoping hook is added at collection or database level.".to_owned());
        }
        let of_collection = level == "COLLECTION";
        let family = family_named(&text_of(self.params, "codeLanguage"))?;
        let language = family.language().0;
        let code = self.row_scope_code(&level, family)?;
        let analysis = hook_analyzer::analyze_in(&code, Some(language)).await;

        let model = if of_collection { Model::CollectionHooks } else { Model::DatabaseHooks };
        let mut filter =
            doc! { "user": self.account(), "instanceName": &instance, "databaseName": &database, "active": true };
        if of_collection {
            filter.insert("collectionName", &collection);
        }
        let stored = found(self.app, model, filter).await?;
        let hooks_before: Vec<Bson> =
            stored.as_ref().and_then(|stored| stored.get_array("preHooks").ok()).cloned().unwrap_or_default();
        let taken: Vec<String> =
            hooks_before.iter().filter_map(Bson::as_document).map(|hook| shown(hook, "name")).collect();
        let wanted = [
            text_of(self.params, "hookName"),
            self.option
                .and_then(|option| option.get_document("params").ok())
                .map(|params| text_of(params, "hookName"))
                .unwrap_or_default(),
        ]
        .into_iter()
        .find(|name| !name.is_empty())
        .unwrap_or_else(|| fix_templates::default_row_scope_hook_name(&collection).trim().to_owned());
        let name = fix_templates::free_name(&wanted, &taken);

        let id = bson::oid::ObjectId::new().to_hex();
        let mut hook = doc! {
            "_id": &id,
            "name": &name,
            "hookCode": &code,
            "isActive": true,
            "runOnNativeProcess": false,
            "hookType": "pre-hooks",
            "codeLanguage": language,
        };
        // The runtime of the hooks which run there : another one would be refused at the save.
        let runtime = text_of(self.params, "codeRuntime");
        if !runtime.is_empty() {
            hook.insert("codeRuntime", runtime);
        }
        let groups = texts_of(self.params, "groupNames");
        if !groups.is_empty() {
            hook.insert("groupNames", groups);
        }
        let (document, body, read_back) = match stored {
            Some(stored) => {
                let mut hooks = hooks_before;
                hooks.push(Bson::Document(hook));
                (Some(shown(&stored, "_id")), doc! { "preHooks": hooks }, Some(Place::hook("preHooks", &id)))
            }
            None => {
                let mut body = doc! {
                    "instanceName": &instance,
                    "databaseName": &database,
                    "preHooks": [hook],
                    "postHooks": [],
                    "user": self.account(),
                    "active": true,
                };
                if of_collection {
                    body.insert("collectionName", &collection);
                }
                (None, body, None)
            }
        };
        let place = if of_collection {
            format!("collection \"{collection}\"")
        } else {
            format!("database \"{database}\" (for \"{collection}\")")
        };
        let written = if family == Family::JavaScript { String::new() } else { format!(" (in {})", family.label()) };
        let done = format!("Pre-hook \"{name}\"{written} added on {place}{}.", verdict_note(&analysis));
        Ok(Planned::Change(Box::new(Plan {
            family,
            what: format!("Pre-hook \"{name}\" of {place}"),
            before: String::new(),
            after: code,
            model,
            id: document,
            body,
            read_back,
            analysis: Some(analysis),
            done,
        })))
    }

    /// The hook the parameters name (`hookLevel`, `hookDocId`, `hookId`), before or after the APIs.
    async fn hook_at(&self) -> Done<HookAt> {
        let (level, document, hook) =
            (text_of(self.params, "hookLevel"), text_of(self.params, "hookDocId"), text_of(self.params, "hookId"));
        if level.is_empty() || document.is_empty() || hook.is_empty() {
            return Err("The hook is not named.".to_owned());
        }
        let model = hook_model(&level);
        let Some(stored) = found(self.app, model, doc! { "_id": &document, "user": self.account() }).await? else {
            return Err("The hook document was not found. It may have been deleted since the scan.".to_owned());
        };
        for list in ["preHooks", "postHooks"] {
            let place = Place::hook(list, &hook);
            let held = stored
                .get_array(list)
                .ok()
                .and_then(|hooks| hooks.iter().filter_map(Bson::as_document).find(|each| shown(each, "_id") == hook))
                .cloned();
            if let Some(held) = held {
                return Ok(HookAt { model, level, stored, place, hook: held });
            }
        }
        Err("The hook was not found in its document. It may have been deleted since the scan.".to_owned())
    }

    /// `REPLACE_HOOK_CODE` : the code of a hook of the collection (or of one of its APIs) rewritten as the row scoping
    /// hook of the report, in the language of the hook. It keeps its name, its groups and its place.
    async fn plan_replace_hook_code(&self) -> Done<Planned> {
        let at = self.hook_at().await?;
        if !matches!(at.level.as_str(), "COLLECTION" | "API") {
            return Err("Only a hook of a collection or of one of its APIs is rewritten : a hook of a database or of an instance runs for other tables too.".to_owned());
        }
        let language = Some(text_of(self.params, "codeLanguage"))
            .filter(|language| !language.is_empty())
            .unwrap_or_else(|| at.language());
        let family = family_named(&language)?;
        let code = self.row_scope_code("COLLECTION", family)?;
        let name = at.name();
        if at.code().trim() == code.trim() {
            return Ok(Planned::Already(format!("Hook \"{name}\" is the row scoping hook of the report already.")));
        }
        let analysis = hook_analyzer::analyze_in(&code, Some(family.language().0)).await;
        let done = format!(
            "Hook \"{name}\" rewritten in {} as the row scoping hook{}.",
            family.label(),
            verdict_note(&analysis)
        );
        Ok(Planned::Change(Box::new(at.plan(family, code, Some(analysis), done))))
    }

    /// `ADD_INTERNAL_GUARD` : the guard of the internal calls at the top of `main` of a hook, in its language : custom
    /// APIs, schedulers and events which call `g.sys.db` run unscoped, the callers of the APIs stay scoped. Nothing
    /// else of the code changes.
    async fn plan_internal_guard(&self) -> Done<Planned> {
        let at = self.hook_at().await?;
        let name = at.name();
        let language = at.language();
        let family = family_named(&language)?;
        let before = at.code();
        if hook_analyzer::analyze_in(&before, Some(&language)).await.guards_internal_calls {
            return Ok(Planned::Already(format!("Hook \"{name}\" lets the internal calls through already.")));
        }
        let Some(after) = patch::add_internal_guard(&before, family) else {
            return Err(format!(
                "Hook \"{name}\" has no main function to put the guard in : add \"{}\" at the top of its main by hand.",
                fix_templates::internal_guard(family).join(" ")
            ));
        };
        let analysis = hook_analyzer::analyze_in(&after, Some(&language)).await;
        let done =
            format!("Hook \"{name}\" lets the internal calls through : the guard is the first lines of its main.");
        Ok(Planned::Change(Box::new(at.plan(family, after, Some(analysis), done))))
    }

    /// `SET_HOOK_GROUPS` : the groups a hook runs for (`groupNames`) ; none, and it runs for every caller.
    async fn set_hook_groups(&self) -> Done<String> {
        let at = self.hook_at().await?;
        let mut groups: Vec<String> = Vec::new();
        for group in texts_of(self.params, "groupNames").into_iter().map(|name| name.trim().to_owned()) {
            if !group.is_empty() && !groups.contains(&group) {
                groups.push(group);
            }
        }
        if !groups.is_empty() {
            let select = Bson::Document(doc! { "name": 1 });
            let known = generic::find(
                self.app,
                Model::Groups,
                &doc! { "user": self.account() },
                Some(&select),
                None,
                None,
                None,
            )
            .await
            .map_err(said)?;
            let known: crate::FastSet<String> = known.iter().map(|group| shown(group, "name")).collect();
            let unknown: Vec<&str> = groups.iter().filter(|name| !known.contains(*name)).map(String::as_str).collect();
            if !unknown.is_empty() {
                return Err(format!("Unknown group(s) : {}.", unknown.join(", ")));
            }
        }
        let name = at.name();
        let mut changed = at.stored.clone();
        place::set_field_at(&mut changed, &at.place, "groupNames", groups.clone());
        model_call(
            self.app,
            at.model,
            Operation::Change,
            Some(shown(&at.stored, "_id")),
            body_for(at.model, &at.place, changed),
        )
        .await?;
        Ok(if groups.is_empty() {
            format!("Hook \"{name}\" runs for every caller.")
        } else {
            format!(
                "Hook \"{name}\" runs for the groups {}.",
                groups.iter().map(|group| format!("\"{group}\"")).collect::<Vec<_>>().join(", ")
            )
        })
    }

    /// `REQUIRE_TOKEN_ACCESS` : `apiAccessType` turned from `IS_PUBLIC` to `TOKEN_ACCESS` in the code of the settings of
    /// a table, of the Basic Info of a custom API, or of the settings of a system API : every caller needs a token
    /// again.
    async fn plan_token_access(&self) -> Done<Planned> {
        let (model, id, field) = match (
            text_of(self.params, "settingsId"),
            text_of(self.params, "customApiId"),
            text_of(self.params, "systemApiSettingsId"),
        ) {
            (id, _, _) if !id.is_empty() => (Model::InstanceApiSettings, id, "instanceApiSettingCode"),
            (_, id, _) if !id.is_empty() => (Model::CustomApis, id, "functionBasicInfo"),
            (_, _, id) if !id.is_empty() => (Model::SystemApiSettings, id, "sysApiSettingCode"),
            _ => return Err("Neither the settings nor the custom API to change are named.".to_owned()),
        };
        let of_api = model == Model::CustomApis;
        let Some(stored) = found(self.app, model, doc! { "_id": &id, "user": self.account() }).await? else {
            return Err(if of_api {
                "The custom API was not found. It may have been deleted since the scan."
            } else {
                "The settings were not found. They may have been deleted since the scan."
            }
            .to_owned());
        };
        let what = match model {
            Model::CustomApis => format!("Custom API \"{}\"", shown(&stored, "name")),
            // The settings of a system API are named by the API.
            Model::SystemApiSettings => {
                let api_id = shown(&stored, "apiId");
                let name = crate::system::SystemApi::of_id(&api_id).map_or(api_id.clone(), |api| api.name().to_owned());
                format!("Settings of the system API \"{name}\"")
            }
            _ => format!("Settings \"{}\"", shown(&stored, "name")),
        };
        if stored.get_str("apiAccessType").ok() != Some("IS_PUBLIC") {
            return Ok(Planned::Already(format!("{what} {} a token already.", if of_api { "needs" } else { "need" })));
        }
        let place = Place::field(field);
        let before = place::code_at(&stored, &place).unwrap_or_default();
        let Some(after) = patch::token_access(&before) else {
            return Err(format!(
                "The code of {what} does not say IS_PUBLIC where the report can change it : set apiAccessType to TOKEN_ACCESS in it by hand."
            ));
        };
        // Custom APIs are saved whole, as the panel saves them ; settings by their code, which makes the rest.
        let body = if of_api {
            let mut row = stored;
            row.insert(field, &after);
            row
        } else {
            doc! { field: &after }
        };
        let done =
            format!("{what} {} a token now : apiAccessType is TOKEN_ACCESS.", if of_api { "needs" } else { "need" });
        Ok(Planned::Change(Box::new(Plan {
            family: Family::JavaScript,
            what,
            before,
            after,
            model,
            id: Some(id),
            body,
            read_back: Some(place),
            analysis: None,
            done,
        })))
    }

    /// `APPLY_CODE_FIX` : the change of code a rule of the code scan made for an issue, written where the code is kept
    /// (and into the version in use of an item with versions), when the code is still the one the scan read.
    async fn plan_code_fix(&self) -> Done<Planned> {
        let collection = text_of(self.params, "codeCollection");
        let model =
            CODE_COLLECTIONS.contains(&collection.as_str()).then(|| Model::of_collection(&collection)).flatten();
        let id = text_of(self.params, "codeDocId");
        let place = self.params.get_document("codePlace").ok().and_then(Place::of);
        let (Some(model), Some(place)) = (model, place.filter(|_| !id.is_empty())) else {
            return Err("The code to change is not named.".to_owned());
        };
        let (Some(start), Some(end)) = (offset_of(self.params, "start"), offset_of(self.params, "end")) else {
            return Err("The change names no place in the code.".to_owned());
        };
        let Some(stored) = found(self.app, model, doc! { "_id": &id, "user": self.account() }).await? else {
            return Err("The code was not found. It may have been deleted since the scan.".to_owned());
        };
        let moved = "The code is not where the scan found it any more. Run a scan and try again.";
        let Some(before) = place::code_at(&stored, &place) else { return Err(moved.to_owned()) };
        if place::version_code_at(&stored, &place).is_some_and(|version| version != before) {
            return Err("The code saved and the code of its version in use differ : open it in the panel, save it once, and run a scan.".to_owned());
        }
        if !place::still_fits(
            &before,
            &text_of(self.params, "codeHash"),
            start,
            end,
            &raw_text(self.params, "original"),
        ) {
            return Err("The code changed since the scan. Run a scan and try again.".to_owned());
        }
        let Some(after) = place::replaced(&before, start, end, &raw_text(self.params, "replacement")) else {
            return Err(moved.to_owned());
        };
        let family = family_named(&place::language_at(&stored, &place))?;
        if lexer::lex(&before, family).error.is_none()
            && let Some(error) = lexer::lex(&after, family).error
        {
            return Err(format!("The change would leave code which does not read : {error}."));
        }
        let mut changed = stored.clone();
        if !place::set_code_at(&mut changed, &place, &after) {
            return Err(moved.to_owned());
        }
        let target = self.finding.get_document("target").cloned().unwrap_or_default();
        // (The change may be one of a utility class which the code of the finding calls.)
        let is_of_the_finding = text_of(&target, "codeDocId") == id;
        let kind = if is_of_the_finding { text_of(&target, "codeKind") } else { "UTILITY_CLASS".to_owned() };
        let name = Some(text_of(&target, "codeName")).filter(|name| is_of_the_finding && !name.is_empty());
        let what = format!("{} \"{}\"", rules::code_kind_label(&kind), name.unwrap_or_else(|| shown(&stored, "name")));
        let label = self
            .option
            .map(|option| text_of(option, "label"))
            .filter(|label| !label.is_empty())
            .unwrap_or_else(|| "the fix".to_owned());
        let line = place::first_changed_line(&before, &after).unwrap_or(1);
        Ok(Planned::Change(Box::new(Plan {
            family,
            done: format!("{what}, line {line} : {label}."),
            what,
            before,
            after,
            model,
            id: Some(id),
            body: body_for(model, &place, changed),
            read_back: Some(place),
            analysis: None,
        })))
    }

    /// `ACTIVATE_HOOK` : a hook which scopes rows and was switched off is on again.
    async fn activate_hook(&self) -> Done<String> {
        let (level, document, hook) =
            (text_of(self.params, "hookLevel"), text_of(self.params, "hookDocId"), text_of(self.params, "hookId"));
        if level.is_empty() || document.is_empty() || hook.is_empty() {
            return Err("The hook to activate is not named.".to_owned());
        }
        let model = hook_model(&level);
        let Some(stored) = found(self.app, model, doc! { "_id": &document, "user": self.account() }).await? else {
            return Err("The hook document was not found. It may have been deleted since the scan.".to_owned());
        };
        let mut hooks = stored.get_array("preHooks").cloned().unwrap_or_default();
        let Some(found) = hooks.iter_mut().filter_map(Bson::as_document_mut).find(|each| shown(each, "_id") == hook)
        else {
            return Err("The hook was not found in its document. It may have been deleted since the scan.".to_owned());
        };
        found.insert("isActive", true);
        let name = shown(found, "name");
        model_call(self.app, model, Operation::Change, Some(shown(&stored, "_id")), doc! { "preHooks": hooks }).await?;
        Ok(format!("Pre-hook \"{name}\" is active."))
    }

    /// `REQUIRE_PERSON_TOKEN` : the settings of the collection name the auth providers, so every API of it asks for
    /// the token of a person.
    async fn require_person_token(&self) -> Done<String> {
        let (instance, database, collection) = self.target()?;
        let providers: Vec<String> = texts_of(self.params, "providerNames")
            .into_iter()
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty())
            .collect();
        if providers.is_empty() {
            return Err("Please choose at least one auth provider.".to_owned());
        }
        let select = Bson::Document(doc! { "name": 1 });
        let known = generic::find(
            self.app,
            Model::TokenGenerators,
            &doc! { "user": self.account(), "active": true },
            Some(&select),
            None,
            None,
            None,
        )
        .await
        .map_err(said)?;
        let known: crate::FastSet<String> = known.iter().map(|provider| shown(provider, "name")).collect();
        let unknown: Vec<&str> = providers.iter().filter(|name| !known.contains(*name)).map(String::as_str).collect();
        if !unknown.is_empty() {
            return Err(format!("Unknown auth provider(s) : {}.", unknown.join(", ")));
        }

        let place = (instance.as_str(), database.as_str());
        let (existing, name) = self.settings_at(place, &collection).await?;
        // A collection without settings goes by the ones of its database : its own settings say the same.
        let of_database = match &existing {
            Some(_) => None,
            None => self.settings_at(place, crate::consts::text::DATABASE_SETTINGS).await?.0,
        };
        let now = existing.as_ref().or(of_database.as_ref());
        let flag = |name: &str| now.is_some_and(|now| now.get(name).is_some_and(is_truthy));
        // Settings which keep everybody out (`NO_ACCESS`) go on doing so : requiring a person never opens a collection.
        // Any other access becomes TOKEN_ACCESS, the only one which asks for the token of a person (a public collection
        // asks for no token at all).
        let was = now.and_then(|now| now.get_str("apiAccessType").ok()).unwrap_or_default();
        let access = if was == "NO_ACCESS" { "NO_ACCESS" } else { "TOKEN_ACCESS" };
        // The settings which are there keep everything else they say (whose the rows are, their comments).
        let given = existing.as_ref().map(|existing| raw_text(existing, "instanceApiSettingCode"));
        let patched = given.filter(|code| !code.trim().is_empty()).and_then(|code| {
            let changes = [("apiAccessType", Bson::from(access)), ("authProviders", Bson::from(providers.clone()))];
            fix_templates::table_settings_code(&name, Some(&code), None, &changes)
        });
        let code = patched.unwrap_or_else(|| {
            fix_templates::collection_settings_code(
                &name,
                &providers,
                flag("enableCaching"),
                flag("acceptOnlyEncryptedData"),
                access,
            )
        });
        let listed = providers.join(", ");
        if let Some(existing) = &existing {
            model_call(
                self.app,
                Model::InstanceApiSettings,
                Operation::Change,
                Some(shown(existing, "_id")),
                doc! { "instanceApiSettingCode": code },
            )
            .await?;
            let then = match was {
                "IS_PUBLIC" => " : the collection is not public any more, every caller needs a token",
                "NO_ACCESS" => " ; the collection stays closed (NO_ACCESS)",
                _ => "",
            };
            return Ok(format!("Collection settings \"{name}\" now require the token of {listed}{then}."));
        }
        let body = doc! {
            "name": &name,
            "instanceName": &instance,
            "databaseName": &database,
            "collectionName": &collection,
            "apiId": crate::consts::text::COLLECTION_SETTINGS,
            "instanceApiSettingCode": code,
            "user": self.account(),
            "active": true,
        };
        model_call(self.app, Model::InstanceApiSettings, Operation::Create, None, body).await?;
        Ok(format!(
            "Collection settings \"{name}\" created : the token of {listed} is required on every API of \"{collection}\"."
        ))
    }

    /// The settings of a table, or of a database (`DATABASE_SETTINGS`), and their name : the one they have, or a free one.
    async fn settings_at(&self, (instance, database): (&str, &str), of: &str) -> Done<(Option<Document>, String)> {
        use crate::consts::text::{COLLECTION_SETTINGS, DATABASE_SETTINGS};
        let of_database = of == DATABASE_SETTINGS;
        let filter = doc! {
            "user": self.account(), "instanceName": instance, "databaseName": database, "collectionName": of,
            "apiId": if of_database { DATABASE_SETTINGS } else { COLLECTION_SETTINGS },
        };
        let existing = found(self.app, Model::InstanceApiSettings, filter).await?;
        if let Some(name) = existing.as_ref().map(|existing| text_of(existing, "name")).filter(|name| !name.is_empty())
        {
            return Ok((existing, name));
        }
        let wanted = fix_templates::settings_name_of(if of_database { database } else { of });
        let mut name = wanted.clone();
        let mut counter = 2;
        let named = |name: &str| doc! { "user": self.account(), "name": name };
        while found(self.app, Model::InstanceApiSettings, named(&name)).await?.is_some() {
            name = format!("{wanted} {counter}");
            counter += 1;
        }
        Ok((existing, name))
    }

    /// `SET_ROW_ACCESS`, `MARK_WRITABLE_COLUMNS`, `SET_SERVER_WRITES`, `SET_DATABASE_PURPOSE` : what the settings of the table
    /// (or of its database) say, written into the ones which are there, else into new ones.
    async fn plan_settings(&self, kind: &str) -> Done<Planned> {
        use crate::consts::text::{COLLECTION_SETTINGS, DATABASE_SETTINGS};
        let target = self.finding.get_document("target").cloned().unwrap_or_default();
        let (instance, database) = (text_of(&target, "instanceName"), text_of(&target, "databaseName"));
        let of_database = kind == "SET_DATABASE_PURPOSE";
        let of = if of_database { DATABASE_SETTINGS.to_owned() } else { self.target()?.2 };
        if instance.is_empty() || database.is_empty() {
            return Err("The finding names no database.".to_owned());
        }
        let place = (instance.as_str(), database.as_str());
        let (existing, name) = self.settings_at(place, &of).await?;
        let changes = fix_templates::settings_of_action(kind, self.params, existing.as_ref())?;
        let parent = match &existing {
            None if !of_database => self.settings_at(place, DATABASE_SETTINGS).await?.0,
            _ => None,
        };
        let before = existing.as_ref().map(|existing| raw_text(existing, "instanceApiSettingCode")).unwrap_or_default();
        let given = Some(before.as_str());
        let what = format!(
            "Settings \"{name}\" of {}",
            if of_database { format!("the database \"{database}\"") } else { format!("the collection \"{of}\"") }
        );
        let Some(after) = fix_templates::table_settings_code(&name, given, parent.as_ref(), &changes) else {
            return Err(format!(
                "The code of \"{name}\" exports no object the report can write into : add {} by hand.",
                fix_templates::said_settings(given, &changes)
            ));
        };
        if after == before {
            return Ok(Planned::Already(format!("{what} say it already.")));
        }
        let done = match kind {
            "SET_ROW_ACCESS" if changes.len() > 1 => {
                format!("{what} limit persons to their own rows, through every API.")
            }
            "SET_ROW_ACCESS" => format!("{what} say that everybody may read its rows."),
            "MARK_WRITABLE_COLUMNS" => {
                format!("{what} say that persons may write {}.", texts_of(self.params, "columns").join(", "))
            }
            "SET_SERVER_WRITES" => {
                let columns =
                    self.params.get_document("values").map(|values| values.keys().cloned().collect::<Vec<_>>());
                format!("{what} say that the server writes {}.", columns.unwrap_or_default().join(", "))
            }
            _ => format!("{what} say what it is for : {}.", text_of(self.params, "databasePurpose")),
        };
        let (id, body) = match &existing {
            Some(existing) => (Some(shown(existing, "_id")), doc! { "instanceApiSettingCode": &after }),
            None => {
                let body = doc! {
                    "name": &name,
                    "instanceName": &instance,
                    "databaseName": &database,
                    "collectionName": &of,
                    "apiId": if of_database { DATABASE_SETTINGS } else { COLLECTION_SETTINGS },
                    "instanceApiSettingCode": &after,
                    "user": self.account(),
                    "active": true,
                };
                (None, body)
            }
        };
        Ok(Planned::Change(Box::new(Plan {
            family: Family::JavaScript,
            what,
            before,
            after,
            model: Model::InstanceApiSettings,
            read_back: id.is_some().then(|| Place::field("instanceApiSettingCode")),
            id,
            body,
            analysis: None,
            done,
        })))
    }

    /// `SET_PUBLIC_ACCESS` : who calls a public custom API, written into its Basic Info.
    async fn plan_public_access(&self) -> Done<Planned> {
        let id = text_of(self.params, "customApiId");
        if id.is_empty() {
            return Err("The custom API is not named.".to_owned());
        }
        let Some(stored) = found(self.app, Model::CustomApis, doc! { "_id": &id, "user": self.account() }).await?
        else {
            return Err("The custom API was not found. It may have been deleted since the scan.".to_owned());
        };
        let changes = fix_templates::settings_of_action("SET_PUBLIC_ACCESS", self.params, Some(&stored))?;
        let place = Place::field("functionBasicInfo");
        let before = place::code_at(&stored, &place).unwrap_or_default();
        let what = format!("Custom API \"{}\"", shown(&stored, "name"));
        let Some(after) =
            fix_templates::table_settings_code("", Some(&before), None, &changes).filter(|_| !before.trim().is_empty())
        else {
            return Err(format!(
                "The Basic Info of {what} exports no object the report can write into : add {} by hand.",
                fix_templates::said_settings(Some(&before), &changes)
            ));
        };
        if after == before {
            return Ok(Planned::Already(format!("{what} says it already.")));
        }
        let done = format!("{what} says who calls it (check: '{}').", text_of(self.params, "check"));
        // Saved whole, as the panel saves it.
        let mut body = stored;
        body.insert("functionBasicInfo", &after);
        Ok(Planned::Change(Box::new(Plan {
            family: Family::JavaScript,
            what,
            before,
            after,
            model: Model::CustomApis,
            id: Some(id),
            body,
            read_back: Some(place),
            analysis: None,
            done,
        })))
    }

    /// `ADD_TOKEN_FIELD` : a column of the table of the persons goes into the `select` of a DB token provider, by a
    /// change of its code. The provider is saved through its route, which runs the code again and keeps the new
    /// `select`.
    async fn plan_token_field(&self) -> Done<Planned> {
        let field = text_of(self.params, "tokenField");
        if !patch::is_token_field(&field) {
            return Err("Please name the column to carry in the token.".to_owned());
        }
        let mut filter = doc! { "user": self.account() };
        match (text_of(self.params, "providerId"), text_of(self.params, "providerName")) {
            (id, _) if !id.is_empty() => filter.insert("_id", id),
            (_, name) if !name.is_empty() => filter.insert("name", name),
            _ => return Err("The auth provider is not named.".to_owned()),
        };
        let Some(provider) = found(self.app, Model::TokenGenerators, filter).await? else {
            return Err("The auth provider was not found. It may have been deleted since the scan.".to_owned());
        };
        let name = shown(&provider, "name");
        if provider.get_str("generatorType").ok() != Some("DB_TOKEN_GENERATOR") {
            return Err(format!(
                "\"{name}\" is not a DB token generator ; its token fields come from the identity provider."
            ));
        }
        if patch::selects(provider.get("select"), &field) {
            return Ok(Planned::Already(format!("The token of \"{name}\" already carries \"{field}\".")));
        }
        let code = provider.get_str("dbTokenGeneratorCode").unwrap_or_default().to_owned();
        let Some(patched) = patch::with_token_field(&code, &field) else {
            return Err(format!(
                "The code of \"{name}\" has no object to add a \"select\" to. Add \"select: {{ {field}: 1 }}\" by hand."
            ));
        };
        // The provider is saved whole, as the panel saves it : its route compiles every function of it again, and
        // one it was not sent would be compiled as empty.
        let mut body = provider.clone();
        body.insert("dbTokenGeneratorCode", &patched);
        Ok(Planned::Change(Box::new(Plan {
            family: Family::JavaScript,
            what: format!("Auth provider \"{name}\""),
            before: code,
            after: patched,
            model: Model::TokenGenerators,
            id: Some(shown(&provider, "_id")),
            body,
            read_back: Some(Place::field("dbTokenGeneratorCode")),
            analysis: None,
            done: format!(
                "\"{field}\" is now carried in the token of \"{name}\". Persons have to log in again to get a token with it."
            ),
        })))
    }

    /// A group of the account by the id the parameters name.
    async fn group(&self) -> Done<Document> {
        let id = text_of(self.params, "groupId");
        if id.is_empty() {
            return Err("The group is not named.".to_owned());
        }
        found(self.app, Model::Groups, doc! { "_id": id, "user": self.account() })
            .await?
            .ok_or_else(|| "The group was not found. It may have been deleted since the scan.".to_owned())
    }

    /// `NARROW_GROUP` : a broad flag of a group goes off. Asked to freeze, what the group reaches through the flag
    /// today stays, as explicit grants. `without` : APIs the group does not keep, whatever granted them.
    async fn narrow_group(&self) -> Done<String> {
        let flag = text_of(self.params, "flag");
        if !BROAD_FLAGS.contains(&flag.as_str()) {
            return Err(format!(
                "Unknown group flag \"{}\".",
                self.params.get("flag").map_or_else(|| "undefined".to_owned(), to_text)
            ));
        }
        let group = self.group().await?;
        let name = shown(&group, "name");
        let mut flags = group.get_document("apisRegex").cloned().unwrap_or_default();
        if !flags.get(&flag).is_some_and(is_truthy) {
            return Ok(format!("Group \"{name}\" already has {flag} off."));
        }
        let mut grants = grants_of(&group);
        let without = texts_of(self.params, "without");
        if let Ok(granted) = grants.get_array_mut("supportedApiNames") {
            granted.retain(|api| !api.as_str().is_some_and(|api| rules::grants_one_of(api, &without)));
        }
        let freezes = self.params.get_str("mode").ok() == Some("freeze") && rules::is_freezable(&flag);
        let mut added = 0_usize;
        if freezes {
            // What the group reaches today through the flag, as explicit grants.
            let settings = self
                .report
                .get_document("settings")
                .ok()
                .cloned()
                .unwrap_or_else(|| doc! { "includeLiveCatalog": true });
            let mut warnings = Vec::new();
            let read = scan::snapshot(self.app, self.user, &settings, &mut warnings).await.map_err(said)?;
            for (field, value) in rules::freeze_grants(&rules::Snapshot::of(&read), &shown(&group, "_id"), &without) {
                added += usize::from(grant(&mut grants, field, &value));
            }
            for below in rules::flags_below(&flag) {
                flags.insert(*below, false);
            }
        }
        flags.insert(flag.clone(), false);
        change_group(self.app, &group, doc! { "apisRegex": flags, "queryParams": grants }).await?;
        let but = if without.is_empty() { String::new() } else { format!(", without {}", without.join(", ")) };
        Ok(if freezes {
            format!("{flag} is off on group \"{name}\" ; {added} explicit grant(s) keep what it reached today{but}.")
        } else {
            format!("{flag} is off on group \"{name}\"{but}.")
        })
    }

    /// `REVOKE_GRANT` : explicit grants are taken away from a group.
    async fn revoke_grant(&self) -> Done<String> {
        let field = text_of(self.params, "grantField");
        if !GRANT_FIELDS.contains(&field.as_str()) {
            return Err(format!(
                "Unknown grant field \"{}\".",
                self.params.get("grantField").map_or_else(|| "undefined".to_owned(), to_text)
            ));
        }
        let values = texts_of(self.params, "grantValues");
        if values.is_empty() {
            return Err("Nothing to revoke.".to_owned());
        }
        let group = self.group().await?;
        let name = shown(&group, "name");
        let mut grants = group.get_document("queryParams").cloned().unwrap_or_default();
        let granted = grants.get_array(&field).cloned().unwrap_or_default();
        let revoked: crate::FastSet<&str> = values.iter().map(String::as_str).collect();
        let kept: Vec<Bson> =
            granted.iter().filter(|each| !each.as_str().is_some_and(|each| revoked.contains(each))).cloned().collect();
        let removed = granted.len() - kept.len();
        let listed = values.join(", ");
        if removed == 0 {
            return Ok(format!("Group \"{name}\" did not grant {listed} anymore."));
        }
        grants.insert(field, kept);
        change_group(self.app, &group, doc! { "queryParams": grants }).await?;
        Ok(format!("{removed} grant(s) revoked from group \"{name}\" : {listed}."))
    }

    /// `SET_COLUMN_RULES` : the users of a group read the columns of a table and do not write them (`allowWrite`). A group
    /// without rules for the table gets one for each of its columns, as what it does not list is closed.
    async fn set_column_rules(&self) -> Done<String> {
        let (instance, database, collection) = self.target()?;
        let columns = texts_of(self.params, "columns");
        if columns.is_empty() {
            return Err("Please choose the columns which are only read.".to_owned());
        }
        let group = self.group().await?;
        let name = shown(&group, "name");
        let of_table = doc! {
            "user": self.account(), "instanceName": &instance, "databaseName": &database, "collectionName": &collection,
        };
        let Some(schema) = found(self.app, Model::Schemas, of_table).await? else {
            return Err(format!(
                "\"{collection}\" has no schema : the rules of the columns count for the APIs which follow one."
            ));
        };
        let paths = crate::instance::column_paths(&schema);
        let mut fields = group.get_document("fields").cloned().unwrap_or_default();
        let of_schema = [&instance, &database, &collection]
            .into_iter()
            .try_fold(&fields, |fields, name| fields.get_document(name).ok());
        let rules = fix_templates::column_rules(of_schema, &paths, &columns);
        let table = document_at(document_at(&mut fields, &instance), &database);
        table.insert(collection.clone(), rules.clone());
        // The panel shows the columns a group lists by their ids.
        let mut grants = grants_of(&group);
        for path in rules.keys() {
            grant(&mut grants, "fields", &format!("{instance}:{database}:{collection}:{path}"));
        }
        // The writes which ask for no rules of columns go from the group : of this table only.
        let table = format!("{instance}:{database}:{collection}:");
        let revokes: Vec<String> =
            texts_of(self.params, "revokes").into_iter().filter(|value| value.starts_with(&table)).collect();
        if let Ok(apis) = grants.get_array_mut("supportedApiNames") {
            apis.retain(|api| !api.as_str().is_some_and(|api| revokes.iter().any(|value| value == api)));
        }
        let mut flags = group.get_document("apisRegex").cloned().unwrap_or_default();
        flags.insert("allFields", false);
        change_group(self.app, &group, doc! { "fields": fields, "apisRegex": flags, "queryParams": grants }).await?;
        let taken = if revokes.is_empty() {
            String::new()
        } else {
            format!(", and lost {} APIs which follow no schema", revokes.len())
        };
        Ok(format!("Group \"{name}\" only reads {} of \"{collection}\"{taken}.", columns.join(", ")))
    }

    /// `MOVE_SECRET` : a secret which is written in the code is kept once in the default secret of the account, and every
    /// place reads it from there. Where the code can not ask for it (a constant outside `main`), it is said.
    async fn move_secret(&self) -> Done<String> {
        let places: Vec<Document> =
            self.params.get_array("places").into_iter().flatten().filter_map(Bson::as_document).cloned().collect();
        if places.is_empty() {
            return Err("The places which hold the secret are not named.".to_owned());
        }
        let wanted = text_of(self.params, "secretKey");
        let Some((parent, name)) = wanted.rsplit_once('.').filter(|(parent, name)| {
            let is_word = |word: &str| {
                word.starts_with(char::is_alphabetic)
                    && word.chars().all(|letter| letter.is_alphanumeric() || letter == '_')
            };
            is_word(name) && parent.split('.').all(is_word)
        }) else {
            return Err("Please name the key the secret is kept under, like common.apiToken.".to_owned());
        };
        let changed = "The code changed since the scan. Run a scan and try again.";
        // Every place is read before anything is written : the same value everywhere, where the scan found it.
        let mut value: Option<String> = None;
        let mut holders: Vec<Holder> = Vec::new();
        for at in &places {
            let collection = text_of(at, "codeCollection");
            let model =
                CODE_COLLECTIONS.contains(&collection.as_str()).then(|| Model::of_collection(&collection)).flatten();
            let (Some(model), Some(place)) = (model, at.get_document("codePlace").ok().and_then(Place::of)) else {
                return Err("The code which holds the secret is not named.".to_owned());
            };
            let (id, Some(start), Some(end)) = (text_of(at, "codeDocId"), offset_of(at, "start"), offset_of(at, "end"))
            else {
                return Err("The place of the secret is not named.".to_owned());
            };
            let Some(stored) = found(self.app, model, doc! { "_id": &id, "user": self.account() }).await? else {
                return Err(
                    "Code which held the secret was deleted since the scan. Run a scan and try again.".to_owned()
                );
            };
            let code = place::code_at(&stored, &place).unwrap_or_default();
            if am_crypto::hash::sha1_hex(code.as_bytes()) != text_of(at, "codeHash") {
                return Err(changed.to_owned());
            }
            let family = family_named(&place::language_at(&stored, &place))?;
            let literal =
                lexer::lex(&code, family).tokens.into_iter().find(|token| token.start == start && token.end == end);
            let Some(literal) = literal.filter(lexer::Token::is_literal) else { return Err(changed.to_owned()) };
            if value.get_or_insert_with(|| literal.value.clone()) != &literal.value {
                return Err("The places do not hold the same secret any more. Run a scan and try again.".to_owned());
            }
            let is_same = |known: &&mut Holder| known.model == model && known.id == id && known.place == place;
            match holders.iter_mut().find(is_same) {
                Some(known) => known.spans.push((start, end)),
                None => {
                    let (spans, what) = (vec![(start, end)], text_of(at, "what"));
                    holders.push(Holder { model, id, place, stored, spans, what });
                }
            }
        }
        let value = value.unwrap_or_default();
        let key = self.keep_secret(&parent.split('.').collect::<Vec<_>>(), name, &value).await?;

        let (mut moved, mut left): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
        for Holder { model, id, place, stored, mut spans, what } in holders {
            let before = place::code_at(&stored, &place).unwrap_or_default();
            let family = family_named(&place::language_at(&stored, &place))?;
            // From the end : a change moves only what comes after it.
            spans.sort_unstable_by(|a, b| b.cmp(a));
            let mut after = before.clone();
            let mut is_whole = true;
            for (start, end) in spans {
                match place::replaced(&after, start, end, &fix_templates::secret_lookup(family, &key)) {
                    Some(changed) if patch::can_ask_there(&before, family, start) => after = changed,
                    _ => is_whole = false,
                }
            }
            if after != before {
                let mut document = stored.clone();
                if !place::set_code_at(&mut document, &place, &after) {
                    return Err(changed.to_owned());
                }
                model_call(self.app, model, Operation::Change, Some(id), body_for(model, &place, document))
                    .await
                    .map_err(|refused| {
                        format!("The secret is kept as {key}, and {what} could not be changed : {refused}")
                    })?;
            }
            (if is_whole { &mut moved } else { &mut left }).push(what);
        }
        let mut said = format!("The secret is kept as {key} in the default secret");
        if !moved.is_empty() {
            said.push_str(&format!(
                ", and {} read{} it from there",
                moved.join(", "),
                if moved.len() == 1 { "s" } else { "" }
            ));
        }
        said.push('.');
        if !left.is_empty() {
            said.push_str(&format!(
                " Change {} by hand : the code has to ask for it inside main ({}).",
                left.join(", "),
                fix_templates::secret_lookup(Family::JavaScript, &key)
            ));
        }
        said.push_str(" Now change the secret itself : the old value has been in the code.");
        Ok(said)
    }

    /// Keeps a value in the default secret of the account, below `parent`, under `name` or the next free name after it. Gives
    /// its path. A key which has the value already is the one.
    async fn keep_secret(&self, parent: &[&str], name: &str, value: &str) -> Done<String> {
        let filter = doc! { "user": self.account(), "isDefault": true, "active": true };
        let Some(secret) = found(self.app, Model::Secrets, filter).await? else {
            return Err("The account has no default secret : make one on the Secrets page first.".to_owned());
        };
        let key = &self.app.settings.am.pass_db_encrypt_decrypt;
        let read = |field: &str| am_crypto::fixed_iv::decrypt(&text_of(&secret, field), key).unwrap_or_default();
        let keys = am_value::json5::parse(&read("keys")).unwrap_or(Bson::Null);
        let code = read("keysCode");
        for counter in 1..100 {
            let name = if counter == 1 { name.to_owned() } else { format!("{name}{counter}") };
            let path = format!("{}.{name}", parent.join("."));
            match am_value::js::value::get_path(&keys, &path) {
                Some(Bson::String(known)) if known == value => return Ok(path),
                Some(known) if !matches!(known, Bson::Undefined) => continue,
                _ => {}
            }
            let Some(changed) = patch::with_key(&code, parent, &name, &patch::literal(&Bson::from(value), 0)) else {
                continue;
            };
            let body = doc! {
                "user": self.account(),
                "keysCode": crate::local_run::for_transfer(self.app, &changed).map_err(said)?,
            };
            model_call(self.app, Model::Secrets, Operation::Change, Some(shown(&secret, "_id")), body).await?;
            return Ok(path);
        }
        Err(format!(
            "The code of the default secret has no object \"{}\" the report can write into : add the key on the Secrets page.",
            parent.join(".")
        ))
    }

    /// `DELETE_GROUP` : a group nobody has goes. Whoever got it since the scan keeps it : nothing is deleted then.
    async fn delete_group(&self) -> Done<String> {
        let group = self.group().await?;
        let name = shown(&group, "name");
        let all = doc! { "user": self.account() };
        let read = |model| generic::find(self.app, model, &all, None, None, None, None);
        let api_users = read(Model::ApiUsers).await.map_err(said)?;
        let is_active = |user: &&Document| !matches!(user.get("active"), Some(Bson::Boolean(false)));
        let users: Vec<String> = api_users
            .iter()
            .filter(is_active)
            .filter(|user| texts_of(user, "groupNames").contains(&name))
            .map(|user| shown(user, "username"))
            .collect();
        if !users.is_empty() {
            return Err(format!(
                "The API user {} is in the group \"{name}\" now : it was not deleted.",
                users.join(", ")
            ));
        }
        let providers = read(Model::TokenGenerators).await.map_err(said)?;
        let am = crate::request::Common::of_account(Arc::clone(self.user));
        let mut warnings = Vec::new();
        let asked = (providers.as_slice(), std::slice::from_ref(&group), api_users.as_slice());
        match scan::groups_of_persons(self.app, &am, asked, true, &mut warnings).await {
            Some(of_persons) if of_persons.contains(&name) => {
                return Err(format!("A person has the group \"{name}\" now : it was not deleted."));
            }
            Some(_) => {}
            None => {
                return Err(format!(
                    "Whether a person has the group could not be read, it was not deleted. {}",
                    warnings.join(" ")
                )
                .trim_end()
                .to_owned());
            }
        }
        model_call(self.app, Model::Groups, Operation::Remove, Some(shown(&group, "_id")), Document::new()).await?;
        Ok(format!("Group \"{name}\" is deleted : nobody had it."))
    }
}

/// The document below a name, made when there is none.
fn document_at<'d>(document: &'d mut Document, name: &str) -> &'d mut Document {
    if !matches!(document.get(name), Some(Bson::Document(_))) {
        document.insert(name, Document::new());
    }
    match document.get_mut(name) {
        Some(Bson::Document(below)) => below,
        _ => unreachable!("a document was put there"),
    }
}

/// Saves a change of a group through its route, the group whole, as the panel saves it. The route fills what a body
/// lacks with empty values (`setEmptyObjectsInGroup` : a group sent without its flags would lose them all), and checks
/// every instance, custom API and event the group grants against the account the body names (`groupSavePreHook` :
/// without its `user`, no name would be found and the change refused).
async fn change_group(app: &Arc<App>, group: &Document, changes: Document) -> Done<Bson> {
    let mut body = group.clone();
    body.extend(changes);
    model_call(app, Model::Groups, Operation::Change, Some(shown(group, "_id")), body).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_code_of_a_hook_is_logged_by_its_length_only() {
        assert_eq!(params_for_log(&doc! { "hookCode": "abc", "a": 1 }), doc! { "hookCode": "(3 characters)", "a": 1 });
        assert_eq!(params_for_log(&doc! { "hookCode": "", "a": 1 }), doc! { "hookCode": "", "a": 1 });
        // The length JavaScript counts : units of UTF-16.
        assert_eq!(params_for_log(&doc! { "hookCode": "😀" }), doc! { "hookCode": "(2 characters)" });
    }

    #[test]
    fn the_action_of_a_request_is_the_one_its_params_agree_with() {
        let narrow = |label: &str, mode: &str| {
            Bson::Document(
                doc! { "kind": "NARROW_GROUP", "label": label, "params": { "groupId": "g", "flag": "allInstances", "mode": mode } },
            )
        };
        let actions = [
            narrow("Freeze to an explicit allow-list", "freeze"),
            narrow("Turn the flag off", "off"),
            Bson::Document(doc! { "kind": "OPEN_PAGE", "label": "Open the group", "params": { "page": "groups" } }),
        ];
        let label = |given: Option<Document>| {
            option_of(&actions, "NARROW_GROUP", given.as_ref())
                .and_then(|option| option.get_str("label").ok().map(str::to_owned))
        };
        // The dialog of the flag says how it is turned off : the record names that one
        assert_eq!(
            label(Some(doc! { "groupId": "g", "flag": "allInstances", "mode": "off" })).as_deref(),
            Some("Turn the flag off")
        );
        assert_eq!(
            label(Some(doc! { "groupId": "g", "flag": "allInstances", "mode": "freeze" })).as_deref(),
            Some("Freeze to an explicit allow-list")
        );
        // No params, or params which say nothing of the mode : the first of the kind, as before
        assert_eq!(label(None).as_deref(), Some("Freeze to an explicit allow-list"));
        assert_eq!(label(Some(doc! {})).as_deref(), Some("Freeze to an explicit allow-list"));
        // Params no action agrees with : still the first of the kind
        assert_eq!(label(Some(doc! { "mode": "other" })).as_deref(), Some("Freeze to an explicit allow-list"));
        assert!(option_of(&actions, "SKIP", None).is_none());
    }

    #[test]
    fn what_was_thrown_is_one_text() {
        assert_eq!(said(Thrown::exception("no")), "no");
        assert_eq!(said(Thrown::Errors(vec![doc! { "message": "a", "code": 400 }, doc! { "message": "b" }])), "a ; b");
        assert_eq!(said(Thrown::Errors(vec![doc! { "code": 400 }])), "[object Object]");
        assert_eq!(said(Thrown::NotDone("x")), "This request needs what this server does not do yet : x.");
    }

    /// A hook of a database scopes the table of a schema : it looks for the name the request ends with, and the
    /// report reads the hook as one which names that table.
    #[test]
    fn a_hook_of_a_database_names_the_table_as_it_compares_it() {
        assert_eq!(fix_templates::table_of_database_hook("public.orders"), "orders");
        assert_eq!(fix_templates::table_of_database_hook("orders"), "orders");
        assert_eq!(fix_templates::table_of_database_hook("sales.order.lines"), "lines");
        for family in Family::ALL {
            let options = doc! {
                "level": "DATABASE", "ownerColumn": "customer_id", "identity": "authAMDB", "identityField": "id",
                "collections": [fix_templates::table_of_database_hook("public.orders")], "codeLanguage": family.language().0,
            };
            let code = fix_templates::row_scope_hook_code(&fix_templates::RowScopeHook::of(&options));
            assert!(!code.contains("public.orders"), "{family:?} : {code}");
            let analysis = hook_analyzer::analyze_in_now(&code, Some(family.language().0));
            assert!(analysis.string_literals.contains(&"orders".to_owned()), "{family:?}");
        }
        let hook = doc! {
            "level": "DATABASE", "docId": "d", "instanceName": "pg", "databaseName": "crm", "hookId": "h", "name": "h",
            "isActive": true, "code": "", "codeLanguage": "typescript",
            "analysis": { "identities": ["authAMDB"], "usesParamsCollection": true, "stringLiterals": ["orders", "id"] },
        };
        let collection = doc! { "instanceName": "pg", "databaseName": "crm", "collectionName": "public.orders" };
        let other = doc! { "instanceName": "pg", "databaseName": "crm", "collectionName": "public.invoices" };
        let snapshot = rules::Snapshot::of(&doc! { "hooks": [hook], "collections": [collection, other] });
        assert!(rules::hook_applies(&snapshot.hooks[0], &snapshot.collections[0], &snapshot));
        assert!(!rules::hook_applies(&snapshot.hooks[0], &snapshot.collections[1], &snapshot));
    }

    #[test]
    fn a_frozen_flag_takes_the_flags_below_it_with_it() {
        assert_eq!(rules::flags_below("allInstances"), ["allDatabases", "allCollections", "allInstanceApis"]);
        assert_eq!(rules::flags_below("allDatabases"), ["allCollections", "allInstanceApis"]);
        assert_eq!(rules::flags_below("allCollections"), ["allInstanceApis"]);
        assert!(rules::flags_below("allInstanceApis").is_empty() && rules::flags_below("allFields").is_empty());
        assert!(
            rules::is_freezable("allInstanceApis")
                && !rules::is_freezable("allFields")
                && !rules::is_freezable("allCustomApis")
        );
        for flag in ["allInstances", "allDatabases", "allCollections", "allInstanceApis"] {
            assert!(BROAD_FLAGS.contains(&flag));
        }
    }

    #[test]
    fn grants_are_lists_a_value_is_in_once() {
        let group = doc! { "queryParams": { "instanceNames": ["mongodb"], "other": 5 } };
        let mut grants = grants_of(&group);
        for field in GRANT_FIELDS {
            assert!(grants.get_array(field).is_ok(), "{field}");
        }
        assert_eq!(grants.get("other"), Some(&Bson::Int32(5)), "what is no grant stays as it is");
        assert!(!grant(&mut grants, "instanceNames", "mongodb"));
        assert!(grant(&mut grants, "instanceNames", "mysql_8"));
        assert!(grant(&mut grants, "collectionNames", "mongodb:inventory:orders"));
        assert!(!grant(&mut grants, "collectionNames", "mongodb:inventory:orders"));
        assert!(!grant(&mut grants, "nothing", "x"));
        assert_eq!(grants.get_array("instanceNames").expect("a list").len(), 2);
        // A group without grants has every list, empty.
        assert!(grants_of(&doc! {}).get_array("supportedApiNames").expect("a list").is_empty());
    }

    #[test]
    fn the_parameters_of_an_action_are_read_as_the_page_sends_them() {
        let params =
            doc! { "reason": "  fine  ", "empty": "", "flag": false, "on": true, "names": ["a", 2], "zero": 0 };
        assert_eq!(text_of(&params, "reason"), "fine");
        assert_eq!(text_of(&params, "empty"), "");
        assert_eq!(text_of(&params, "zero"), "", "what JavaScript takes as false is not given");
        assert_eq!(text_of(&params, "nothing"), "");
        assert_eq!(texts_of(&params, "names"), ["a", "2"]);
        assert!(texts_of(&params, "reason").is_empty());
    }

    #[test]
    fn the_places_and_languages_of_code_are_read_as_the_page_sends_them() {
        let params = doc! { "a": 3, "b": 4_i64, "c": 5.0, "d": -1, "e": 2.5, "f": "7" };
        assert_eq!(
            ["a", "b", "c", "d", "e", "f", "g"].map(|name| offset_of(&params, name)),
            [Some(3), Some(4), Some(5), None, None, None, None]
        );
        assert_eq!(raw_text(&doc! { "replacement": "  True  " }, "replacement"), "  True  ", "code keeps its blanks");
        assert_eq!(family_named("").ok(), Some(Family::JavaScript));
        assert_eq!(family_named("cobol").err().as_deref(), Some("Code written in \"cobol\" is not supported."));
        assert_eq!(hook_model("COLLECTION"), Model::CollectionHooks);
        assert_eq!(hook_model("API"), Model::InstanceApiHooks);
    }

    #[test]
    fn a_document_of_hooks_is_saved_by_its_list_and_any_other_whole() {
        let row = doc! { "_id": "d1", "preHooks": [{ "_id": "h1" }], "postHooks": [], "name": "x" };
        let hook = Place::hook("preHooks", "h1");
        assert_eq!(body_for(Model::CollectionHooks, &hook, row.clone()), doc! { "preHooks": [{ "_id": "h1" }] });
        assert_eq!(
            body_for(Model::SystemApiHooks, &Place::hook("postHooks", "h2"), row.clone()),
            doc! { "postHooks": [] }
        );
        // The hooks of a version of a custom API are in its versions : the custom API is saved whole.
        let of_version = Place { version_name: Some("-1".to_owned()), ..hook };
        assert_eq!(body_for(Model::CustomApis, &of_version, row.clone()), row);
        assert_eq!(body_for(Model::Schedulers, &Place::field("schedulerCode"), row.clone()), row);
        for collection in CODE_COLLECTIONS {
            assert!(Model::of_collection(collection).is_some(), "{collection}");
        }
    }

    /// An action of the tests on a finding made by hand.
    async fn run(
        app: &Arc<App>,
        user: &Arc<Document>,
        finding: &Document,
        kind: &str,
        params: Document,
    ) -> Done<String> {
        let user_id = user.get_object_id("_id").expect("an id");
        let report = doc! {};
        let action = Action { app, user, user_id, report: &report, finding, params: &params, option: None };
        match kind {
            "SET_HOOK_GROUPS" => action.set_hook_groups().await,
            _ => action.change_code(kind).await,
        }
    }

    #[test]
    fn a_change_of_code_is_shown_before_it_is_made() {
        let code = "const main = async (g: T.IAMGlobal) => {};\nmodule.exports = main;\n";
        let analysis = hook_analyzer::analyze_in_now(code, Some("typescript"));
        let plan = Plan {
            family: Family::JavaScript,
            what: "Hook \"x\"".to_owned(),
            before: "a\nb\n".to_owned(),
            after: "a\nc\n".to_owned(),
            model: Model::CollectionHooks,
            id: Some("d1".to_owned()),
            body: doc! {},
            read_back: None,
            analysis: Some(analysis),
            done: String::new(),
        };
        let shown = plan.preview();
        assert_eq!(shown.get_str("codeLanguage").ok(), Some("typescript"));
        assert_eq!(shown.get_str("editor").ok(), Some("typescript"));
        assert_eq!(shown.get_str("languageLabel").ok(), Some("JavaScript / TypeScript"));
        assert_eq!(shown.get_i64("line").ok(), Some(2));
        assert_eq!(shown.get_str("verdict").ok(), Some("NOT_A_ROW_SCOPE"));
        assert_eq!(shown.get_bool("guardsInternalCalls").ok(), Some(false));
        assert!(shown.get("parseError").is_none());
    }

    /// The fixes which change code, made through the routes of the models on an installation of its own
    /// (`AM_TEST_REDIS`) : what the scan of the code finds is fixed where the code is kept, seen first ; a public custom
    /// API needs a token again ; hooks are rewritten, guarded and given groups ; a new hook goes on a table, through the
    /// rows its rows hang on when asked.
    #[tokio::test]
    async fn the_fixes_of_code_are_saved_where_the_code_is() {
        let Some((app, _root)) = crate::testing::installation("security_actions_code").await else { return };
        let person = crate::testing::person(&app, "ADMIN", "owner@shop.io", "secret-1").await;
        let account = person.get_str("_id").expect("an id").to_owned();
        let user_id = bson::oid::ObjectId::parse_str(&account).expect("an id");
        let kept = |name: &str| app.meta.database().collection::<Document>(name);
        let user = Arc::new(
            kept(collection::USERS).find_one(doc! { "_id": user_id }).await.expect("read").expect("the person"),
        );
        let instance = doc! { "user": user_id, "active": true, "name": "mongodb", "type": "MONGO_DB" };
        kept(collection::INSTANCES).insert_one(instance).await.expect("kept");
        kept(collection::GROUPS)
            .insert_one(doc! { "user": user_id, "active": true, "name": "shop_app" })
            .await
            .expect("kept");

        // A public custom API which turns the checks of TLS off.
        let basic_info = "import * as T from 'types';\n\nlet customApi: T.ICustomApiSettingsTypes = {\n    name: 'orders_report',\n    requestMethod: T.ERequestMethod.POST,\n    path: '/orders-report',\n    apiAccessType: T.EAPIAccessType.IS_PUBLIC,\n};\nmodule.exports = customApi;";
        let code = "const https = require('https');\n\nconst main = async (g) => {\n    const agent = new https.Agent({ rejectUnauthorized: false });\n    return agent.options;\n};\nmodule.exports = main;";
        let api = doc! { "name": "orders_report", "functionBasicInfo": basic_info, "functionCode": code, "codeLanguage": "typescript", "user": &account, "active": true };
        model_call(&app, Model::CustomApis, Operation::Create, None, api).await.expect("the custom API is saved");
        let stored_api = || async {
            kept(collection::CUSTOM_APIS)
                .find_one(doc! { "name": "orders_report" })
                .await
                .expect("read")
                .expect("the API")
        };
        let findings = |report: &Document| -> Vec<Document> {
            report
                .get_array("findings")
                .map(|items| items.iter().filter_map(Bson::as_document).cloned().collect())
                .unwrap_or_default()
        };
        // The open finding of a type : a finding the scan finds no more is kept once, as `FIXED`.
        let of_type = |report: &Document, kind: &str| {
            findings(report).into_iter().find(|finding| {
                finding.get_str("type").ok() == Some(kind) && finding.get_str("status").ok() != Some("FIXED")
            })
        };

        let report = scan::scan(&app, &user, "tester", None, Vec::new(), &doc! {}).await.expect("a scan").report;
        let tls = of_type(&report, "CODE_TLS_VERIFY_DISABLED").expect("the checks of TLS are found off");
        assert_eq!(tls.get_str("category").ok(), Some("CODE"));
        let asked = doc! { "findingKey": shown(&tls, "key"), "kind": "APPLY_CODE_FIX" };
        // Seen before it is made, nothing saved.
        let seen = preview(&app, &user, &asked).await.expect("a preview");
        let fixed_code = code.replace("rejectUnauthorized: false", "rejectUnauthorized: true");
        assert_eq!(seen.get_str("codeLanguage").ok(), Some("typescript"));
        assert_eq!(seen.get_str("before").ok(), Some(code));
        assert_eq!(seen.get_str("after").ok(), Some(fixed_code.as_str()));
        assert_eq!(seen.get_i64("line").ok(), Some(4));
        assert_eq!(stored_api().await.get_str("functionCode").ok(), Some(code));
        // Made : in the code of the API and in its version in use ; the scan which follows finds it no more.
        let answer = apply(&app, &user, "tester", &asked).await.expect("applied");
        let record = answer.get_document("record").expect("a record");
        assert_eq!(record.get_bool("success").ok(), Some(true), "{record}");
        let api = stored_api().await;
        assert_eq!(api.get_str("functionCode").ok(), Some(fixed_code.as_str()));
        let versions = api.get_array("versions").expect("versions");
        let in_use = versions
            .iter()
            .filter_map(Bson::as_document)
            .find(|version| version.get_bool("isActive").ok() == Some(true))
            .expect("a version in use");
        assert_eq!(in_use.get_str("apiCodeStr").ok(), api.get_str("functionCode").ok());
        assert_eq!(api.get_str("codeLanguage").ok(), Some("typescript"));
        let report = answer.get_document("report").expect("the report of the scan").clone();
        assert!(of_type(&report, "CODE_TLS_VERIFY_DISABLED").is_none());
        let fixed = findings(&report)
            .into_iter()
            .find(|finding| finding.get_str("key").ok() == tls.get_str("key").ok())
            .expect("kept once");
        assert_eq!(fixed.get_str("status").ok(), Some("FIXED"));
        assert_eq!(
            fixed.get_str("statusNote").ok(),
            Some(
                "Fixed by \"Turn the checks of TLS back on\" : Custom API \"orders_report\", line 4 : Turn the checks of TLS back on."
            )
        );

        // The mistake of a code is in a utility class it calls : the change is the one of the class, and is called so.
        let sender = "class Sender {\n    async post(g: any, url: string) {\n        return g.sys.system.callExternalApi({ url, method: 'POST' });\n    }\n}\nexport = new Sender();";
        let class = doc! { "name": "Sender", "folderPath": "/", "utilityClassCode": sender, "versions": [{ "name": "Original", "version": "-1", "isActive": true, "apiCodeStr": sender }], "codeLanguage": "typescript", "user": &account, "active": true };
        model_call(&app, Model::UtilityClasses, Operation::Create, None, class).await.expect("the class");
        let calls = "import * as Sender from 'Sender';\nasync function main(g: any) {\n    return Sender.post(g, g.req.body.url);\n}\nmodule.exports = main;";
        let basic_info = basic_info.replace("orders_report", "try_hook").replace("/orders-report", "/try-hook");
        let api = doc! { "name": "try_hook", "functionBasicInfo": basic_info.replace("IS_PUBLIC", "TOKEN_ACCESS"), "functionCode": calls, "user": &account, "active": true };
        model_call(&app, Model::CustomApis, Operation::Create, None, api).await.expect("the custom API is saved");
        let scanned = scan::scan(&app, &user, "tester", None, Vec::new(), &doc! {}).await.expect("a scan").report;
        let reached = of_type(&scanned, "CODE_SSRF").expect("the address of the request");
        assert_eq!(reached.get_document("target").and_then(|target| target.get_str("codeName")).ok(), Some("try_hook"));
        let asked = doc! { "findingKey": shown(&reached, "key"), "kind": "APPLY_CODE_FIX" };
        let seen = preview(&app, &user, &asked).await.expect("a preview");
        assert_eq!(seen.get_str("what").ok(), Some("Utility class \"Sender\""));
        let after = sender.replace("({ url,", "({ onlyPublicAddresses: true, url,");
        assert_eq!((seen.get_str("before").ok(), seen.get_str("after").ok()), (Some(sender), Some(after.as_str())));
        let answer = apply(&app, &user, "tester", &asked).await.expect("applied");
        let saved = kept(collection::UTILITY_CLASSES).find_one(doc! { "name": "Sender" }).await.expect("read");
        assert_eq!(saved.expect("the class").get_str("utilityClassCode").ok(), Some(after.as_str()));
        assert!(of_type(answer.get_document("report").expect("the report of the scan"), "CODE_SSRF").is_none());

        // The API needs a token : its Basic Info says so, its code stays the fixed one.
        let public = of_type(&report, "CUSTOM_API_PUBLIC").expect("the API is public");
        let asked = doc! { "findingKey": shown(&public, "key"), "kind": "REQUIRE_TOKEN_ACCESS" };
        let seen = preview(&app, &user, &asked).await.expect("a preview");
        assert_eq!(seen.get_str("codeLanguage").ok(), Some("typescript"), "the Basic Info is TypeScript");
        let answer = apply(&app, &user, "tester", &asked).await.expect("applied");
        assert_eq!(
            answer.get_document("record").ok().and_then(|record| record.get_bool("success").ok()),
            Some(true),
            "{answer}"
        );
        let api = stored_api().await;
        assert_eq!(api.get_str("apiAccessType").ok(), Some("TOKEN_ACCESS"));
        assert!(api.get_str("functionBasicInfo").expect("basic info").contains("T.EAPIAccessType.TOKEN_ACCESS"));
        assert_eq!(api.get_str("functionCode").ok(), Some(fixed_code.as_str()));

        // A fix of code which changed since the scan is refused.
        let stale = doc! {
            "codeCollection": collection::CUSTOM_APIS, "codeDocId": shown(&api, "_id"), "codePlace": { "field": "functionCode", "versioned": true },
            "start": 0, "end": 6, "replacement": "x", "original": "nothing", "codeHash": "0",
        };
        let finding = doc! { "key": "k", "target": { "codeKind": "CUSTOM_API", "codeName": "orders_report" } };
        assert_eq!(
            run(&app, &user, &finding, "APPLY_CODE_FIX", stale).await.err().as_deref(),
            Some("The code changed since the scan. Run a scan and try again.")
        );

        // Hooks on the table "orders" : one which scopes the reads only, one without the guard.
        let partial = "const main = async (g) => {\n    const me = g.req.auth.authAMDB._id;\n    g.req.query.find = { customer_id: me };\n};\nmodule.exports = main;\n";
        let unguarded = fix_templates::row_scope_hook_code(&fix_templates::RowScopeHook {
            level: "COLLECTION".to_owned(),
            owner_column: "customer_id".to_owned(),
            identity: "authAMDB".to_owned(),
            identity_field: "_id".to_owned(),
            deny_unscopable_apis: true,
            stamp_owner_on_writes: true,
            guard_internal_calls: false,
            generated_at: Some(0),
            language: Some(Family::JavaScript),
            ..fix_templates::RowScopeHook::default()
        });
        let (first, second) = (bson::oid::ObjectId::new().to_hex(), bson::oid::ObjectId::new().to_hex());
        let hooks = doc! {
            "instanceName": "mongodb", "databaseName": "shop", "collectionName": "orders", "user": &account, "active": true,
            "preHooks": [
                { "_id": &first, "name": "mine only", "hookCode": partial, "isActive": true, "hookType": "pre-hooks", "codeLanguage": "typescript", "groupNames": ["shop_app"] },
                { "_id": &second, "name": "stamp", "hookCode": &unguarded, "isActive": true, "hookType": "pre-hooks", "codeLanguage": "typescript" },
            ],
            "postHooks": [],
        };
        model_call(&app, Model::CollectionHooks, Operation::Create, None, hooks).await.expect("the hooks are saved");
        let stored_hooks = || async {
            kept(collection::COLLECTION_HOOKS)
                .find_one(doc! { "collectionName": "orders" })
                .await
                .expect("read")
                .expect("the hooks")
        };
        let document = shown(&stored_hooks().await, "_id");
        let hook_of = |stored: &Document, id: &str| -> Document {
            stored
                .get_array("preHooks")
                .expect("hooks")
                .iter()
                .filter_map(Bson::as_document)
                .find(|hook| shown(hook, "_id") == id)
                .cloned()
                .expect("the hook")
        };
        let named = |id: &str| doc! { "hookLevel": "COLLECTION", "hookDocId": &document, "hookId": id };
        let orders = doc! { "key": "k", "target": { "instanceName": "mongodb", "databaseName": "shop", "collectionName": "orders" } };

        // Rewritten as the row scoping hook : its name and its groups stay.
        let mut replace = named(&first);
        replace.extend(doc! { "ownerColumn": "customer_id", "identity": "authAMDB", "identityField": "_id" });
        let said = run(&app, &user, &orders, "REPLACE_HOOK_CODE", replace.clone()).await.expect("rewritten");
        assert_eq!(said, "Hook \"mine only\" rewritten in JavaScript / TypeScript as the row scoping hook.");
        let rewritten = hook_of(&stored_hooks().await, &first);
        let code = rewritten.get_str("hookCode").expect("code");
        let analysis = hook_analyzer::analyze_in_now(code, Some("typescript"));
        assert_eq!((analysis.verdict(), analysis.guards_internal_calls), ("SCOPES", true), "{code}");
        assert_eq!(rewritten.get_str("codeLanguage").ok(), Some("typescript"));
        assert_eq!(rewritten.get_array("groupNames").ok(), Some(&vec![Bson::from("shop_app")]));
        assert_eq!(rewritten.get_str("name").ok(), Some("mine only"));
        assert_eq!(
            run(&app, &user, &orders, "REPLACE_HOOK_CODE", replace).await.as_deref(),
            Ok("Hook \"mine only\" is the row scoping hook of the report already.")
        );

        // The guard of the internal calls, at the top of main : nothing else changes.
        let said = run(&app, &user, &orders, "ADD_INTERNAL_GUARD", named(&second)).await.expect("guarded");
        assert_eq!(said, "Hook \"stamp\" lets the internal calls through : the guard is the first lines of its main.");
        let guarded = hook_of(&stored_hooks().await, &second);
        let code = guarded.get_str("hookCode").expect("code").to_owned();
        assert!(hook_analyzer::analyze_in_now(&code, Some("typescript")).guards_internal_calls, "{code}");
        assert!(code.contains("if (!g.req.isApiRequestFromUser) return;"), "{code}");
        for line in unguarded.trim_end().lines() {
            assert!(code.contains(line), "{line} is kept : {code}");
        }
        assert_eq!(
            run(&app, &user, &orders, "ADD_INTERNAL_GUARD", named(&second)).await.as_deref(),
            Ok("Hook \"stamp\" lets the internal calls through already.")
        );

        // The groups a hook runs for : groups of the account only ; none, and it runs for every caller.
        let groups = |names: Vec<&str>| {
            let mut params = named(&second);
            params.insert("groupNames", names);
            params
        };
        assert_eq!(
            run(&app, &user, &orders, "SET_HOOK_GROUPS", groups(vec!["nobody"])).await.err().as_deref(),
            Some("Unknown group(s) : nobody.")
        );
        assert_eq!(
            run(&app, &user, &orders, "SET_HOOK_GROUPS", groups(vec!["shop_app"])).await.as_deref(),
            Ok("Hook \"stamp\" runs for the groups \"shop_app\".")
        );
        assert_eq!(
            hook_of(&stored_hooks().await, &second).get_array("groupNames").ok(),
            Some(&vec![Bson::from("shop_app")])
        );
        assert_eq!(
            run(&app, &user, &orders, "SET_HOOK_GROUPS", groups(Vec::new())).await.as_deref(),
            Ok("Hook \"stamp\" runs for every caller.")
        );
        assert_eq!(hook_of(&stored_hooks().await, &second).get_array("groupNames").map(Vec::len).ok(), Some(0));
        assert_eq!(
            hook_of(&stored_hooks().await, &second).get_str("hookCode").ok(),
            Some(code.as_str()),
            "the code stays"
        );

        // A new hook on a table which has none.
        let row_scope = doc! { "level": "COLLECTION", "codeLanguage": "typescript", "ownerColumn": "customer_id", "identity": "authAMDB", "identityField": "_id" };
        let invoices = doc! { "key": "k", "target": { "instanceName": "mongodb", "databaseName": "shop", "collectionName": "invoices" } };
        let said = run(&app, &user, &invoices, "ADD_ROW_SCOPE_HOOK", row_scope).await.expect("added");
        assert_eq!(said, "Pre-hook \"Row scope - invoices\" added on collection \"invoices\".");
        let added = kept(collection::COLLECTION_HOOKS)
            .find_one(doc! { "collectionName": "invoices" })
            .await
            .expect("read")
            .expect("the hooks");
        let hook = added.get_array("preHooks").expect("hooks")[0].as_document().expect("a hook").clone();
        assert_eq!(hook.get_str("codeLanguage").ok(), Some("typescript"));
        let code = hook.get_str("hookCode").expect("code");
        assert_eq!(hook_analyzer::analyze_in_now(code, Some("typescript")).verdict(), "SCOPES", "{code}");

        // The items of the invoices hang on the invoices : the hook through them, as the finding of the items offers
        // it. A table of the way not known whole is refused, nothing saved.
        let lines = doc! { "key": "k", "target": { "instanceName": "mongodb", "databaseName": "shop", "collectionName": "invoice_lines" } };
        let step = doc! { "instance": "mongodb", "database": "shop", "collection": "invoices", "by": "customer_id", "key": "_id" };
        let through = doc! {
            "level": "COLLECTION", "codeLanguage": "typescript", "ownerColumn": "invoice_id", "identity": "authAMDB",
            "identityField": "_id", "through": [step.clone()],
        };
        let mut broken = through.clone();
        broken.insert("through", vec![doc! { "collection": "invoices", "by": "customer_id" }]);
        let refused = run(&app, &user, &lines, "ADD_ROW_SCOPE_HOOK", broken).await.expect_err("a way not known whole");
        assert!(refused.contains("\"invoices\""), "{refused}");
        let said = run(&app, &user, &lines, "ADD_ROW_SCOPE_HOOK", through).await.expect("added");
        assert_eq!(said, "Pre-hook \"Row scope - invoice_lines\" added on collection \"invoice_lines\".");
        let added = kept(collection::COLLECTION_HOOKS)
            .find_one(doc! { "collectionName": "invoice_lines" })
            .await
            .expect("read")
            .expect("the hooks");
        let hooks = added.get_array("preHooks").expect("hooks");
        assert_eq!(hooks.len(), 1);
        let code = hooks[0].as_document().and_then(|hook| hook.get_str("hookCode").ok()).expect("code");
        assert!(code.contains("const LINK_COLUMN = 'invoice_id';"), "{code}");
        assert!(
            code.contains(
                "{ instance: 'mongodb', database: 'shop', collection: 'invoices', by: 'customer_id', key: '_id' },"
            ),
            "{code}"
        );
        assert_eq!(hook_analyzer::analyze_in_now(code, Some("typescript")).verdict(), "SCOPES", "{code}");
        crate::testing::drop_database(&app).await;
    }

    /// One secret in the code of a custom API and of a utility class, and in a saved request of the API testing page : one
    /// group with two places, which says where else it is. The button keeps it once in the default secret, changes the code
    /// which can ask for it, and says what is left to do by hand.
    #[tokio::test]
    async fn a_secret_in_several_places_moves_to_one_key() {
        const SECRET: &str = "tok_live_9f8e7d6c5b4a3210";
        let Some((app, _root)) = crate::testing::installation("security_actions_secret").await else { return };
        let person = crate::testing::person(&app, "ADMIN", "owner@shop.io", "secret-1").await;
        let account = person.get_str("_id").expect("an id").to_owned();
        let user_id = bson::oid::ObjectId::parse_str(&account).expect("an id");
        let kept = |name: &str| app.meta.database().collection::<Document>(name);
        let user = Arc::new(
            kept(collection::USERS).find_one(doc! { "_id": user_id }).await.expect("read").expect("the person"),
        );
        // The default secret has a key of that name with another value.
        let keys = "const secret = {\n    common: {\n        apiToken: 'another one', // of the shop\n    },\n};\nmodule.exports = secret;";
        let secret = doc! { "user": &account, "name": "Default", "isDefault": true, "active": true, "keysCode": crate::local_run::for_transfer(&app, keys).expect("encrypted") };
        model_call(&app, Model::Secrets, Operation::Create, None, secret).await.expect("the default secret");
        let info = |name: &str| {
            format!(
                "import * as T from 'types';\n\nlet customApi: T.ICustomApiSettingsTypes = {{\n    name: '{name}',\n    requestMethod: T.ERequestMethod.POST,\n    path: '/{name}',\n}};\nmodule.exports = customApi;"
            )
        };
        let code = format!(
            "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {{\n    const apiToken = '{SECRET}';\n    return g.sys.system.callExternalApi({{ url: 'https://partner.example/orders', headers: {{ authorization: `Bearer ${{apiToken}}` }} }});\n}}\nmodule.exports = main;"
        );
        let api = doc! { "name": "orders", "functionBasicInfo": info("orders"), "functionCode": &code, "codeLanguage": "typescript", "user": &account, "active": true };
        model_call(&app, Model::CustomApis, Operation::Create, None, api).await.expect("the custom API");
        let class = format!(
            "const PARTNER_TOKEN = '{SECRET}';\n\nexport default class Partner {{\n    static header() {{ return {{ authorization: `Bearer ${{PARTNER_TOKEN}}` }}; }}\n}}"
        );
        let class = doc! { "name": "Partner", "folderPath": "/", "utilityClassCode": &class, "versions": [{ "name": "Original", "version": "-1", "isActive": true, "apiCodeStr": &class }], "codeLanguage": "typescript", "user": &account, "active": true };
        model_call(&app, Model::UtilityClasses, Operation::Create, None, class).await.expect("the class");
        let state =
            doc! { "user": user_id, "name": "Call the partner", "code": format!("Bearer {SECRET}"), "active": true };
        kept(Model::AmApiTestingStates.spec().collection).insert_one(state).await.expect("kept");

        let report = scan::scan(&app, &user, "tester", None, Vec::new(), &doc! {}).await.expect("a scan").report;
        let of_the_secret = |report: &Document| -> Vec<Document> {
            let findings = report.get_array("findings").expect("findings").iter().filter_map(Bson::as_document);
            findings
                .filter(|finding| {
                    finding.get_str("type").ok() == Some("CODE_HARDCODED_SECRET")
                        && finding.get_str("status").ok() == Some("OPEN")
                })
                .cloned()
                .collect()
        };
        let found = of_the_secret(&report);
        assert_eq!(found.len(), 2, "{found:?}");
        let says = |report: &Document| {
            let findings = report.get_array("findings").expect("findings").iter().filter_map(Bson::as_document);
            let says = findings.filter(|finding| am_value::json::document_to_string(finding).contains(SECRET));
            says.map(ToString::to_string).collect::<Vec<_>>()
        };
        assert_eq!(says(&report), Vec::<String>::new(), "the report never says the secret");
        assert!(!am_value::json::document_to_string(&report).contains(SECRET), "nor does the rest of it");
        let line = |finding: &Document, label: &str| {
            let evidence = finding.get_array("evidence").expect("evidence").iter().filter_map(Bson::as_document);
            let line = evidence.into_iter().find(|line| line.get_str("label").ok() == Some(label)).cloned();
            line.and_then(|line| line.get_str("value").ok().map(str::to_owned)).unwrap_or_default()
        };
        for finding in &found {
            assert_eq!(
                line(finding, "The same secret in"),
                "2 places : Custom API \"orders\", line 4 ; Utility class \"Partner\", line 1"
            );
            assert_eq!(line(finding, "Also written in"), "API testing states \"Call the partner\"");
        }
        assert_eq!(
            found[1].get_document("cause").and_then(|cause| cause.get_str("key")).ok(),
            found[0].get_str("key").ok()
        );

        let asked = doc! { "findingKey": shown(&found[0], "key"), "kind": "MOVE_SECRET" };
        let answer = apply(&app, &user, "tester", &asked).await.expect("applied");
        let record = answer.get_document("record").expect("a record");
        assert_eq!(record.get_bool("success").ok(), Some(true), "{record}");
        assert_eq!(
            record.get_str("message").ok(),
            Some(
                "The secret is kept as common.apiToken2 in the default secret, and Custom API \"orders\" reads it from there. Change Utility class \"Partner\" by hand : the code has to ask for it inside main (await g.sys.system.getSecret('common.apiToken2')). Now change the secret itself : the old value has been in the code."
            )
        );
        assert!(!am_value::json::document_to_string(record).contains(SECRET));
        let stored =
            kept(collection::CUSTOM_APIS).find_one(doc! { "name": "orders" }).await.expect("read").expect("the API");
        assert_eq!(
            stored.get_str("functionCode").ok(),
            Some(code.replace(&format!("'{SECRET}'"), "await g.sys.system.getSecret('common.apiToken2')").as_str())
        );
        let secret =
            kept(collection::SECRETS).find_one(doc! { "user": user_id }).await.expect("read").expect("the secret");
        let read = |field: &str| {
            am_crypto::fixed_iv::decrypt(secret.get_str(field).expect("kept"), &app.settings.am.pass_db_encrypt_decrypt)
                .expect("read")
        };
        assert!(read("keysCode").contains("apiToken: 'another one', // of the shop"), "{}", read("keysCode"));
        let keys = am_value::json5::parse(&read("keys")).expect("the keys");
        assert_eq!(am_value::js::value::get_path(&keys, "common.apiToken2"), Some(&Bson::from(SECRET)));
        assert_eq!(am_value::js::value::get_path(&keys, "common.apiToken"), Some(&Bson::from("another one")));
        // One place is left, and the scan after it says so. Moved once more, the key which has the value is taken.
        let left = of_the_secret(answer.get_document("report").expect("the report"));
        assert_eq!(left.len(), 1, "{left:?}");
        let asked = doc! { "findingKey": shown(&left[0], "key"), "kind": "MOVE_SECRET", "params": { "secretKey": "common.apiToken2" } };
        let answer = apply(&app, &user, "tester", &asked).await.expect("applied");
        let message =
            answer.get_document("record").and_then(|record| record.get_str("message")).expect("a message").to_owned();
        assert!(
            message.starts_with("The secret is kept as common.apiToken2 in the default secret. Change Utility class"),
            "{message}"
        );
        crate::testing::drop_database(&app).await;
    }

    /// The fixes which change a group, a hook or the settings of a system API, applied as the page applies them, on a
    /// real MongoDB (`AM_TEST_MONGODB` and `AM_TEST_REDIS`) : a group switched off still grants, so the report finds
    /// it ; its sensitive system APIs are revoked, a broad flag is turned off, another is frozen to the grants it
    /// reached ; a public system API needs a token again ; a row scoping hook switched off is switched on.
    #[tokio::test]
    async fn the_fixes_of_groups_hooks_and_system_apis_are_saved() {
        let Some((app, _root)) = crate::testing::installation("security_actions_groups").await else { return };
        let person = crate::testing::person(&app, "ADMIN", "owner@shop.io", "secret-1").await;
        let account = person.get_str("_id").expect("an id").to_owned();
        let user_id = bson::oid::ObjectId::parse_str(&account).expect("an id");
        let kept = |name: &str| app.meta.database().collection::<Document>(name);
        let user = Arc::new(
            kept(collection::USERS).find_one(doc! { "_id": user_id }).await.expect("read").expect("the person"),
        );
        let instance = doc! { "user": user_id, "active": true, "name": "mongodb", "type": "MONGO_DB" };
        kept(collection::INSTANCES).insert_one(instance).await.expect("kept");

        // A group switched off : the Groups page hides it, a request reads it by its name all the same.
        let group = doc! {
            "name": "shop_app", "user": &account, "active": false,
            "apisRegex": {
                "allInstances": false, "allDatabases": false, "allCollections": false, "allInstanceApis": true,
                "allFields": true, "allCustomApis": false, "allSystemApis": false,
                "allWebSocketEvents": true,
            },
            "queryParams": {
                "instanceNames": ["mongodb"], "databaseNames": ["mongodb:shop"], "collectionNames": ["mongodb:shop:orders"],
                "supportedApiNames": [], "fields": [], "customApiNames": [],
                "systemApiNames": ["EXECUTE_PLAIN_QUERY", "HASH_DATA", "GET_SECRET"], "webSocketEventNames": [],
            },
        };
        model_call(&app, Model::Groups, Operation::Create, None, group).await.expect("the group is saved");
        // Somebody has it : a group of nobody is one finding, whatever it would open.
        let api_user =
            doc! { "user": user_id, "active": true, "name": "shop", "username": "shop", "groupNames": ["shop_app"] };
        kept(collection::API_USERS).insert_one(api_user).await.expect("kept");
        let stored_group = || async {
            kept(collection::GROUPS).find_one(doc! { "name": "shop_app" }).await.expect("read").expect("the group")
        };
        // The settings of a system API which make it public.
        let settings_code = "import * as T from 'types';\nlet systemApi: T.ISystemApiSettingsTypes = {\n    enableCaching: false,\n    acceptOnlyEncryptedData: false,\n    apiAccessType: T.EAPIAccessType.IS_PUBLIC,\n};\nmodule.exports = systemApi;";
        let settings =
            doc! { "apiId": "ENCRYPT_DATA", "sysApiSettingCode": settings_code, "user": &account, "active": true };
        model_call(&app, Model::SystemApiSettings, Operation::Create, None, settings).await.expect("the settings");
        let stored_settings = || async {
            kept(collection::SYSTEM_API_SETTINGS)
                .find_one(doc! { "apiId": "ENCRYPT_DATA" })
                .await
                .expect("read")
                .expect("the settings")
        };
        assert_eq!(stored_settings().await.get_str("apiAccessType").ok(), Some("IS_PUBLIC"));

        let scanned =
            scan::scan(&app, &user, "tester", Some(&doc! { "includeLiveCatalog": false }), Vec::new(), &doc! {})
                .await
                .expect("a scan")
                .report;
        let finding = |report: &Document, key: &str| -> Document {
            report
                .get_array("findings")
                .expect("findings")
                .iter()
                .filter_map(Bson::as_document)
                .find(|finding| finding.get_str("key").ok() == Some(key))
                .cloned()
                .unwrap_or_else(|| panic!("{key} is in the report"))
        };
        let state = |finding: &Document| {
            finding
                .get_array("evidence")
                .expect("evidence")
                .iter()
                .filter_map(Bson::as_document)
                .find(|line| line.get_str("label").ok() == Some("State"))
                .and_then(|line| line.get_str("value").ok().map(str::to_owned))
        };
        let dangerous = finding(&scanned, "GROUP_DANGEROUS_SYSTEM_API|shop_app");
        assert!(state(&dangerous).is_some_and(|state| state.starts_with("switched off")), "{dangerous}");
        let public = finding(&scanned, "SYSTEM_API_PUBLIC|ENCRYPT_DATA");
        assert_eq!((public.get_str("status").ok(), public.get_str("severity").ok()), (Some("OPEN"), Some("LOW")));

        // Applied as the page applies them : the parameters of the action of the finding, the scan after it.
        let applied = |key: &'static str, kind: &'static str, params: Document| {
            let (app, user) = (&app, &user);
            async move {
                let asked = doc! { "findingKey": key, "kind": kind, "params": params };
                let answer = apply(app, user, "tester", &asked).await.expect("applied");
                let record = answer.get_document("record").expect("a record").clone();
                assert_eq!(record.get_bool("success").ok(), Some(true), "{record}");
                let after = finding(answer.get_document("report").expect("the report"), key);
                let message = record.get_str("message").expect("a message").to_owned();
                (message, after.get_str("status").expect("a status").to_owned())
            }
        };

        // The sensitive system APIs go, the others stay.
        let (said, status) = applied("GROUP_DANGEROUS_SYSTEM_API|shop_app", "REVOKE_GRANT", doc! {}).await;
        assert_eq!(said, "2 grant(s) revoked from group \"shop_app\" : EXECUTE_PLAIN_QUERY, GET_SECRET.");
        assert_eq!(status, "FIXED");
        let stored = stored_group().await;
        let grants = stored.get_document("queryParams").expect("grants");
        assert_eq!(grants.get_array("systemApiNames").ok(), Some(&vec![Bson::from("HASH_DATA")]));
        // The rest of the group stays as it was : its state, its flags, its other grants.
        assert_eq!(stored.get_bool("active").ok(), Some(false));
        let flags = stored.get_document("apisRegex").expect("flags");
        for flag in ["allInstanceApis", "allFields", "allWebSocketEvents"] {
            assert_eq!(flags.get_bool(flag).ok(), Some(true), "{flag} : {stored}");
        }
        assert_eq!(grants.get_array("collectionNames").ok(), Some(&vec![Bson::from("mongodb:shop:orders")]));

        // A flag which can not be frozen is turned off.
        let (said, status) = applied("GROUP_ALL_WEB_SOCKET_EVENTS|shop_app", "NARROW_GROUP", doc! {}).await;
        assert_eq!((said.as_str(), status.as_str()), ("allWebSocketEvents is off on group \"shop_app\".", "FIXED"));
        let stored = stored_group().await;
        let flags = stored.get_document("apisRegex").expect("flags");
        assert_eq!(flags.get_bool("allWebSocketEvents").ok(), Some(false));
        assert_eq!(flags.get_bool("allInstanceApis").ok(), Some(true), "the other flags stay");
        assert_eq!(flags.get_bool("allFields").ok(), Some(true));
        assert_eq!(
            stored.get_document("queryParams").expect("grants").get_array("systemApiNames").ok(),
            Some(&vec![Bson::from("HASH_DATA")]),
            "the grants stay"
        );

        // Frozen : every API of "orders" the flag reached is granted by name.
        let (said, status) =
            applied("GROUP_ALL_INSTANCE_APIS|shop_app", "NARROW_GROUP", doc! { "mode": "freeze" }).await;
        let every_api = crate::security::all_instance_api_ids();
        assert_eq!(
            said,
            format!(
                "allInstanceApis is off on group \"shop_app\" ; {} explicit grant(s) keep what it reached today.",
                every_api.len()
            )
        );
        assert_eq!(status, "FIXED");
        let stored = stored_group().await;
        let flags = stored.get_document("apisRegex").expect("flags");
        assert_eq!(
            (flags.get_bool("allInstanceApis").ok(), flags.get_bool("allFields").ok()),
            (Some(false), Some(true))
        );
        let granted: Vec<&str> = stored
            .get_document("queryParams")
            .expect("grants")
            .get_array("supportedApiNames")
            .expect("APIs")
            .iter()
            .filter_map(Bson::as_str)
            .collect();
        let expected: Vec<String> = every_api.iter().map(|api| format!("mongodb:shop:orders:{api}")).collect();
        assert_eq!(granted, expected.iter().map(String::as_str).collect::<Vec<_>>());

        // The aggregate APIs, open by name now, are taken out of the group : the others stay.
        let (said, status) = applied("GROUP_AGGREGATE_APIS|shop_app", "REVOKE_GRANT", doc! {}).await;
        assert_eq!(
            said,
            "2 grant(s) revoked from group \"shop_app\" : mongodb:shop:orders:SCHEMA_POST_AGGREGATE, mongodb:shop:orders:GEN_POST_AGGREGATE."
        );
        assert_eq!(status, "FIXED");
        let expected: Vec<Bson> =
            expected.into_iter().filter(|api| !api.ends_with("_POST_AGGREGATE")).map(Bson::String).collect();
        let grants_now = || async {
            let stored = stored_group().await;
            stored.get_document("queryParams").and_then(|grants| grants.get_array("supportedApiNames")).cloned()
        };
        assert_eq!(grants_now().await.ok(), Some(expected.clone()));
        // The flag on again, next to one granted by name : it is frozen without them, whatever granted them.
        let opened = doc! { "$set": {
            "apisRegex.allInstanceApis": true, "queryParams.supportedApiNames": ["mongodb:shop:orders:GEN_POST_AGGREGATE"],
        } };
        kept(collection::GROUPS).update_one(doc! { "name": "shop_app" }, opened).await.expect("changed");
        app.meta.cache().invalidate_all();
        scan::scan(&app, &user, "tester", Some(&doc! { "includeLiveCatalog": false }), Vec::new(), &doc! {})
            .await
            .expect("a scan");
        let (said, status) = applied("GROUP_AGGREGATE_APIS|shop_app", "NARROW_GROUP", doc! {}).await;
        assert_eq!(
            said,
            format!(
                "allInstanceApis is off on group \"shop_app\" ; {} explicit grant(s) keep what it reached today, without SCHEMA_POST_AGGREGATE, GEN_POST_AGGREGATE.",
                every_api.len() - 2
            )
        );
        assert_eq!(status, "FIXED");
        assert_eq!(grants_now().await.ok(), Some(expected));
        let flags = stored_group().await.get_document("apisRegex").cloned().expect("flags");
        assert_eq!(flags.get_bool("allInstanceApis").ok(), Some(false));

        // The system API needs a token : only the word of its code changes, the settings stay those of the API.
        let (said, status) = applied("SYSTEM_API_PUBLIC|ENCRYPT_DATA", "REQUIRE_TOKEN_ACCESS", doc! {}).await;
        assert_eq!(
            said,
            "Settings of the system API \"Encrypt data\" need a token now : apiAccessType is TOKEN_ACCESS."
        );
        assert_eq!(status, "FIXED");
        let stored = stored_settings().await;
        assert_eq!(stored.get_str("apiAccessType").ok(), Some("TOKEN_ACCESS"));
        assert_eq!(stored.get_str("apiId").ok(), Some("ENCRYPT_DATA"));
        assert_eq!(stored.get_bool("active").ok(), Some(true));
        assert_eq!(
            stored.get_str("sysApiSettingCode").ok(),
            Some(settings_code.replace("IS_PUBLIC", "TOKEN_ACCESS").as_str())
        );

        // A row scoping hook switched off, next to another hook which stays as it is.
        let code = fix_templates::row_scope_hook_code(&fix_templates::RowScopeHook {
            level: "COLLECTION".to_owned(),
            owner_column: "customer_id".to_owned(),
            identity: "authAMDB".to_owned(),
            identity_field: "_id".to_owned(),
            deny_unscopable_apis: true,
            stamp_owner_on_writes: true,
            guard_internal_calls: true,
            generated_at: Some(0),
            ..fix_templates::RowScopeHook::default()
        });
        let audit = "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    return;\n}\nmodule.exports = main;";
        let (off, other) = (bson::oid::ObjectId::new().to_hex(), bson::oid::ObjectId::new().to_hex());
        let hooks = doc! {
            "instanceName": "mongodb", "databaseName": "shop", "collectionName": "orders", "user": &account, "active": true,
            "preHooks": [
                { "_id": &off, "name": "Row scope - orders", "hookCode": &code, "isActive": false, "hookType": "pre-hooks", "codeLanguage": "typescript", "groupNames": ["shop_app"] },
                { "_id": &other, "name": "audit", "hookCode": audit, "isActive": false, "hookType": "pre-hooks", "codeLanguage": "typescript" },
            ],
            "postHooks": [
                { "_id": bson::oid::ObjectId::new().to_hex(), "name": "after", "hookCode": audit, "isActive": true, "hookType": "post-hooks", "codeLanguage": "typescript" },
            ],
        };
        model_call(&app, Model::CollectionHooks, Operation::Create, None, hooks).await.expect("the hooks are saved");
        let stored_hooks = || async {
            kept(collection::COLLECTION_HOOKS)
                .find_one(doc! { "collectionName": "orders" })
                .await
                .expect("read")
                .expect("the hooks")
        };
        let document = shown(&stored_hooks().await, "_id");
        let report = doc! {};
        let named = |hook: &str| doc! { "hookLevel": "COLLECTION", "hookDocId": &document, "hookId": hook };
        let activate = |params: Document| {
            let (app, user, report) = (&app, &user, &report);
            async move {
                let finding = doc! { "key": "k" };
                Action { app, user, user_id, report, finding: &finding, params: &params, option: None }
                    .activate_hook()
                    .await
            }
        };
        assert_eq!(
            activate(named("nothing")).await.err().as_deref(),
            Some("The hook was not found in its document. It may have been deleted since the scan.")
        );
        assert_eq!(
            activate(doc! { "hookLevel": "COLLECTION" }).await.err().as_deref(),
            Some("The hook to activate is not named.")
        );
        assert_eq!(activate(named(&off)).await.as_deref(), Ok("Pre-hook \"Row scope - orders\" is active."));
        let stored = stored_hooks().await;
        let hooks: Vec<&Document> =
            stored.get_array("preHooks").expect("hooks").iter().filter_map(Bson::as_document).collect();
        assert_eq!(hooks.iter().map(|hook| shown(hook, "_id")).collect::<Vec<_>>(), [off.clone(), other.clone()]);
        assert_eq!(hooks[0].get_bool("isActive").ok(), Some(true));
        // The route keeps code without the line break at its end.
        assert_eq!(hooks[0].get_str("hookCode").ok(), Some(code.trim_end()), "the code stays");
        assert_eq!(hooks[0].get_array("groupNames").ok(), Some(&vec![Bson::from("shop_app")]));
        assert!(hooks[0].get_str("hookCodeJS").is_ok_and(|compiled| !compiled.is_empty()), "compiled to run");
        assert_eq!(hooks[1].get_bool("isActive").ok(), Some(false), "the other hook stays off");
        let after: Vec<&Document> =
            stored.get_array("postHooks").expect("post-hooks").iter().filter_map(Bson::as_document).collect();
        assert_eq!(after.iter().map(|hook| shown(hook, "name")).collect::<Vec<_>>(), ["after"], "the post-hooks stay");
        assert_eq!(hook_analyzer::analyze_now(hooks[0].get_str("hookCode").expect("code")).verdict(), "SCOPES");

        // What the actions refuse.
        let refused = |params: Document, kind: &'static str| {
            let (app, user, report) = (&app, &user, &report);
            async move {
                let finding = doc! { "key": "k" };
                let action = Action { app, user, user_id, report, finding: &finding, params: &params, option: None };
                match kind {
                    "NARROW_GROUP" => action.narrow_group().await,
                    _ => action.revoke_grant().await,
                }
                .err()
            }
        };
        let group_id = shown(&stored_group().await, "_id");
        assert_eq!(
            refused(doc! { "groupId": &group_id, "flag": "allEverything" }, "NARROW_GROUP").await.as_deref(),
            Some("Unknown group flag \"allEverything\".")
        );
        assert_eq!(
            refused(doc! { "groupId": &group_id, "grantField": "systemApiNames" }, "REVOKE_GRANT").await.as_deref(),
            Some("Nothing to revoke.")
        );
        assert_eq!(
            refused(doc! { "groupId": "000000000000000000000000", "grantField": "systemApiNames", "grantValues": ["HASH_DATA"] }, "REVOKE_GRANT")
                .await
                .as_deref(),
            Some("The group was not found. It may have been deleted since the scan.")
        );
        crate::testing::drop_database(&app).await;
    }

    #[tokio::test]
    async fn a_request_must_name_a_finding_and_an_action() {
        let (app, _root) = crate::testing::app().await;
        let user = Arc::new(doc! { "_id": bson::oid::ObjectId::new() });
        for body in
            [doc! {}, doc! { "findingKey": "k" }, doc! { "kind": "SKIP" }, doc! { "findingKey": "", "kind": "SKIP" }]
        {
            let Err(Thrown::Exception(refused)) = apply(&app, &user, "someone", &body).await else {
                panic!("refused : {body}")
            };
            assert_eq!(refused.message, "Please provide the finding and the action to apply.");
        }
        let Err(Thrown::Exception(refused)) =
            apply(&app, &Arc::new(doc! {}), "someone", &doc! { "findingKey": "k", "kind": "SKIP" }).await
        else {
            panic!("an account without an id")
        };
        assert_eq!(refused.message, "The account has no id.");
    }
}

#[cfg(test)]
#[path = "actions_parity_tests.rs"]
mod parity_tests;
