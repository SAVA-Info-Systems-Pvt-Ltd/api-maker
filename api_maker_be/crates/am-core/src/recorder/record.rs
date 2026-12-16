//! A change written into a migration script, and what this installation keeps of it.
//!
//! The page which made the change hands it over once the change ran ([`into_script`]). The script is the one the
//! person chose, or a new one they named. Its code is read, the change added to its region, the code compiled and
//! written back only if nobody wrote the script meanwhile (else it is read again) : two people who record at once both
//! find their change in the script. The change is then noted as made on this installation : a run of the script here
//! runs none of its statements again, and only makes again what it made if that goes missing.

use std::sync::Arc;

use am_value::js::value::{is_truthy, to_number};
use bson::oid::ObjectId;
use bson::{Bson, Document, doc};
use futures_util::TryStreamExt as _;

use am_ddl::Kind;

use super::{MOST_CHANGES, Operation, RUNS, how, now_text, problem_of, script, status, summary_of, text_of};
use crate::app::{App, collection};
use crate::error::Thrown;
use crate::sites::generic::{Call, Operation as Route};
use crate::sites::models::Model;

/// The label of a script the recorder makes, when the person gives none.
pub const DEFAULT_LABEL: &str = "Database changes recorded in the panel";
/// A big table can take a while to change.
pub const TIMEOUT_MINUTES: i32 = 60;
/// How many times a script which somebody wrote meanwhile is read again.
const ATTEMPTS: usize = 5;
/// The longest name of a script.
const LONGEST_NAME: usize = 100;

/// Where the panel asks a change to go : `record` of the body of a page which changes a database.
#[derive(Debug, Clone, PartialEq)]
pub struct Asked {
    /// The script.
    pub target: Target,
    /// What the panel says the change is : it knows a table made from a script run by hand.
    pub operation: Option<Operation>,
    /// The table the change is about, as the list of tables names it.
    pub table: Option<String>,
    /// What the change does, in the words of the panel.
    pub summary: Option<String>,
}

/// The script a change goes into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// A migration script of the account, by its name.
    Script(String),
    /// A new script, with its name and its label.
    New {
        /// Its name.
        name: String,
        /// Its label.
        label: String,
    },
}

impl Target {
    /// The name of the script.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Script(name) | Self::New { name, .. } => name,
        }
    }
}

impl Asked {
    /// What a body asks of the recorder : `record: { script: "add_orders" }` or `record: { newScript: { name, label }
    /// }`, with `operation`, `table` and `summary` when the panel knows them. `None` when the body asks nothing, or
    /// asks not to record (`record: false`, `record: { off: true }`).
    #[must_use]
    pub fn of(body: &Document) -> Option<Self> {
        let record = body.get_document("record").ok()?;
        if record.get("off").is_some_and(is_truthy) {
            return None;
        }
        let target = match record.get_document("newScript") {
            Ok(new) => Target::New { name: text_of(new, "name"), label: text_of(new, "label") },
            Err(_) => Target::Script(text_of(record, "script")),
        };
        let text = |name: &str| Some(text_of(record, name)).filter(|text| !text.is_empty());
        Some(Self {
            target,
            operation: text("operation").and_then(|name| Operation::of(&name)),
            table: text("table"),
            summary: text("summary").map(|summary| summary.chars().take(300).collect()),
        })
    }
}

/// Why a name can not be the one of a new script (the names of migration scripts : `[a-zA-Z0-9_ -]`).
#[must_use]
pub fn name_problem(name: &str) -> Option<String> {
    if name.is_empty() {
        return Some("Name the new migration script.".to_owned());
    }
    if name.chars().count() > LONGEST_NAME {
        return Some(format!("The name of a migration script is {LONGEST_NAME} letters at most."));
    }
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | ' ' | '-')) {
        return Some("Please provide valid name, only [a-zA-Z0-9_ -] characters allowed.".to_owned());
    }
    None
}

/// What a recording answers the panel : `{ script, scriptId, created, changeId, summary, changes }`.
#[derive(Debug, Clone, PartialEq)]
pub struct Recorded {
    /// The name of the script.
    pub script: String,
    /// Its id.
    pub script_id: Bson,
    /// It was made for this change.
    pub created: bool,
    /// The id of the change.
    pub change_id: String,
    /// What the change does.
    pub summary: String,
    /// How many changes the script holds now.
    pub changes: usize,
}

