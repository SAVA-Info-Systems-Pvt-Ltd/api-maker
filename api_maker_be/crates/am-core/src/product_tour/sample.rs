//! The sample data of a new account, found again : listed for the person, and removed in one click.
//!
//! What it is comes from the steps which made it (`assets/sample_data.json`), so a sample item added to them is found
//! here without a word : the steps of a new account, the ones accounts got before a new account had no instance (its
//! instance `mongodb` and what used it), and the steps of a database which holds tour data (the Database Installer
//! makes them with the shop), at the place of that tour data. An item is found by what names it : its name, its path, or its instance, database and table. A
//! renamed item is the person's own and stays. An edited one goes too, and the list says so before the click.
//!
//! An item is removed through the route of its model, as a person removes it, last made first : so the steps of each
//! model run, what is kept of it is forgotten on every server, and nothing is committed. Only API Maker's own documents
//! go : no row of any database of the person is touched.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::to_text;

use crate::app::App;
use crate::error::Thrown;
use crate::sites::generic::{self, Call, Operation, Origin};
use crate::sites::hooks::users::{SamplePlace, database_steps, legacy_steps};
use crate::sites::hooks::{common, sample_steps};
use crate::sites::models::Model;

/// The name of the sample instance, and where its connection string lies. Launchpad can give a real database the same
/// name, so the name alone says nothing.
const SAMPLE_INSTANCE: &str = "mongodb";
pub(super) const SAMPLE_CONNECTION_PATH: &str = "common.connectionString.mongodb";

/// The models which name an instance : what the person made there keeps the instance.
const USES_OF_INSTANCE: [Model; 7] = [
    Model::Schemas,
    Model::InstanceHooks,
    Model::DatabaseHooks,
    Model::CollectionHooks,
    Model::InstanceApiHooks,
    Model::InstanceApiSettings,
    Model::WebSocketEvents,
];

/// What became of an item of the sample data on an account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum State {
    /// As the sample data made it.
    Same,
    /// The person edited it : it is removed too, and named first.
    Changed,
    /// It stays, for the reason given.
    Kept(String),
}

/// An item of the sample data which is on the account.
#[derive(Debug, Clone)]
pub(super) struct Found {
    pub(super) model: Model,
    /// What the panel calls this kind of item.
    pub(super) kind: &'static str,
    /// What the person knows the item by.
    pub(super) name: String,
    pub(super) state: State,
    /// Its id, for the removal.
    id: Bson,
    /// What names it, as its step says.
    key: Document,
}

/// What the panel calls an item of a model.
fn kind_of(model: Model) -> &'static str {
    match model {
        Model::Instances => "Instance",
        Model::Schemas => "Schema",
        Model::TokenGenerators => "Auth provider",
        Model::WebSocketEvents => "WebSocket event",
        Model::CustomApis => "Custom API",
        Model::InstanceHooks => "Instance hook",
        Model::DatabaseHooks => "Database hook",
        Model::CollectionHooks => "Table hook",
        Model::AmEvents => "Event",
        Model::DatabasesMigrations => "Migration script",
        Model::UtilityClasses => "Utility class",
        _ => "Item",
    }
}

/// The text after `name: '` in the basic info of a custom API : what its save takes from it.
fn said_in_basic_info<'a>(info: &'a str, name: &str) -> Option<&'a str> {
    let line = info.lines().find(|line| line.trim_start().starts_with(&format!("{name}:")))?;
    let (_, rest) = line.split_once('\'')?;
    rest.split_once('\'').map(|(text, _)| text)
}

/// What names an item of a model, as a filter of its fields : `None` for a model the sample data has no key for.
fn key_of(model: Model, body: &Document) -> Option<Document> {
    let text = |name: &str| body.get_str(name).ok().map(str::to_owned);
    Some(match model {
        Model::Instances
        | Model::TokenGenerators
        | Model::WebSocketEvents
        | Model::AmEvents
        | Model::DatabasesMigrations
        | Model::UtilityClasses => doc! { "name": text("name")? },
        Model::Schemas | Model::CollectionHooks => doc! {
            "instanceName": text("instanceName")?,
            "databaseName": text("databaseName")?,
            "collectionName": text("collectionName")?,
        },
        Model::DatabaseHooks => doc! { "instanceName": text("instanceName")?, "databaseName": text("databaseName")? },
        Model::InstanceHooks => doc! { "instanceName": text("instanceName")? },
        Model::CustomApis => doc! { "path": said_in_basic_info(body.get_str("functionBasicInfo").ok()?, "path")? },
        _ => return None,
    })
}

