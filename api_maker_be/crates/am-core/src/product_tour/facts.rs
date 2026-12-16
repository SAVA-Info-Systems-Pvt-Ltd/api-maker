//! What is true of an account, for the steps of the tour : a step which already holds ticks itself, and later steps use
//! what the person has. Everything comes from the meta database, so a database of the person which is down does not
//! slow the dialog.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};
use futures_util::TryStreamExt as _;

use super::sample::{self, Found, SAMPLE_CONNECTION_PATH, State};
use crate::app::App;
use crate::error::Thrown;
use crate::sites::generic;
use crate::sites::models::Model;

/// The most tables listed : the pick needs one, and a dropdown a few.
const MOST_TABLES: usize = 50;

/// What the facts count, under their name in the answer : how many an account has, and how many of those are sample.
const COUNTED: [(&str, &[Model]); 11] = [
    ("customApis", &[Model::CustomApis]),
    (
        "hooks",
        &[
            Model::InstanceHooks,
            Model::DatabaseHooks,
            Model::CollectionHooks,
            Model::InstanceApiHooks,
            Model::SystemApiHooks,
        ],
    ),
    ("events", &[Model::AmEvents]),
    ("schedulers", &[Model::Schedulers]),
    ("webSocketEvents", &[Model::WebSocketEvents]),
    ("utilityClasses", &[Model::UtilityClasses]),
    ("groups", &[Model::Groups]),
    ("apiUsers", &[Model::ApiUsers]),
    ("authProviders", &[Model::TokenGenerators]),
    ("migrations", &[Model::DatabasesMigrations]),
    ("testCases", &[Model::AmTestCases]),
];

/// How many documents of a model an account has.
async fn count_of(app: &App, model: Model, user: &Bson) -> Result<u64, Thrown> {
    let filter = generic::cast_filter(model, &doc! { "user": user.clone() })?;
    generic::documents(app, model)
        .await
        .count_documents(filter)
        .await
        .map_err(|error| Thrown::exception(error.to_string()))
}

fn number(count: usize) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}

/// How many of a kind the account has, and how many of those came with the sample data.
fn counted(total: u64, sample: usize) -> Document {
    let total = i64::try_from(total).unwrap_or(i64::MAX);
    doc! { "own": (total - number(sample)).max(0), "sample": number(sample) }
}

/// Whether an instance is the sample one : its name can be reused, so its connection decides too.
fn is_sample_instance(instance: &Document, found: &[Found]) -> bool {
    let name = instance.get_str("name").unwrap_or_default();
    instance.get_str("connectionString").ok() == Some(SAMPLE_CONNECTION_PATH)
        && found.iter().any(|item| item.model == Model::Instances && item.name == name)
}

/// The instances of an account, without what holds their secrets.
async fn instances_of(app: &App, user: &Bson, found: &[Found]) -> Result<Vec<Bson>, Thrown> {
    let filter = generic::cast_filter(Model::Instances, &doc! { "user": user.clone() })?;
    let projection = doc! { "name": 1, "type": 1, "connectionString": 1 };
    let instances: Vec<Document> = generic::documents(app, Model::Instances)
        .await
        .find(filter)
        .projection(projection)
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?
        .try_collect()
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    Ok(instances
        .iter()
        .map(|instance| {
            Bson::Document(doc! {
                "id": instance.get("_id").map(to_text).unwrap_or_default(),
                "name": instance.get_str("name").unwrap_or_default(),
                "type": instance.get_str("type").unwrap_or_default(),
                "sample": is_sample_instance(instance, found),
            })
        })
        .collect())
}

