//! The migration scripts of the accounts run now (`executeDataMigrationScriptInternal`) : after a deployment pulled
//! new ones, and from the page Database Migration.

use std::sync::Arc;

use bson::oid::ObjectId;
use bson::{Bson, Document, doc};
use futures_util::TryStreamExt as _;

use crate::app::{App, collection};
use crate::error::{Outcome, Thrown};

/// The collection of the migration scripts.
pub const MIGRATIONS: &str = "am_database_migrations";

fn collection_of(app: &App, name: &str) -> am_internal_db::Collection<Document> {
    app.meta.database().collection::<Document>(name)
}

fn db_error(error: am_internal_db::Error) -> Thrown {
    crate::engine::mongo::exception(error)
}

/// An error of JavaScript with this message.
fn error(message: impl Into<String>) -> Thrown {
    let message = message.into();
    let mut exception = crate::error::Exception::new(message.clone());
    exception.stack = Some(format!("Error: {message}"));
    Thrown::from(exception)
}

/// Runs migration scripts in the order of their `order` (`executeDataMigrationScriptInternal`), each in the
/// sandbox of its account, and notes on the account that it ran.
///
/// # Errors
///
/// When MongoDB fails. What the scripts throw is added to `errors`.
pub async fn run_migration_scripts(app: &Arc<App>, ids: &[ObjectId], errors: &mut Vec<Document>) -> Outcome<()> {
    let scripts: Vec<Document> = collection_of(app, MIGRATIONS)
        .find(doc! { "_id": { "$in": ids.to_vec() } })
        .sort(doc! { "order": 1 })
        .await
        .map_err(db_error)?
        .try_collect()
        .await
        .map_err(db_error)?;
    for listed in scripts {
        let Ok(id) = listed.get_object_id("_id") else { continue };
        let ran = async {
            let Some(script) =
                collection_of(app, MIGRATIONS).find_one(doc! { "_id": id, "active": true }).await.map_err(db_error)?
            else {
                return Err(error("Cannot read properties of null (reading 'user')"));
            };
            let owner = script.get("user").cloned().unwrap_or(Bson::Undefined);
            let Some(user) = collection_of(app, collection::USERS)
                .find_one(doc! { "_id": owner.clone(), "active": true })
                .await
                .map_err(db_error)?
            else {
                return Err(error("Cannot read properties of null (reading '_id')"));
            };
            let (run, timeout_ms) = migration_run(app, &script);
            let mut exchange = crate::code::Exchange {
                req: doc! { "body": {}, "params": {}, "query": {} },
                res: Document::new(),
                ..crate::code::Exchange::default()
            };
            crate::code::run(app, "MIGRATION_SCRIPT", &user, &[run], &mut exchange, timeout_ms).await?;
            // The scripts which ran are noted on the account, by their names.
            let mut executed = user.get_document("executedMigrationScripts").cloned().unwrap_or_default();
            executed.insert(script.get_str("name").unwrap_or_default(), true);
            let mut set = doc! { "_id": user.get("_id").cloned().unwrap_or(Bson::Undefined), "executedMigrationScripts": executed };
            set.insert("updatedAt", bson::DateTime::now());
            let update = doc! { "$setOnInsert": { "createdAt": bson::DateTime::now() }, "$set": set };
            collection_of(app, collection::USERS).update_one(doc! { "_id": owner }, update).await.map_err(db_error)?;
            crate::sites::written(app, collection::USERS).await;
            Ok(())
        };
        match ran.await {
            Ok(()) => {}
            Err(Thrown::Errors(found)) => errors.extend(found),
            Err(thrown) => errors.push(as_error_document(&thrown)),
        }
    }
    Ok(())
}

/// A migration script as it runs : its code, on the runtime it names, and the milliseconds it may take (`dbMigrationTimeoutInMinutes`, else ten minutes).
fn migration_run(app: &App, script: &Document) -> (crate::code::CodeToRun, u64) {
    let run = crate::code::CodeToRun {
        code: am_sandbox::Code {
            api_category: "MIGRATION_SCRIPT".to_owned(),
            code: script.get_str("dbMigrationScriptCodeJS").unwrap_or_default().to_owned(),
            hash: None,
            source_map: script.get_str("dbMigrationScriptCodeMap").ok().map(str::to_owned),
            kind: None,
            name: None,
            source_file: None,
            do_not_return_on_output: false,
        },
        native: Bson::Boolean(false),
        ..crate::code::CodeToRun::default()
    }
    .written_in(script);
    (run, crate::code::Timed::MigrationScript.timeout_ms(app, script))
}

/// What was thrown, as an error of an answer.
pub(crate) fn as_error_document(thrown: &Thrown) -> Document {
    match thrown {
        Thrown::Errors(errors) => errors.first().cloned().unwrap_or_default(),
        other => doc! { "message": crate::system::indexes::said(other) },
    }
}
