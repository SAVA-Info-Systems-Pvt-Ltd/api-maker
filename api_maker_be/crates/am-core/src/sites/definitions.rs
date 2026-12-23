//! What was kept of the answers of an account goes when something changes they are made with : the schema, the hooks or the
//! settings of a table, a custom API, the code the APIs of the account share, an instance.
//!
//! The key of an answer names the definitions its request knows ([`crate::cache::key_of_table`]) : from the moment on a server
//! knows a new one, whoever saved it, it looks for another answer. The rest is told here, after every save : the answers which
//! hold rows of a table whose definition changed (`deep`), the custom APIs which name that table, whatever the code can say
//! which nobody reads before it runs.
//!
//! All of it is told once more a while later ([`crate::cache::Answers::tell_twice`]) : another server can have had the old
//! definition for a moment longer, and kept an answer made with it.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use am_value::js::value::to_text;
use bson::oid::ObjectId;
use bson::{Bson, Document, doc};

use super::generic::{Call, Operation, Origin};
use super::id_of;
use super::models::Model;
use super::reach::Reach;
use crate::app::{App, collection};
use crate::cache::Place;
use crate::consts::text;
use crate::error::Outcome;
use crate::git::kinds::SyncType;
use crate::system::SystemApi;

/// What changed of what an account defines.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Defined {
    /// Tables, each by the names the account has for its instance, its database and itself. Without its own name it is every
    /// table of the database, without the one of its database every table of the instance.
    pub(crate) tables: BTreeSet<[String; 3]>,
    /// Custom APIs, by their ids.
    pub(crate) custom_apis: BTreeSet<String>,
    /// System APIs, by their ids.
    pub(crate) system_apis: BTreeSet<String>,
    /// Databases whose kept answers are looked for in Redis, which is rid of them (nobody is given one any more), by the names
    /// of their instances and their own. Without its own name it is every database of the instance.
    swept: BTreeSet<[String; 2]>,
    /// Code which every API with code can use : utility classes, events, the initializers of a sandbox.
    shared_code: bool,
    /// Anything can have changed.
    pub(crate) everything: bool,
}

impl Defined {
    /// Something of a table : of every one of its database, of its instance, when the names say no more.
    pub(crate) fn of_table(instance: &str, database: &str, table: &str) -> Self {
        let mut defined = Self::default();
        defined.table(instance, database, table);
        defined
    }

    fn everything() -> Self {
        Self { everything: true, ..Self::default() }
    }

    fn table(&mut self, instance: &str, database: &str, table: &str) {
        // (The settings of a whole database are the ones of each of its tables.)
        let instance = instance.trim();
        let table = if table == text::DATABASE_SETTINGS { "" } else { table };
        if instance.is_empty() {
            return;
        }
        self.tables.insert([instance, database, table].map(str::to_owned));
        if table.is_empty() {
            self.swept.insert([instance, database].map(str::to_owned));
        }
    }

    /// Notes what a document of a model says something about.
    fn note(&mut self, model: Model, document: &Document) {
        let text = |field: &str| document.get_str(field).unwrap_or_default();
        let id = |field: &str| document.get(field).map(to_text).unwrap_or_default();
        match model {
            Model::Instances => self.table(text("name"), "", ""),
            Model::InstanceHooks
            | Model::DatabaseHooks
            | Model::CollectionHooks
            | Model::InstanceApiHooks
            | Model::InstanceApiSettings
            | Model::Schemas => {
                self.table(text("instanceName"), text("databaseName"), text("collectionName"));
                if model == Model::Schemas {
                    self.system_apis.insert(SystemApi::IsValidDataForTable.id().to_owned());
                }
            }
            Model::SystemApiHooks | Model::SystemApiSettings => {
                self.system_apis.insert(id("apiId"));
            }
            Model::CustomApis => {
                self.custom_apis.insert(id("_id"));
                self.system_apis.insert(SystemApi::IsValidDataForCustomApi.id().to_owned());
            }
            Model::UtilityClasses | Model::AmEvents | Model::ProcessInitializers => self.shared_code = true,
            Model::Secrets => self.everything = true,
            _ => {}
        }
    }

    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// What a call of a route changed of what accounts define, by account.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Changed {
    accounts: BTreeMap<ObjectId, Defined>,
    /// Of every account.
    everybody: bool,
}