impl Recorded {
    /// As the panel is given it.
    #[must_use]
    pub fn to_document(&self) -> Document {
        doc! {
            "script": &self.script,
            "scriptId": self.script_id.clone(),
            "created": self.created,
            "changeId": &self.change_id,
            "summary": &self.summary,
            "changes": i64::try_from(self.changes).unwrap_or(i64::MAX),
        }
    }
}

/// The change filled with what every change has : its id, when and by whom it was recorded, a summary.
#[must_use]
pub fn completed(mut change: Document, asked: &Asked, kind: Option<Kind>, by: &str) -> Document {
    if text_of(&change, "id").is_empty() {
        change.insert("id", super::new_id());
    }
    if let Some(table) = asked.table.as_ref().filter(|_| text_of(&change, "table").is_empty()) {
        change.insert("table", table.as_str());
    }
    let operation = Operation::of(&text_of(&change, "operation"));
    if text_of(&change, "summary").is_empty() {
        let summary = asked
            .summary
            .clone()
            .or_else(|| operation.map(|operation| summary_of(operation, kind, &change)))
            .unwrap_or_default();
        change.insert("summary", summary);
    }
    change.insert("recordedAt", now_text());
    if !by.is_empty() {
        change.insert("recordedBy", by);
    }
    script::ordered(&change)
}

/// Who records : the email of the person of the panel, else the one of the account.
#[must_use]
pub fn recorded_by(person: Option<&Document>, user: &Document) -> String {
    person
        .map(|person| text_of(person, "email"))
        .filter(|email| !email.is_empty())
        .unwrap_or_else(|| text_of(user, "email"))
}

/// Writes a change into the script the panel asked for, and notes it as made on this installation : what the panel
/// is told.
///
/// # Errors
///
/// What keeps the change out of the script, in words for the person : the change ran all the same.
pub async fn into_script(
    app: &Arc<App>,
    user: &Arc<Document>,
    asked: &Asked,
    change: Document,
) -> Result<Recorded, String> {
    if let Some(problem) = problem_of(&Bson::Document(change.clone())) {
        return Err(format!("The change could not be recorded : {problem}."));
    }
    let user_id = user.get_object_id("_id").map_err(|_| "The account has no id.".to_owned())?;
    let name = asked.target.name().to_owned();
    if name.is_empty() {
        return Err("Choose the migration script to record the change into.".to_owned());
    }
    if let Target::New { name, .. } = &asked.target
        && let Some(problem) = name_problem(name)
    {
        return Err(problem);
    }
    let id = text_of(&change, "id");
    let mut written = None;
    for _ in 0..ATTEMPTS {
        let found = find(app, user_id, &name).await.map_err(|thrown| said(&thrown))?;
        let done = match (&asked.target, found) {
            (Target::New { name, label }, None) => match create(app, user, name, label, &change).await {
                Ok(done) => Some(done),
                // Another script took the name or the order meanwhile : read again.
                Err(thrown) if is_duplicate(&thrown) => None,
                Err(thrown) => return Err(said(&thrown)),
            },
            (Target::New { name, .. }, Some(_)) => {
                return Err(format!(
                    "A migration script named \"{name}\" is there already : choose it in the list of scripts, or give another name."
                ));
            }
            (Target::Script(name), None) => {
                return Err(format!("There is no migration script named \"{name}\" : it may have been removed."));
            }
            (Target::Script(_), Some(row)) => append(app, &row, &change).await?,
        };
        if let Some(done) = done {
            written = Some(done);
            break;
        }
    }
    let Some(mut recorded) = written else {
        return Err(format!(
            "The migration script \"{name}\" kept changing while the change was recorded : try again."
        ));
    };
    recorded.change_id = id.clone();
    recorded.summary = text_of(&change, "summary");
    // The change ran here : a run of the script on this installation makes again only what goes missing.
    let at = bson::DateTime::now();
    note(app, user_id, &change, &name, how::RECORDED_HERE, status::APPLIED, 0.0, None, at).await;
    tell_listeners(app, user, &recorded.script_id).await;
    Ok(recorded)
}

/// The words of what was thrown.
fn said(thrown: &Thrown) -> String {
    crate::system::indexes::said(thrown)
}