/// What the person reads for an item.
fn name_of(model: Model, key: &Document, stored: &Document) -> String {
    let text = |name: &str| stored.get_str(name).unwrap_or_default();
    match model {
        Model::Schemas | Model::CollectionHooks => {
            format!("{} / {} / {}", text("instanceName"), text("databaseName"), text("collectionName"))
        }
        Model::DatabaseHooks => format!("{} / {}", text("instanceName"), text("databaseName")),
        Model::InstanceHooks => text("instanceName").to_owned(),
        _ if !text("name").is_empty() => text("name").to_owned(),
        _ => key.values().map(to_text).collect::<Vec<_>>().join(" / "),
    }
}

/// Every text in a value : what a body said, wherever a save put it (the code of a custom API moves into a version).
fn texts_in(value: &Bson, into: &mut Vec<String>) {
    match value {
        Bson::String(text) => into.push(text.trim().to_owned()),
        Bson::Document(document) => document.values().for_each(|value| texts_in(value, into)),
        Bson::Array(items) => items.iter().for_each(|value| texts_in(value, into)),
        _ => {}
    }
}

/// The lists of an item which say how much the person added to it, with how many it can hold untouched.
fn lists_of(body: &Document) -> impl Iterator<Item = (&'static str, usize)> + '_ {
    ["preHooks", "postHooks", "versions", "eventListeners"]
        .into_iter()
        .map(|name| (name, body.get_array(name).map_or(0, Vec::len)))
}

/// Whether an item is as the sample data made it : every text of its body is still there, a field still says what the
/// body says, every version of its code is the sample's, and nothing was added to its lists. What the sample data leaves
/// to its save (the marks of the ids, the account) says nothing.
fn is_same(body: &Document, stored: &Document) -> bool {
    let mut said = Vec::new();
    for (key, value) in body {
        if key != "user" {
            texts_in(value, &mut said);
        }
    }
    let mut kept = Vec::new();
    texts_in(&Bson::Document(stored.clone()), &mut kept);
    let marked = |text: &str| text.starts_with('\u{0}');
    if !said.iter().filter(|text| !marked(text)).all(|text| kept.contains(text)) {
        return false;
    }
    let same_field = |(key, value): (&String, &Bson)| match (value, stored.get_str(key)) {
        (Bson::String(text), Ok(now)) => marked(text) || text.trim() == now.trim(),
        _ => true,
    };
    if !body.iter().all(same_field) {
        return false;
    }
    let versions = stored.get_array("versions").map(Vec::as_slice).unwrap_or_default();
    let code_of = |version: &Bson| {
        version.as_document().and_then(|version| version.get_str("apiCodeStr").ok().map(str::trim).map(str::to_owned))
    };
    if !versions.iter().filter_map(code_of).all(|code| said.contains(&code)) {
        return false;
    }
    lists_of(body).all(|(name, made)| {
        // A code without versions is saved as its one original version.
        let holds = if name == "versions" { made.max(1) } else { made };
        stored.get_array(name).map_or(0, Vec::len) <= holds
    })
}

/// Why the sample instance stays, when it does : it points at another database now, or something the person made uses
/// it. `sample` holds the ids of the sample items of the account : they leave before it.
async fn kept_instance(app: &App, user: &Bson, stored: &Document, sample: &[Bson]) -> Result<Option<String>, Thrown> {
    if stored.get_str("connectionString").unwrap_or_default() != SAMPLE_CONNECTION_PATH {
        return Ok(Some("It does not point at the sample database any more.".to_owned()));
    }
    for model in USES_OF_INSTANCE {
        let uses = common::of_account(app, model, user).await?;
        let own = uses.iter().find(|used| {
            used.get_str("instanceName").ok() == Some(SAMPLE_INSTANCE)
                && !used.get("_id").is_some_and(|id| sample.contains(id))
        });
        if let Some(own) = own {
            let table = own.get_str("collectionName").or_else(|_| own.get_str("name")).unwrap_or_default();
            let what = if table.is_empty() { kind_of(model).to_owned() } else { format!("{} {table}", kind_of(model)) };
            return Ok(Some(format!("Something you made uses it : {what}.")));
        }
    }
    Ok(None)
}

/// The steps the sample items of an account may come from : the ones of a new account, the ones of the accounts made
/// before it had no instance, and the ones of each database of the account which holds tour data, at its place.
async fn steps_of(app: &App, user: &Bson) -> Result<Vec<Document>, Thrown> {
    let mut steps: Vec<Document> =
        legacy_steps().iter().chain(sample_steps()).filter_map(Bson::as_document).cloned().collect();
    for group in super::tour_data::found_on(app, user).await? {
        let Some(kind) = group.kind else { continue };
        let place = SamplePlace { instance: &group.instance, database: &group.database, kind };
        for step in database_steps().iter().filter_map(Bson::as_document).filter(|step| place.takes(step)) {
            if let Bson::Document(placed) = place.placed(&Bson::Document(step.clone())) {
                steps.extend(with_former_names(placed));
            }
        }
    }
    Ok(steps)
}

/// A step, then the same step under each name its item had before (`formerNames`) : an item the sample data made under
/// an older name is found again as it was made.
fn with_former_names(step: Document) -> Vec<Document> {
    let former: Vec<String> = step
        .get_array("formerNames")
        .map(|names| names.iter().filter_map(Bson::as_str).map(str::to_owned).collect())
        .unwrap_or_default();
    let mut steps = Vec::with_capacity(1 + former.len());
    for name in former {
        let mut before = step.clone();
        if let Ok(body) = before.get_document_mut("body") {
            body.insert("name", name);
            steps.push(before);
        }
    }
    steps.insert(0, step);
    steps
}

/// The sample items which are on the account, in the order the sample data makes them.
pub(super) async fn found_on(app: &App, user: &Document) -> Result<Vec<Found>, Thrown> {
    let id = user.get("_id").map_or(Bson::Undefined, |id| Bson::String(to_text(id)));
    let mut found: Vec<(Found, Document)> = Vec::new();
    let mut models: Vec<(Model, Vec<Document>)> = Vec::new();
    for step in &steps_of(app, &id).await? {
        let Some(model) = Model::of_collection(step.get_str("model").unwrap_or_default()) else { continue };
        let Ok(body) = step.get_document("body") else { continue };
        let Some(key) = key_of(model, body) else { continue };
        // A step made at two places (or kept from before) names one item once.
        if found.iter().any(|(item, _)| item.model == model && item.key == key) {
            continue;
        }
        if !models.iter().any(|(of, _)| *of == model) {
            models.push((model, common::of_account(app, model, &id).await?));
        }
        let Some((_, stored)) = models.iter().find(|(of, _)| *of == model) else { continue };
        let holds = |document: &&Document| key.iter().all(|(name, value)| document.get(name) == Some(value));
        let Some(stored) = stored.iter().find(holds) else { continue };
        let state = if is_same(body, stored) { State::Same } else { State::Changed };
        let item = Found {
            model,
            kind: kind_of(model),
            name: name_of(model, &key, stored),
            state,
            id: stored.get("_id").cloned().unwrap_or(Bson::Null),
            key,
        };
        found.push((item, stored.clone()));
    }
    let ids: Vec<Bson> = found.iter().map(|(item, _)| item.id.clone()).collect();
    let mut items = Vec::with_capacity(found.len());
    for (mut item, stored) in found {
        if item.model == Model::Instances
            && let Some(why) = kept_instance(app, &id, &stored, &ids).await?
        {
            item.state = State::Kept(why);
        }
        items.push(item);
    }
    Ok(items)
}

/// How many sample items a clean start would remove.
pub(super) fn removable(items: &[Found]) -> usize {
    items.iter().filter(|item| !matches!(item.state, State::Kept(_))).count()
}

fn item_of(item: &Found) -> Document {
    let (state, why) = match &item.state {
        State::Same => ("same", Bson::Null),
        State::Changed => ("changed", Bson::Null),
        State::Kept(why) => ("kept", Bson::String(why.clone())),
    };
    doc! {
        "model": item.model.spec().collection,
        "kind": item.kind,
        "name": item.name.as_str(),
        "state": state,
        "why": why,
    }
}

/// The sample items of the account for the card of the panel : what was edited first, then what stays, then the rest.
///
/// # Errors
///
/// What the database says.
pub async fn listed(app: &App, user: &Document) -> Result<Document, Thrown> {
    let mut items = found_on(app, user).await?;
    let rank = |item: &Found| match item.state {
        State::Changed => 0,
        State::Kept(_) => 1,
        State::Same => 2,
    };
    items.sort_by_key(rank);
    let count = |wanted: i32| items.iter().filter(|item| rank(item) == wanted).count();
    let total = |count: usize| i64::try_from(count).unwrap_or(0);
    Ok(doc! {
        "items": items.iter().map(|item| Bson::Document(item_of(item))).collect::<Vec<_>>(),
        "same": total(count(2)),
        "changed": total(count(0)),
        "kept": total(count(1)),
    })
}

/// Removes an item through the route of its model.
async fn remove(app: &Arc<App>, item: &Found) -> Result<(), Thrown> {
    let mut call = Call::new(item.model, Operation::Remove);
    call.id = Some(to_text(&item.id));
    call.origin = Origin::Internal;
    common::internal(app, call).await.map(|_| ())
}

/// Forgets sample scripts which were removed from the account, as an account made without the sample data never knew
/// them.
async fn forget_sample_scripts(app: &App, user: &Document, names: &[String]) -> Result<(), Thrown> {
    let Some(id) = user.get("_id").cloned() else { return Ok(()) };
    if names.is_empty() {
        return Ok(());
    }
    let unset: Document =
        names.iter().map(|name| (format!("executedMigrationScripts.{name}"), Bson::String(String::new()))).collect();
    let set = doc! { "updatedAt": bson::DateTime::now() };
    (generic::documents(app, Model::Users).await.update_one(doc! { "_id": id }, doc! { "$unset": unset, "$set": set }))
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    generic::written(app, Model::Users).await;
    Ok(())
}

/// Removes the sample items of the account, last made first. One which can not be removed is told, the others go.
///
/// # Errors
///
/// What the database says of the account.
pub async fn clean_start(app: &Arc<App>, user: &Document) -> Result<Document, Thrown> {
    let items = found_on(app, user).await?;
    let (mut removed, mut kept, mut failed) = (Vec::new(), Vec::new(), Vec::new());
    let mut scripts = Vec::new();
    for item in items.iter().rev() {
        match &item.state {
            State::Kept(_) => kept.push(Bson::Document(item_of(item))),
            State::Same | State::Changed => match remove(app, item).await {
                Ok(()) => {
                    if item.model == Model::DatabasesMigrations
                        && let Ok(name) = item.key.get_str("name")
                    {
                        scripts.push(name.to_owned());
                    }
                    removed.push(Bson::Document(item_of(item)));
                }
                Err(thrown) => {
                    let mut told = item_of(item);
                    told.insert("why", crate::system::indexes::said(&thrown));
                    tracing::warn!(item = %item.name, ?thrown, "the tour could not remove a sample item");
                    failed.push(Bson::Document(told));
                }
            },
        }
    }
    forget_sample_scripts(app, user, &scripts).await?;
    Ok(doc! { "removed": removed, "kept": kept, "failed": failed })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_of_a_custom_api_is_the_path_of_its_basic_info() {
        let info = "const api = {\n    name: 'S3 Upload',\n    path: '/default/s3-upload',\n};";
        assert_eq!(said_in_basic_info(info, "path"), Some("/default/s3-upload"));
        assert_eq!(said_in_basic_info(info, "name"), Some("S3 Upload"));
        assert_eq!(said_in_basic_info(info, "label"), None);
    }

    /// Every step of the sample data has a key : a new kind of sample item is found, or this test says so. The steps of
    /// a database have theirs at their place.
    #[test]
    fn every_sample_step_can_be_found_again() {
        let place = SamplePlace { instance: "pg_one", database: "app_db", kind: am_ddl::Kind::MongoDb };
        let placed: Vec<Bson> = database_steps().iter().map(|step| place.placed(step)).collect();
        for steps in [sample_steps(), legacy_steps(), placed.as_slice()] {
            assert!(steps.len() > 10);
            every_step_has_its_own_key(steps);
        }
    }

    fn every_step_has_its_own_key(steps: &[Bson]) {
        let mut keys = Vec::new();
        for step in steps.iter().filter_map(Bson::as_document) {
            let label = step.get_str("label").unwrap_or_default();
            let model = Model::of_collection(step.get_str("model").unwrap_or_default());
            let model = model.unwrap_or_else(|| panic!("{label} has no model"));
            let key = key_of(model, step.get_document("body").expect("a body"));
            let key = key.unwrap_or_else(|| panic!("{label} has no key"));
            assert!(!keys.contains(&(model, key.clone())), "{label} has the key of another step");
            keys.push((model, key));
        }
    }

    /// The event of the sample data of a database was named `Shop Counts <instance>` before : an account which got it
    /// then still has it found, as the sample data made it, and removed with the rest.
    #[test]
    fn an_item_made_under_a_former_name_is_found_again() {
        let place = SamplePlace { instance: "postgres", database: "app_db", kind: am_ddl::Kind::PostgreSql };
        let step = database_steps()
            .iter()
            .filter_map(Bson::as_document)
            .find(|step| step.get_str("label").ok() == Some("event:shop-counts"))
            .expect("the event of the sample data of a database");
        let Bson::Document(placed) = place.placed(&Bson::Document(step.clone())) else { panic!("a step") };
        let steps = with_former_names(placed);
        let names: Vec<&str> =
            steps.iter().filter_map(|step| step.get_document("body").ok()?.get_str("name").ok()).collect();
        assert_eq!(names, ["Shop Counts - postgres - tables", "Shop Counts postgres"]);
        // The event as it was made under its former name is the same item, its key is its name.
        let former = steps[1].get_document("body").expect("a body");
        let mut stored = former.clone();
        stored.insert("_id", "abc");
        stored.insert("user", "6c0000000000000000000e01");
        assert!(is_same(former, &stored));
        assert_eq!(key_of(Model::AmEvents, former), Some(doc! { "name": "Shop Counts postgres" }));
        // A step without former names is itself alone.
        let other = doc! { "label": "a", "model": "am_events", "body": { "name": "a" } };
        assert_eq!(with_former_names(other.clone()), vec![other]);
    }

    #[test]
    fn the_sample_instance_is_the_one_accounts_got_before() {
        let instance = legacy_steps()
            .iter()
            .filter_map(Bson::as_document)
            .find(|step| step.get_str("model").ok() == Some(crate::app::collection::INSTANCES))
            .and_then(|step| step.get_document("body").ok())
            .expect("the sample instance");
        assert_eq!(instance.get_str("name").ok(), Some(SAMPLE_INSTANCE));
        assert_eq!(instance.get_str("connectionString").ok(), Some(SAMPLE_CONNECTION_PATH));
    }

    #[test]
    fn an_item_is_the_same_while_its_texts_are_there_and_nothing_was_added() {
        let body = doc! { "name": "a", "code": "  one  ", "preHooks": [{ "hookCode": "x", "_id": "\u{0}objectId" }], "user": "\u{0}user" };
        let stored = doc! { "name": "a", "versions": [{ "apiCodeStr": "one" }], "preHooks": [{ "hookCode": "x", "_id": "abc" }] };
        assert!(is_same(&body, &stored));
        let edited = doc! { "name": "a", "code": "two", "preHooks": [{ "hookCode": "x" }] };
        assert!(!is_same(&body, &edited));
        let added = doc! { "name": "a", "code": "one", "preHooks": [{ "hookCode": "x" }, { "hookCode": "mine" }] };
        assert!(!is_same(&body, &added));
        let versioned = doc! { "name": "a", "code": "one", "preHooks": [{ "hookCode": "x" }], "versions": [{}, {}] };
        assert!(!is_same(&body, &versioned));
        // The panel edits the code in its version : the sample text can stay in the field next to it.
        let in_version = doc! { "name": "a", "code": "one", "preHooks": [{ "hookCode": "x" }], "versions": [{ "apiCodeStr": "mine" }] };
        assert!(!is_same(&body, &in_version));
        // A save of the field alone leaves the sample text in the version.
        let in_field = doc! { "name": "a", "code": "mine", "preHooks": [{ "hookCode": "x" }], "versions": [{ "apiCodeStr": "one" }] };
        assert!(!is_same(&body, &in_field));
    }
}