impl Changed {
    /// What a route which worked changed (`answer` : what it gave). What is read from files (a pull of git, the local client, the
    /// folder of a project, a change of the Git page taken back) is saved item by item, and is told once, at its end
    /// ([`everything_changed`], [`parts_saved`]).
    pub(crate) fn by(call: &Call, answer: &Document) -> Self {
        let mut changed = Self::default();
        if call.origin == Origin::GitPull || !defines(call.model) {
            return changed;
        }
        let data = answer.get("data");
        let old = call.old.as_ref();
        match call.operation {
            Operation::Create => {
                let made = match data {
                    Some(Bson::Array(items)) => items.iter().filter_map(Bson::as_document).collect(),
                    Some(Bson::Document(item)) => vec![item],
                    _ => Vec::new(),
                };
                made.into_iter().for_each(|item| changed.note(call.model, item, None));
                // (Of an instance which is new nothing is kept, but what was asked of it before it was there.)
                if call.model == Model::Instances {
                    changed.accounts.values_mut().for_each(|defined| defined.swept.clear());
                }
            }
            // As it was and as it is : it can be about another table now.
            Operation::Change | Operation::Replace => {
                let Some(old) = old else { return changed };
                changed.note(call.model, old, None);
                let body = call.body_document().cloned().unwrap_or_default();
                let mut new = old.clone();
                if call.operation == Operation::Replace {
                    let kept = |field: &str| Some((field.to_owned(), old.get(field)?.clone()));
                    new = ["_id", "user"].into_iter().filter_map(kept).collect();
                } else if call.query.contains_key("select") && body.keys().any(|field| field.contains(['.', '$'])) {
                    // (A field which is named by its path is read from the whole document, which nobody has here.)
                    let account = id_of(old.get(owner_field(call.model)));
                    account.map(|account| changed.accounts.insert(account, Defined::everything()));
                    return changed;
                }
                new.extend(body);
                if call.operation == Operation::Change {
                    new.extend(data.and_then(Bson::as_document).cloned().unwrap_or_default());
                }
                changed.note(call.model, &new, Some(old));
            }
            Operation::Remove => {
                if let Some(removed) = old.or_else(|| data.and_then(Bson::as_document)) {
                    changed.note(call.model, removed, None);
                }
            }
            // (Nobody knows which ones went.)
            Operation::RemoveMany => {
                let named = || call.body_document().and_then(|filter| id_of(filter.get("user")));
                let account = match call.reach {
                    Reach::Account(account) => Some(account),
                    Reach::Everything => named(),
                };
                match account {
                    Some(account) => drop(changed.accounts.insert(account, Defined::everything())),
                    None => changed.everybody = true,
                }
            }
            _ => {}
        }
        changed
    }

    /// Notes a document : of a change, `before` is what it was.
    pub(crate) fn note(&mut self, model: Model, document: &Document, before: Option<&Document>) {
        let Some(account) = id_of(document.get(owner_field(model))) else { return };
        let mut defined = Defined::default();
        if model == Model::Users {
            defined.note_account(before, document);
        } else {
            defined.note(model, document);
        }
        if defined.is_empty() {
            return;
        }
        let known = self.accounts.entry(account).or_default();
        known.tables.append(&mut defined.tables);
        known.custom_apis.append(&mut defined.custom_apis);
        known.system_apis.append(&mut defined.system_apis);
        known.swept.append(&mut defined.swept);
        known.shared_code |= defined.shared_code;
        known.everything |= defined.everything;
    }

    /// Tells it.
    pub(crate) async fn tell(self, app: &App) {
        if self.everybody {
            let people = app.find(collection::USERS, doc! { "userType": "ADMIN" }).await;
            for account in people.iter().flat_map(|people| people.iter()).filter_map(|person| id_of(person.get("_id")))
            {
                tell(app, account, Defined::everything()).await;
            }
        }
        for (account, defined) in self.accounts {
            tell(app, account, defined).await;
        }
    }
}

impl Defined {
    /// Notes what the document of an account says : what its code runs with.
    fn note_account(&mut self, before: Option<&Document>, now: &Document) {
        let Some(before) = before else { return };
        let of = |account: &Document, name: &str| {
            account.get_document("settings").ok().and_then(|settings| settings.get(name)).cloned()
        };
        let (sandbox, languages) = ("sandbox", "nativeLanguages");
        self.shared_code |= of(before, languages) != of(now, languages)
            || crate::sandbox_env::makes_sandboxes_anew(of(before, sandbox).as_ref(), of(now, sandbox).as_ref());
    }
}

/// The field of the documents of a model which says whose they are.
fn owner_field(model: Model) -> &'static str {
    if model == Model::Users { "_id" } else { "user" }
}