/// Whether a write was refused for a value a unique index holds already.
fn is_duplicate(thrown: &Thrown) -> bool {
    let words = said(thrown);
    words.contains("E11000") || words.contains("duplicate key")
}

/// The migration script of an account with this name.
async fn find(app: &App, user: ObjectId, name: &str) -> Result<Option<Document>, Thrown> {
    let scripts = app.meta.database().collection::<Document>(collection::DATABASE_MIGRATIONS);
    scripts.find_one(doc! { "user": user, "name": name }).await.map_err(crate::engine::mongo::exception)
}

/// Makes a script for its first change : named, labelled, ordered after the others, noted as executed here (its one
/// change ran here).
async fn create(
    app: &Arc<App>,
    user: &Arc<Document>,
    name: &str,
    label: &str,
    change: &Document,
) -> Result<Recorded, Thrown> {
    let user_id = user.get_object_id("_id").map_err(|_| Thrown::exception("The account has no id."))?;
    let scripts = app.meta.database().collection::<Document>(collection::DATABASE_MIGRATIONS);
    let rows: Vec<Document> = scripts
        .find(doc! { "user": user_id })
        .projection(doc! { "order": 1 })
        .await
        .map_err(crate::engine::mongo::exception)?
        .try_collect()
        .await
        .map_err(crate::engine::mongo::exception)?;
    let highest = rows
        .iter()
        .map(|row| row.get("order").map(to_number).filter(|order| order.is_finite()).unwrap_or(0.0))
        .fold(0.0_f64, f64::max);
    let code = script::build(name, std::slice::from_ref(change));
    let label = if label.is_empty() { DEFAULT_LABEL } else { label };
    let body = doc! {
        "guid": crate::sites::new_guid(),
        "name": name,
        "label": label,
        "order": am_value::json5::number_value(highest.floor() + 1.0),
        "dbMigrationScriptCode": code,
        "dbMigrationTimeoutInMinutes": TIMEOUT_MINUTES,
        "user": user_id.to_hex(),
        "active": true,
    };
    let call = Call::internal(Model::DatabasesMigrations, Route::Create, Bson::Document(body));
    let made = crate::sites::hooks::common::internal(app, call).await?;
    let script_id = made.as_document().and_then(|made| made.get("_id")).cloned().unwrap_or(Bson::Null);
    // Every change it holds ran here : the panel does not offer to run it on this server.
    let set = doc! { format!("executedMigrationScripts.{name}"): true, "updatedAt": bson::DateTime::now() };
    let users = app.meta.database().collection::<Document>(collection::USERS);
    users.update_one(doc! { "_id": user_id }, doc! { "$set": set }).await.map_err(crate::engine::mongo::exception)?;
    crate::sites::written(app, collection::USERS).await;
    Ok(Recorded {
        script: name.to_owned(),
        script_id,
        created: true,
        change_id: String::new(),
        summary: String::new(),
        changes: 1,
    })
}

/// Adds the change to a script there is : `None` when somebody wrote the script meanwhile (it is read again).
///
/// # Errors
///
/// What keeps the change out of this script, in words.
async fn append(app: &App, row: &Document, change: &Document) -> Result<Option<Recorded>, String> {
    let name = row.get_str("name").unwrap_or_default().to_owned();
    let old = row.get_str("dbMigrationScriptCode").unwrap_or_default().to_owned();
    if let Some(refused) = script::refusal(row.get_str("codeLanguage").ok(), &old) {
        return Err(refused);
    }
    let parsed = script::parse(&old);
    if let Some(problem) = &parsed.error {
        return Err(format!(
            "The recorded changes of \"{name}\" can not be read, so nothing is written into it until they are fixed : {problem}"
        ));
    }
    let id = text_of(change, "id");
    let mut changes = parsed.changes;
    if !changes.iter().any(|known| text_of(known, "id") == id) {
        if changes.len() >= MOST_CHANGES {
            return Err(format!(
                "\"{name}\" holds {MOST_CHANGES} changes, the most a script holds : record into a new script."
            ));
        }
        changes.push(change.clone());
    }
    let code =
        if parsed.has_region { script::replace_changes(&old, &changes) } else { script::with_region(&old, &changes) };
    let Some(code) = code else { return Err(format!("The code of \"{name}\" takes no recorded changes.")) };
    let made = crate::sites::hooks::common::compiled(&code).await.map_err(|thrown| {
        format!("The code of \"{name}\" does not compile with the change, nothing was written : {}", said(&thrown))
    })?;
    let Ok(id) = row.get_object_id("_id") else { return Err("The script has no id.".to_owned()) };
    let scripts = app.meta.database().collection::<Document>(collection::DATABASE_MIGRATIONS);
    let update = doc! {
        "$set": {
            "dbMigrationScriptCode": &code,
            "dbMigrationScriptCodeJS": &made.code,
            "dbMigrationScriptCodeMap": &made.map,
            "active": true,
            "updatedAt": bson::DateTime::now(),
        },
    };
    // Written only over the code it was read with : a script somebody wrote meanwhile is read again.
    let filter = doc! { "_id": id, "dbMigrationScriptCode": &old };
    let done = scripts.update_one(filter, update).await.map_err(|error| error.to_string())?;
    if done.matched_count == 0 {
        return Ok(None);
    }
    crate::sites::written(app, collection::DATABASE_MIGRATIONS).await;
    Ok(Some(Recorded {
        script: name,
        script_id: Bson::ObjectId(id),
        created: false,
        change_id: String::new(),
        summary: String::new(),
        changes: changes.len(),
    }))
}