/// The tables with schemas of an account, its own ones first, for the pick : how many it has of its own, and how many
/// are tour data (`tour`), which are no table of its own.
async fn tables_of(app: &App, user: &Bson, found: &[Found]) -> Result<(Vec<Bson>, usize, usize), Thrown> {
    let filter = generic::cast_filter(Model::Schemas, &doc! { "user": user.clone() })?;
    // A relation of a schema names the column of another table : the database looks, so the code stays where it is.
    let code = doc! { "$ifNull": ["$propertiesCode", ""] };
    let has_relation = doc! { "$regexMatch": { "input": code.clone(), "regex": "\\bcolumn\\s*:" } };
    // Tour data says so in a line of its code (`tour_data::kinds::MARK`).
    let mark = format!("^{}", super::tour_data::MARK_START);
    let is_tour = doc! { "$regexMatch": { "input": code, "regex": mark, "options": "m" } };
    let project =
        doc! { "instanceName": 1, "databaseName": 1, "collectionName": 1, "relations": has_relation, "tour": is_tour };
    let schemas: Vec<Document> = generic::documents(app, Model::Schemas)
        .await
        .aggregate(vec![doc! { "$match": filter }, doc! { "$project": project }])
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?
        .try_collect()
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    let sample_names: Vec<&str> =
        found.iter().filter(|item| item.model == Model::Schemas).map(|item| item.name.as_str()).collect();
    let mut tables: Vec<(bool, Document)> = schemas
        .iter()
        .map(|schema| {
            let text = |name: &str| schema.get_str(name).unwrap_or_default();
            let (instance, database, table) = (text("instanceName"), text("databaseName"), text("collectionName"));
            let sample = sample_names.contains(&format!("{instance} / {database} / {table}").as_str());
            let relations = schema.get_bool("relations").unwrap_or(false);
            let tour = schema.get_bool("tour").unwrap_or(false);
            let listed = doc! {
                "instance": instance, "database": database, "table": table, "sample": sample, "relations": relations,
                "tour": tour,
            };
            (sample, listed)
        })
        .collect();
    tables.sort_by_key(|(sample, _)| *sample);
    let is_tour = |table: &Document| table.get_bool("tour").unwrap_or(false);
    let own = tables.iter().filter(|(sample, table)| !*sample && !is_tour(table)).count();
    let tour = tables.iter().filter(|(_, table)| is_tour(table)).count();
    Ok((tables.into_iter().take(MOST_TABLES).map(|(_, table)| Bson::Document(table)).collect(), own, tour))
}

/// The API user every account starts with : the tour gets a token with it.
const DEFAULT_API_USER: &str = "default";

/// The default API user of an account and its password : whether it is there, the key of the default secret its
/// password is read from, and whether that key holds one. The password itself never leaves the server.
async fn api_password_of(app: &App, user: &Bson) -> Result<Document, Thrown> {
    let filter = generic::cast_filter(Model::ApiUsers, &doc! { "user": user.clone(), "username": DEFAULT_API_USER })?;
    let found = generic::documents(app, Model::ApiUsers)
        .await
        .find_one(filter)
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    let Some(api_user) = found else {
        return Ok(doc! { "user": false, "path": "", "set": false });
    };
    let path = api_user.get("apiUserPasswordPath").filter(|path| is_truthy(path)).map(to_text).unwrap_or_default();
    // The same reading as the token route : a key the secret lacks, or an empty one, is no password.
    let set = crate::system::token::password_of(app, &api_user).await.is_ok_and(|password| is_truthy(&password));
    Ok(doc! { "user": true, "path": path, "set": set })
}

/// The items of the sample data of a model which are still on the account and go on a clean start.
fn sample_count(found: &[Found], models: &[Model]) -> usize {
    found.iter().filter(|item| models.contains(&item.model) && !matches!(item.state, State::Kept(_))).count()
}

/// What is true of an account.
///
/// # Errors
///
/// What the database says.
pub async fn of(app: &Arc<App>, user: &Document) -> Result<Document, Thrown> {
    let id = user.get("_id").map_or(Bson::Undefined, |id| Bson::String(to_text(id)));
    let found = sample::found_on(app, user).await?;
    let instances = instances_of(app, &id, &found).await?;
    let (tables, own_tables, tour_tables) = tables_of(app, &id, &found).await?;
    let mut counts = Document::new();
    counts.insert(
        "tables",
        doc! {
            "own": number(own_tables),
            "sample": number(sample_count(&found, &[Model::Schemas])),
            "tour": number(tour_tables),
        },
    );
    for (name, models) in COUNTED {
        let mut total = 0;
        for model in models {
            total += count_of(app, *model, &id).await?;
        }
        counts.insert(name, counted(total, sample_count(&found, models)));
    }
    let websites = app.meta.database().collection::<Document>(crate::ssr::store::WEBSITES);
    let websites = websites
        .count_documents(doc! { "user": user.get("_id").cloned().unwrap_or(Bson::Null) })
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    counts.insert("websites", counted(websites, 0));
    counts.insert("securityReports", counted(count_of(app, Model::AmSecurityReports, &id).await?, 0));
    let developers = generic::cast_filter(Model::Users, &doc! { "user": id.clone() })?;
    let developers = generic::documents(app, Model::Users)
        .await
        .count_documents(developers)
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    counts.insert("developers", counted(developers, 0));
    Ok(doc! {
        "launchpad": crate::local_run::started_by_launchpad(app),
        "instances": instances,
        "tables": tables,
        "counts": counts,
        "gitConnected": user.get("gitUrlWithCredentials").is_some_and(is_truthy),
        "sampleItems": number(sample::removable(&found)),
        "apiPassword": api_password_of(app, &id).await?,
        "tourData": super::tour_data::found_on(app, &id)
            .await?
            .iter()
            .map(|group| Bson::Document(group.to_document()))
            .collect::<Vec<_>>(),
    })
}