/// Whether the documents of a model say anything about the answers of the APIs of their account.
fn defines(model: Model) -> bool {
    matches!(
        model,
        Model::Instances
            | Model::InstanceHooks
            | Model::DatabaseHooks
            | Model::CollectionHooks
            | Model::InstanceApiHooks
            | Model::InstanceApiSettings
            | Model::Schemas
            | Model::SystemApiHooks
            | Model::SystemApiSettings
            | Model::CustomApis
            | Model::UtilityClasses
            | Model::AmEvents
            | Model::ProcessInitializers
            | Model::Secrets
            | Model::Users
    )
}

/// Many things an account defines were saved at once.
pub(crate) async fn everything_changed(app: &App, account: ObjectId) {
    tell(app, account, Defined::everything()).await;
}

/// Items of these parts of the repository of an account were saved from files, each as a pull saves it : some of them, or
/// all.
pub(crate) async fn parts_saved(app: &App, account: &Document, parts: impl IntoIterator<Item = SyncType>) {
    let Some(account) = id_of(account.get("_id")) else { return };
    if parts.into_iter().filter_map(crate::git::model_of).any(defines) {
        everything_changed(app, account).await;
    }
}

/// Something an account defines changed : what was kept of what is made with it goes. What fails here is logged : what was
/// saved stays saved.
pub(crate) async fn tell(app: &App, account: ObjectId, mut defined: Defined) {
    if !app.answers.is_configured() {
        return;
    }
    let told = async {
        let found = app.find_one(collection::USERS, doc! { "_id": account }).await?;
        // (What was kept for an account which is not there any more went with it.)
        let Some(account) = found else { return Ok(()) };
        if defined.shared_code && !defined.everything {
            with_code(app, &account, &mut defined).await?;
        }
        if defined.everything {
            of_apis(app, &account, &mut defined).await?;
        }
        let common = crate::instance::context::of_account(app, Arc::clone(&account)).await?;
        app.answers.tell_twice(crate::instance::written::made_with(app, &common, &defined).await).await;
        // (The ones of a table and of an API went from Redis by their names.)
        let id = account.get("_id").map(to_text).unwrap_or_default();
        for [instance, database] in &defined.swept {
            let start = Place::new(&id, instance).key(database, "");
            app.answers.remove(&format!("{start}:*")).await;
        }
        Outcome::Ok(())
    };
    if let Err(thrown) = told.await {
        tracing::error!(?thrown, "the answers which are made with a definition of an account could not be dropped");
    }
}

/// Adds the APIs of an account which run code to what changed : its custom APIs, and whatever has hooks. (Nobody looks for the
/// answers of these in Redis : as many databases can have hooks as there are.)
async fn with_code(app: &App, account: &Document, defined: &mut Defined) -> Outcome<()> {
    let user = account.get_object_id("_id").ok();
    let swept = std::mem::take(&mut defined.swept);
    custom_apis(app, user, defined).await?;
    for (name, model) in [
        (collection::INSTANCE_HOOKS, Model::InstanceHooks),
        (collection::DATABASE_HOOKS, Model::DatabaseHooks),
        (collection::COLLECTION_HOOKS, Model::CollectionHooks),
        (collection::INSTANCE_API_HOOKS, Model::InstanceApiHooks),
        (collection::SYSTEM_API_HOOKS, Model::SystemApiHooks),
    ] {
        for hooks in app.find(name, doc! { "user": user }).await?.iter() {
            defined.note(model, hooks);
        }
    }
    defined.swept = swept;
    Ok(())
}

/// Adds every custom API and every system API whose answers are kept.
async fn of_apis(app: &App, account: &Document, defined: &mut Defined) -> Outcome<()> {
    let user = account.get_object_id("_id").ok();
    custom_apis(app, user, defined).await?;
    let settings = app.find(collection::SYSTEM_API_SETTINGS, doc! { "enableCaching": true, "user": user }).await?;
    settings.iter().for_each(|settings| defined.note(Model::SystemApiSettings, settings));
    Ok(())
}

async fn custom_apis(app: &App, user: Option<ObjectId>, defined: &mut Defined) -> Outcome<()> {
    let kept = app.find(collection::CUSTOM_APIS, doc! { "enableCaching": true, "user": user }).await?;
    kept.iter().for_each(|api| defined.note(Model::CustomApis, api));
    Ok(())
}

#[cfg(test)]
#[path = "definitions_tests.rs"]
mod tests;
