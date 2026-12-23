//! The pages of the migration recorder of the admin panel :
//! `POST /api/sites/instances/:apiPath/migration-recorder/<name>`.
//!
//! - `scripts` : the migration scripts of the account a change can go into, each with its recorded changes counted.
//! - `changes` : the changes of a script, each with what became of it on this installation.
//! - `create` : a new script with no change yet (`{ name, label }`).
//! - `remove-change` : a change taken out of a script (`{ script, id }`) : the other servers do not make it.
//! - `mark` : changes taken as made here, or not (`{ ids, made }`) : for a change a person made by hand.
//! - `record` : a change the panel made through a page which does not record by itself (a database made, an index made
//!   or removed) : `{ record, change }`, sent once the change is made.

use std::sync::Arc;

use am_value::js::value::{is_truthy, to_text};
use bson::{Bson, Document, doc};
use futures_util::TryStreamExt as _;

use am_ddl::Kind;

use super::record::{self, Asked, DEFAULT_LABEL, name_problem};
use super::{Operation, how, script, status, text_of};
use crate::app::{App, collection};
use crate::error::Thrown;

/// A page of the recorder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Name {
    /// The scripts a change can go into.
    Scripts,
    /// The changes of a script, with what became of each here.
    Changes,
    /// A new script.
    Create,
    /// A change taken out of a script.
    RemoveChange,
    /// Changes taken as made here, or not.
    Mark,
    /// A change made by a page which does not record by itself.
    Record,
}