/// The local client of the account and the tabs of its panel get the file of the script again.
async fn tell_listeners(app: &Arc<App>, user: &Arc<Document>, script_id: &Bson) {
    use crate::sites::hooks::local_client;
    let Ok(user_id) = user.get_object_id("_id") else { return };
    if matches!(script_id, Bson::Null) || !local_client::someone_listens(app, &user_id.to_hex()).await {
        return;
    }
    let Ok(Some(admin)) = local_client::admin_of(app, user).await else { return };
    let (app, user, id) = (Arc::clone(app), Arc::clone(user), script_id.clone());
    tokio::spawn(async move {
        crate::git::files::send_item_to_listeners(
            &app,
            Model::DatabasesMigrations,
            Route::Change.hook_name(),
            &user,
            &admin,
            &id,
            None,
            crate::git::files::origin("server"),
        )
        .await;
    });
}

/// Notes what became of a change on this installation. A note which can not be written is logged : the change itself
/// is made, and a run of the script finds it there (a statement which makes what is there fails, and says so).
#[allow(clippy::too_many_arguments)]
pub(crate) async fn note(
    app: &App,
    user: ObjectId,
    change: &Document,
    script: &str,
    how: &str,
    state: &str,
    millis: f64,
    error: Option<(&str, usize)>,
    at: bson::DateTime,
) {
    let id = text_of(change, "id");
    let mut set = doc! {
        "user": user,
        "changeId": &id,
        "status": state,
        "how": how,
        "operation": text_of(change, "operation"),
        "summary": text_of(change, "summary"),
        "instance": text_of(change, "instance"),
        "database": text_of(change, "database"),
        "table": text_of(change, "table"),
        "millis": am_value::json5::number_value(millis),
        "server": app.settings.am.server_name.as_str(),
        "updatedAt": at,
    };
    if !script.is_empty() {
        set.insert("script", script);
    }
    let mut unset = Document::new();
    match error {
        Some((message, ran)) => {
            set.insert("error", message);
            // The statements of a change which ran before the one which failed, on a database which commits each of
            // them : the next run starts after them.
            set.insert("statementsRan", i64::try_from(ran).unwrap_or(i64::MAX));
        }
        None => {
            unset.insert("error", "");
            unset.insert("statementsRan", "");
            set.insert("appliedAt", at);
        }
    }
    let mut update = doc! { "$set": set, "$setOnInsert": { "createdAt": at } };
    if !unset.is_empty() {
        update.insert("$unset", unset);
    }
    let runs = app.meta.database().collection::<Document>(RUNS);
    if let Err(error) = runs.update_one(super::run_key(user, &id), update).upsert(true).await {
        tracing::warn!(%error, change = %id, "what became of a recorded change could not be noted");
    }
}