impl Name {
    /// Every page, by the last part of its path.
    pub const ALL: [(&'static str, Self); 6] = [
        ("scripts", Self::Scripts),
        ("changes", Self::Changes),
        ("create", Self::Create),
        ("remove-change", Self::RemoveChange),
        ("mark", Self::Mark),
        ("record", Self::Record),
    ];
}

/// What the panel records itself, once the page which made the change answered : the changes whose page knows no
/// statements (a database is written again for each server, an index is made the way `createIndexes` makes one).
const RECORDED_BY_THE_PANEL: [Operation; 3] = [Operation::CreateDatabase, Operation::CreateIndex, Operation::DropIndex];

/// An error of a page, in words for the person.
fn refused(message: impl Into<String>, code: i32) -> Thrown {
    Thrown::Errors(vec![doc! { "message": message.into(), "code": code }])
}

/// Does what a page asks for the account.
///
/// # Errors
///
/// What keeps the page from doing it, as the errors of the answer.
#[am_boxed::boxed]
pub async fn handle(
    app: &Arc<App>,
    name: Name,
    user: &Arc<Document>,
    person: Option<&Document>,
    body: &Document,
) -> Result<Bson, Thrown> {
    match name {
        Name::Scripts => scripts(app, user).await.map(Bson::Array),
        Name::Changes => changes(app, user, &text_of(body, "script")).await.map(Bson::Document),
        Name::Create => create(app, user, &text_of(body, "name"), &text_of(body, "label")).await.map(Bson::Document),
        Name::RemoveChange => {
            remove_change(app, user, &text_of(body, "script"), &text_of(body, "id")).await.map(Bson::Document)
        }
        Name::Mark => {
            let ids: Vec<String> = body
                .get_array("ids")
                .map(|ids| ids.iter().map(to_text).filter(|id| !id.trim().is_empty()).collect())
                .unwrap_or_default();
            let made = !matches!(body.get("made"), Some(Bson::Boolean(false)));
            mark(app, user, &text_of(body, "script"), &ids, made).await.map(Bson::Document)
        }
        Name::Record => record_made(app, user, person, body).await.map(Bson::Document),
    }
}

/// Records a change the panel made : `{ recorded }` or `{ recordError }`, as the pages which record by themselves
/// answer.
async fn record_made(
    app: &Arc<App>,
    user: &Arc<Document>,
    person: Option<&Document>,
    body: &Document,
) -> Result<Document, Thrown> {
    let Some(asked) = Asked::of(body) else { return Err(refused("Say where the change is recorded : record.", 400)) };
    let mut change = body.get_document("change").cloned().unwrap_or_default();
    let operation = Operation::of(&text_of(&change, "operation"));
    let Some(operation) = operation.filter(|operation| RECORDED_BY_THE_PANEL.contains(operation)) else {
        let names: Vec<&str> = RECORDED_BY_THE_PANEL.iter().map(|operation| operation.name()).collect();
        return Err(refused(
            format!(
                "The panel records {} this way : the other changes are recorded by the page which makes them.",
                names.join(", ")
            ),
            400,
        ));
    };
    let mut answer = Document::new();
    if operation == Operation::CreateDatabase {
        let design = change.get_document("design").cloned().unwrap_or_default();
        if text_of(&change, "database").is_empty() {
            change.insert("database", text_of(&design, "name"));
        }
    }
    let user_id = user.get_object_id("_id").map_err(|_| refused("The account has no id.", 400))?;
    let plain = text_of(&change, "instance");
    let found = crate::sites::instances::active_instance(app, &Bson::String(plain.clone()), user_id).await?;
    let kind = found.as_ref().and_then(|found| Kind::of(found.get_str("type").unwrap_or_default()));
    if found.is_none() {
        return Err(refused(format!("Unable to get instance with name '{plain}'."), 404));
    }
    let by = record::recorded_by(person, user);
    let change = record::completed(change, &asked, kind, &by);
    match record::into_script(app, user, &asked, change).await {
        Ok(recorded) => answer.insert("recorded", recorded.to_document()),
        Err(message) => answer.insert("recordError", message),
    };
    Ok(answer)
}

/// The migration scripts of an account, in their order.
async fn rows(app: &App, user: bson::oid::ObjectId) -> Result<Vec<Document>, Thrown> {
    let scripts = app.meta.database().collection::<Document>(collection::DATABASE_MIGRATIONS);
    let mut rows: Vec<Document> = scripts
        .find(doc! { "user": user })
        .projection(doc! { "name": 1, "label": 1, "order": 1, "active": 1, "codeLanguage": 1, "dbMigrationScriptCode": 1, "updatedAt": 1 })
        .await
        .map_err(crate::engine::mongo::exception)?
        .try_collect()
        .await
        .map_err(crate::engine::mongo::exception)?;
    let order = |row: &Document| row.get("order").map(am_value::js::value::to_number).unwrap_or(0.0);
    rows.sort_by(|a, b| order(a).total_cmp(&order(b)));
    Ok(rows)
}

/// The scripts a change can go into : `[{ _id, name, label, order, active, language, recorder, changes, pending,
/// canRecord, why, executedHere, lastRecordedAt }]`, `pending` the changes this installation has not made.
/// A script in another language than TypeScript, or with no `main` to call the changes from, is listed with why it
/// takes none.
async fn scripts(app: &App, user: &Document) -> Result<Vec<Bson>, Thrown> {
    let user_id = user.get_object_id("_id").map_err(|_| refused("The account has no id.", 400))?;
    let fresh = app
        .find_one(crate::app::collection::USERS, bson::doc! { "_id": user_id, "active": true })
        .await?
        .map_or_else(|| user.clone(), |fresh| Document::clone(&fresh));
    let executed = fresh.get_document("executedMigrationScripts").cloned().unwrap_or_default();
    let rows = rows(app, user_id).await?;
    let parsed_all: Vec<script::Changes> =
        rows.iter().map(|row| script::parse(row.get_str("dbMigrationScriptCode").unwrap_or_default())).collect();
    // What this installation made of every change, read once.
    let ids: Vec<String> =
        parsed_all.iter().flat_map(|parsed| parsed.changes.iter().map(|change| text_of(change, "id"))).collect();
    let runs = record::runs_of(app, user_id, &ids).await?;
    let mut listed = Vec::new();
    for (row, parsed) in rows.iter().zip(parsed_all) {
        let name = text_of(row, "name");
        let code = row.get_str("dbMigrationScriptCode").unwrap_or_default();
        let why = parsed.error.clone().or_else(|| script::refusal(row.get_str("codeLanguage").ok(), code));
        let last = parsed.changes.iter().map(|change| text_of(change, "recordedAt")).max().unwrap_or_default();
        let pending = parsed.changes.iter().filter(|change| !record::is_made(runs.get(&text_of(change, "id")))).count();
        let mut item = doc! {
            "_id": row.get("_id").cloned().unwrap_or(Bson::Null),
            "name": &name,
            "label": row.get("label").cloned().unwrap_or(Bson::Null),
            "order": row.get("order").cloned().unwrap_or(Bson::Null),
            "active": !matches!(row.get("active"), Some(Bson::Boolean(false))),
            "language": row.get_str("codeLanguage").unwrap_or("typescript"),
            "recorder": parsed.has_region,
            "changes": i64::try_from(parsed.changes.len()).unwrap_or(i64::MAX),
            "pending": i64::try_from(pending).unwrap_or(i64::MAX),
            "canRecord": why.is_none(),
            "executedHere": executed.get(&name).is_some_and(is_truthy),
        };
        if let Some(why) = why {
            item.insert("why", why);
        }
        if !last.is_empty() {
            item.insert("lastRecordedAt", last);
        }
        listed.push(Bson::Document(item));
    }
    Ok(listed)
}

/// The script of an account with this name.
async fn script_named(app: &App, user: bson::oid::ObjectId, name: &str) -> Result<Document, Thrown> {
    if name.is_empty() {
        return Err(refused("Name the migration script.", 400));
    }
    let scripts = app.meta.database().collection::<Document>(collection::DATABASE_MIGRATIONS);
    scripts
        .find_one(doc! { "user": user, "name": name })
        .await
        .map_err(crate::engine::mongo::exception)?
        .ok_or_else(|| refused(format!("There is no migration script named \"{name}\"."), 404))
}

/// The changes of a script, each with what became of it here (`here` : `{ status, how, at, millis, error, server }`,
/// or nothing for a change this installation never made), and how many wait to run here.
async fn changes(app: &App, user: &Document, name: &str) -> Result<Document, Thrown> {
    let user_id = user.get_object_id("_id").map_err(|_| refused("The account has no id.", 400))?;
    let row = script_named(app, user_id, name).await?;
    let parsed = script::parse(row.get_str("dbMigrationScriptCode").unwrap_or_default());
    let ids: Vec<String> = parsed.changes.iter().map(|change| text_of(change, "id")).collect();
    let runs = record::runs_of(app, user_id, &ids).await?;
    let mut pending = 0_i64;
    let mut listed = Vec::with_capacity(parsed.changes.len());
    for change in &parsed.changes {
        let mut item = change.clone();
        match runs.get(&text_of(change, "id")) {
            Some(run) => {
                let mut here = doc! {
                    "status": run.get("status").cloned().unwrap_or(Bson::Null),
                    "how": run.get("how").cloned().unwrap_or(Bson::Null),
                    "at": run.get("appliedAt").or_else(|| run.get("updatedAt")).cloned().unwrap_or(Bson::Null),
                    "millis": run.get("millis").cloned().unwrap_or(Bson::Null),
                };
                for key in ["error", "server", "statementsRan"] {
                    if let Some(value) = run.get(key).filter(|value| is_truthy(value)) {
                        here.insert(key, value.clone());
                    }
                }
                if !record::is_made(Some(run)) {
                    pending += 1;
                }
                item.insert("here", here);
            }
            None => {
                pending += 1;
                item.insert("here", Bson::Null);
            }
        }
        listed.push(Bson::Document(item));
    }
    let mut answer = doc! {
        "script": name,
        "scriptId": row.get("_id").cloned().unwrap_or(Bson::Null),
        "label": row.get("label").cloned().unwrap_or(Bson::Null),
        "recorder": parsed.has_region,
        "changes": listed,
        "pending": pending,
    };
    if let Some(error) = parsed.error {
        answer.insert("error", error);
    }
    Ok(answer)
}

/// A new script, holding no change yet : its first change is recorded into it later.
async fn create(app: &Arc<App>, user: &Arc<Document>, name: &str, label: &str) -> Result<Document, Thrown> {
    if let Some(problem) = name_problem(name) {
        return Err(refused(problem, 400));
    }
    let user_id = user.get_object_id("_id").map_err(|_| refused("The account has no id.", 400))?;
    let scripts = app.meta.database().collection::<Document>(collection::DATABASE_MIGRATIONS);
    if scripts
        .find_one(doc! { "user": user_id, "name": name })
        .await
        .map_err(crate::engine::mongo::exception)?
        .is_some()
    {
        return Err(refused(format!("A migration script named \"{name}\" is there already."), 400));
    }
    let highest = rows(app, user_id)
        .await?
        .iter()
        .map(|row| {
            row.get("order").map(am_value::js::value::to_number).filter(|order| order.is_finite()).unwrap_or(0.0)
        })
        .fold(0.0_f64, f64::max);
    let body = doc! {
        "guid": crate::sites::new_guid(),
        "name": name,
        "label": if label.is_empty() { DEFAULT_LABEL } else { label },
        "order": am_value::json5::number_value(highest.floor() + 1.0),
        "dbMigrationScriptCode": script::build(name, &[]),
        "dbMigrationTimeoutInMinutes": record::TIMEOUT_MINUTES,
        "user": user_id.to_hex(),
        "active": true,
    };
    let call = crate::sites::generic::Call::internal(
        crate::sites::models::Model::DatabasesMigrations,
        crate::sites::generic::Operation::Create,
        Bson::Document(body),
    );
    let made = crate::sites::hooks::common::internal(app, call).await?;
    // A script with no change has nothing to run here.
    let set = doc! { format!("executedMigrationScripts.{name}"): true, "updatedAt": bson::DateTime::now() };
    let users = app.meta.database().collection::<Document>(collection::USERS);
    users.update_one(doc! { "_id": user_id }, doc! { "$set": set }).await.map_err(crate::engine::mongo::exception)?;
    crate::sites::written(app, collection::USERS).await;
    Ok(doc! {
        "script": name,
        "scriptId": made.as_document().and_then(|made| made.get("_id")).cloned().unwrap_or(Bson::Null),
        "changes": 0_i64,
    })
}

/// Takes a change out of a script : the servers which did not make it yet never will. What this installation noted of
/// it stays.
async fn remove_change(app: &Arc<App>, user: &Arc<Document>, name: &str, id: &str) -> Result<Document, Thrown> {
    let user_id = user.get_object_id("_id").map_err(|_| refused("The account has no id.", 400))?;
    if id.is_empty() {
        return Err(refused("Name the change to take out.", 400));
    }
    for _ in 0..5 {
        let row = script_named(app, user_id, name).await?;
        let old = row.get_str("dbMigrationScriptCode").unwrap_or_default().to_owned();
        let parsed = script::parse(&old);
        if let Some(error) = parsed.error {
            return Err(refused(error, 400));
        }
        let left: Vec<Document> = parsed.changes.iter().filter(|change| text_of(change, "id") != id).cloned().collect();
        if left.len() == parsed.changes.len() {
            return Err(refused(format!("The script \"{name}\" holds no change \"{id}\"."), 404));
        }
        let Some(code) = script::replace_changes(&old, &left) else {
            return Err(refused("The markers of the recorded changes are gone from the script.", 400));
        };
        let made = crate::sites::hooks::common::compiled(&code).await?;
        let Ok(script_id) = row.get_object_id("_id") else { return Err(refused("The script has no id.", 400)) };
        let scripts = app.meta.database().collection::<Document>(collection::DATABASE_MIGRATIONS);
        let update = doc! {
            "$set": {
                "dbMigrationScriptCode": &code, "dbMigrationScriptCodeJS": &made.code, "dbMigrationScriptCodeMap": &made.map,
                "updatedAt": bson::DateTime::now(),
            },
        };
        let done = scripts
            .update_one(doc! { "_id": script_id, "dbMigrationScriptCode": &old }, update)
            .await
            .map_err(crate::engine::mongo::exception)?;
        if done.matched_count == 0 {
            continue;
        }
        crate::sites::written(app, collection::DATABASE_MIGRATIONS).await;
        return Ok(doc! { "script": name, "changes": i64::try_from(left.len()).unwrap_or(i64::MAX) });
    }
    Err(refused(format!("The migration script \"{name}\" kept changing : try again."), 409))
}

/// Takes changes as made on this installation (a person made them by hand), or not (they run on the next run of their
/// script). The changes are read from the script when it is named : what is noted says what they are.
async fn mark(app: &App, user: &Document, name: &str, ids: &[String], made: bool) -> Result<Document, Thrown> {
    let user_id = user.get_object_id("_id").map_err(|_| refused("The account has no id.", 400))?;
    if ids.is_empty() {
        return Err(refused("Name the changes to mark.", 400));
    }
    if !made {
        let gone = record::forget(app, user_id, ids).await?;
        return Ok(doc! { "marked": i64::try_from(gone).unwrap_or(i64::MAX), "made": false });
    }
    let known: Vec<Document> = if name.is_empty() {
        Vec::new()
    } else {
        script::parse(script_named(app, user_id, name).await?.get_str("dbMigrationScriptCode").unwrap_or_default())
            .changes
    };
    let at = bson::DateTime::now();
    for id in ids {
        let change =
            known.iter().find(|change| &text_of(change, "id") == id).cloned().unwrap_or_else(|| doc! { "id": id });
        record::note(app, user_id, &change, name, how::MARKED, status::APPLIED, 0.0, None, at).await;
    }
    Ok(doc! { "marked": i64::try_from(ids.len()).unwrap_or(i64::MAX), "made": true })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_has_a_name_of_its_own() {
        let names: std::collections::HashSet<&str> = Name::ALL.iter().map(|(name, _)| *name).collect();
        assert_eq!(names.len(), Name::ALL.len());
    }
}