/// What this installation noted of the changes of an account, by the ids of the changes.
///
/// # Errors
///
/// When MongoDB fails.
pub async fn runs_of(
    app: &App,
    user: ObjectId,
    ids: &[String],
) -> Result<std::collections::HashMap<String, Document>, Thrown> {
    let mut found = std::collections::HashMap::new();
    if ids.is_empty() {
        return Ok(found);
    }
    let runs = app.meta.database().collection::<Document>(RUNS);
    let rows: Vec<Document> = runs
        .find(doc! { "user": user, "changeId": { "$in": ids } })
        .await
        .map_err(crate::engine::mongo::exception)?
        .try_collect()
        .await
        .map_err(crate::engine::mongo::exception)?;
    for run in rows {
        found.insert(text_of(&run, "changeId"), run);
    }
    Ok(found)
}

/// Whether a run says the change is made here.
#[must_use]
pub fn is_made(run: Option<&Document>) -> bool {
    run.is_some_and(|run| run.get_str("status").ok() == Some(status::APPLIED))
}

/// Takes the notes of changes back : they run again on the next run of their script.
///
/// # Errors
///
/// When MongoDB fails.
pub async fn forget(app: &App, user: ObjectId, ids: &[String]) -> Result<u64, Thrown> {
    let runs = app.meta.database().collection::<Document>(RUNS);
    let gone = runs
        .delete_many(doc! { "user": user, "changeId": { "$in": ids } })
        .await
        .map_err(crate::engine::mongo::exception)?;
    Ok(gone.deleted_count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_says_where_its_change_goes() {
        assert_eq!(Asked::of(&doc! {}), None);
        assert_eq!(Asked::of(&doc! { "record": false }), None);
        assert_eq!(Asked::of(&doc! { "record": { "off": true, "script": "a" } }), None);
        let asked =
            Asked::of(&doc! { "record": { "script": " add_orders ", "operation": "create_table", "table": "orders" } })
                .expect("asked");
        assert_eq!(asked.target, Target::Script("add_orders".to_owned()));
        assert_eq!(asked.operation, Some(Operation::CreateTable));
        assert_eq!(asked.table.as_deref(), Some("orders"));
        let new =
            Asked::of(&doc! { "record": { "newScript": { "name": "v2", "label": "Version 2" } } }).expect("asked");
        assert_eq!(new.target, Target::New { name: "v2".to_owned(), label: "Version 2".to_owned() });
        assert_eq!(new.target.name(), "v2");
    }

    #[test]
    fn a_new_script_has_a_name_migration_scripts_take() {
        assert_eq!(name_problem("add_orders-2 v1"), None);
        assert!(name_problem("").is_some());
        assert!(name_problem("orders.v2").unwrap_or_default().contains("[a-zA-Z0-9_ -]"));
        assert_eq!(name_problem("am_orders_indexes"), None);
        assert!(name_problem(&"a".repeat(101)).is_some());
    }

    #[test]
    fn a_change_gets_its_id_its_time_its_author_and_a_summary() {
        let asked = Asked {
            target: Target::Script("s".to_owned()),
            operation: Some(Operation::CreateTable),
            table: Some("orders".to_owned()),
            summary: None,
        };
        let change = completed(
            doc! { "operation": "CREATE_TABLE", "instance": "m", "database": "d", "statements": ["CREATE TABLE orders (id INT)"] },
            &asked,
            Some(Kind::MySql),
            "dev@shop.com",
        );
        assert!(!text_of(&change, "id").is_empty());
        assert_eq!(text_of(&change, "table"), "orders");
        assert_eq!(text_of(&change, "summary"), "Create table orders");
        assert_eq!(text_of(&change, "recordedBy"), "dev@shop.com");
        assert!(text_of(&change, "recordedAt").ends_with('Z'));
        assert_eq!(change.keys().next().map(String::as_str), Some("id"));
        let said = Asked { summary: Some("Add the orders".to_owned()), ..asked };
        let change = completed(doc! { "operation": "CREATE_TABLE" }, &said, None, "");
        assert_eq!(text_of(&change, "summary"), "Add the orders");
        assert!(!change.contains_key("recordedBy"));
        assert_eq!(recorded_by(Some(&doc! { "email": "p@x.y" }), &doc! { "email": "a@x.y" }), "p@x.y");
        assert_eq!(recorded_by(None, &doc! { "email": "a@x.y" }), "a@x.y");
        assert!(is_made(Some(&doc! { "status": "APPLIED" })) && !is_made(Some(&doc! { "status": "FAILED" })));
        assert!(!is_made(None));
    }
}
