//! A scan of an account (`SecurityReportUtils`, the parts with a database) : everything the rules need is read out
//! of the account and of its live databases, the findings are merged with what the user decided earlier, and the
//! report document is saved, then handed to the local client and the pages of the admin panel as its git files.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use am_internal_db::options::ReturnDocument;
use am_value::js::value::{is_truthy, to_text};
use bson::oid::ObjectId;
use bson::{Bson, Document, doc};
use futures_util::TryStreamExt as _;

use super::causes;
use super::combine;
use super::held_secrets;
use super::hook_analyzer::{self, Stored as _};
use super::known;
use super::live_catalog;
use super::render;
use super::report;
use super::report_files;
use super::rules::{self, Snapshot};
use super::{REPORT_FORMAT_VERSION, REPORT_NAME};
use crate::app::{App, collection};
use crate::consts::{InstanceApi, InstanceApiKind};
use crate::error::{Outcome, Thrown};
use crate::system::tables::{Named, request_of_table};

/// How long one instance may take to list its databases and tables before the scan goes on without it.
const LIVE_CATALOG_TIMEOUT: Duration = Duration::from_secs(8);
/// How many tables without a schema get their columns read from the database, the ones the groups reach first.
const LIVE_COLUMNS_LIMIT: usize = 40;
/// The model of the reports.
pub const MODEL: &str = "am_security_reports";

fn documents(app: &App, name: &str) -> am_internal_db::Collection<Document> {
    app.meta.database().collection::<Document>(name)
}

#[expect(clippy::needless_pass_by_value, reason = "it is given to map_err")]
fn db_error(error: am_internal_db::Error) -> Thrown {
    Thrown::exception(error.to_string())
}

/// The rows of a collection of API Maker's own database, read from the database itself (`MR.findFromDB`).
async fn rows(app: &App, name: &str, filter: Document, projection: Option<Document>) -> Outcome<Vec<Document>> {
    let collection = documents(app, name);
    let found = collection.find(filter);
    let found = match projection {
        Some(projection) => found.projection(projection).await,
        None => found.await,
    };
    found.map_err(db_error)?.try_collect().await.map_err(db_error)
}

/// A value as `lean()` with the getters gives it : an id is its text.
fn lean(value: &Bson) -> Bson {
    match value {
        Bson::ObjectId(id) => Bson::String(id.to_hex()),
        other => other.clone(),
    }
}

/// `String(value)`
fn text(document: &Document, name: &str) -> String {
    document.get(name).map(to_text).unwrap_or_else(|| "undefined".to_owned())
}

/// A value as it is, `undefined` when there is none.
fn given(document: &Document, name: &str) -> Bson {
    document.get(name).map_or(Bson::Undefined, lean)
}

/// The report of an account (`getReport`), as it is stored.
///
/// # Errors
///
/// When MongoDB fails.
pub async fn get_report(app: &App, user_id: ObjectId) -> Outcome<Option<Document>> {
    documents(app, MODEL).find_one(doc! { "user": user_id, "name": REPORT_NAME }).await.map_err(db_error)
}

/// The report of an account, created empty (waiting for its first scan) when there is none (`ensureReport`).
///
/// # Errors
///
/// When MongoDB fails, or the report can not be saved.
pub async fn ensure_report(app: &Arc<App>, user_id: ObjectId) -> Outcome<Document> {
    if let Some(existing) = get_report(app, user_id).await? {
        return Ok(existing);
    }
    let body = doc! {
        "name": REPORT_NAME,
        "formatVersion": REPORT_FORMAT_VERSION,
        "findings": [],
        "skipped": {},
        "actionLog": [],
        "history": [],
        "settings": report::effective_settings(None),
        "user": user_id,
        "active": true,
    };
    save_report(app, None, body).await
}

/// Changes the settings of the report without a scan (`updateSettings`) : straight to the document, the settings
/// are local to the server.
///
/// # Errors
///
/// When MongoDB fails.
pub async fn update_settings(app: &Arc<App>, user_id: ObjectId, changes: &Document) -> Outcome<Document> {
    let mut report = ensure_report(app, user_id).await?;
    let settings =
        report::effective_settings(Some(&report::merge_settings(report.get_document("settings").ok(), Some(changes))));
    let id = report.get("_id").cloned().unwrap_or(Bson::Null);
    let set = doc! { "$set": { "settings": settings.clone(), "updatedAt": bson::DateTime::now() } };
    documents(app, MODEL).update_one(doc! { "_id": id }, set).await.map_err(db_error)?;
    crate::sites::written(app, MODEL).await;
    report.insert("settings", settings);
    Ok(report)
}

/// What a scan gives back.
#[derive(Debug, Clone)]
pub struct Scanned {
    /// The report, as saved (the stored one when nothing was saved).
    pub report: Document,
    /// The findings differ from the ones of the stored report.
    pub changed: bool,
    /// The report was saved.
    pub saved: bool,
    /// How long the scan took, in milliseconds.
    pub duration_ms: i64,
}

/// A full scan of the account of `user`, saved as its report (`scanDetailed`). `requested_by` is the author of the
/// scan, `settings` what the request changes of the settings of the report.
///
/// # Errors
///
/// When MongoDB fails, or the report can not be saved.
pub async fn scan(
    app: &Arc<App>,
    user: &Arc<Document>,
    requested_by: &str,
    settings: Option<&Document>,
    extra_records: Vec<Bson>,
    fixed_notes: &Document,
) -> Outcome<Scanned> {
    scan_detailed(app, user, requested_by, settings, extra_records, fixed_notes, false).await
}

/// [`scan`], which saves nothing when `only_if_changed` and the report says what it said (`saveOnlyIfChanged`).
///
/// # Errors
///
/// When MongoDB fails, or the report can not be saved.
pub async fn scan_detailed(
    app: &Arc<App>,
    user: &Arc<Document>,
    requested_by: &str,
    settings: Option<&Document>,
    extra_records: Vec<Bson>,
    fixed_notes: &Document,
    only_if_changed: bool,
) -> Outcome<Scanned> {
    let started = std::time::Instant::now();
    let now = bson::DateTime::now();
    let user_id = user.get_object_id("_id").map_err(|_| Thrown::exception("The account has no id."))?;
    let mut warnings: Vec<String> = Vec::new();
    let mut previous = get_report(app, user_id).await?;
    let scan_settings = report::effective_settings(Some(&report::merge_settings(
        previous.as_ref().and_then(|report| report.get_document("settings").ok()),
        settings,
    )));

    let mut snapshot_document = snapshot(app, user, &scan_settings, &mut warnings).await?;
    snapshot_document.insert("now", now);
    let snapshot = Snapshot::of(&snapshot_document);
    let rules::Evaluated { findings: mut raw, not_followed, sees_all_rows, secrets, databases, purposes } =
        rules::evaluated(&snapshot);
    secrets_elsewhere(app, user_id, &secrets, &mut raw).await;
    let mut skipped =
        previous.as_ref().and_then(|report| report.get_document("skipped").ok()).cloned().unwrap_or_default();
    let mut fixed_notes = std::borrow::Cow::Borrowed(fixed_notes);
    // What is known of a finding goes with it, also when its key is another one than it was.
    let moved = known::moved(&known::Items::of(&snapshot), previous.as_ref(), &skipped, &raw);
    if !moved.is_empty() {
        skipped = known::under_new_keys(&skipped, &moved);
        fixed_notes = std::borrow::Cow::Owned(known::under_new_keys(&fixed_notes, &moved));
        if let Some(previous) = &mut previous {
            known::rename_findings(previous, &moved);
        }
    }
    // What somebody accepted for one database is no word about the other.
    combine::databases(&mut raw, &skipped.keys().cloned().collect(), &purposes);
    // The ones which are told with the finding of another database now are not fixed by that.
    let told_with_another: std::collections::HashSet<String> =
        raw.iter().filter_map(|finding| finding.get_array("alsoKeys").ok()).flatten().map(to_text).collect();
    let mut findings = report::merge_findings(previous.as_ref(), raw, &skipped, now);
    findings.retain(|finding| {
        finding.get_str("status").ok() != Some("FIXED")
            || !finding.get_str("key").is_ok_and(|key| told_with_another.contains(key))
    });
    for finding in &mut findings {
        let key = finding.get_str("key").unwrap_or_default().to_owned();
        if finding.get_str("status").ok() == Some("FIXED")
            && let Some(note) = fixed_notes.get(&key).filter(|note| is_truthy(note))
        {
            finding.insert("statusNote", note.clone());
        }
    }
    let mut summary = report::summary(&findings);
    let history =
        previous.as_ref().and_then(|report| report.get_array("history").ok()).map(Vec::as_slice).unwrap_or_default();
    if let Some(progress) = causes::progress(history, &summary) {
        summary.insert("progress", progress);
    }
    let history = report::push_history(history, &summary, now);
    let mut scope = report::scope(&snapshot, &warnings);
    if !not_followed.is_empty() {
        scope.insert("codeNotFollowed", not_followed);
    }
    if !sees_all_rows.is_empty() {
        scope.insert("seesAllRows", sees_all_rows);
    }
    if !databases.is_empty() {
        scope.insert("databaseList", databases);
    }
    let digest = report::digest(&findings, Some(&scope));
    let changed = previous.as_ref().is_none_or(|report| report.get_str("digest").ok() != Some(digest.as_str()));
    if only_if_changed
        && !changed
        && let Some(previous) = previous
    {
        let duration_ms = i64::try_from(started.elapsed().as_millis()).unwrap_or(i64::MAX);
        return Ok(Scanned { report: previous, changed: false, saved: false, duration_ms });
    }

    let mut log = extra_records;
    log.extend(previous.as_ref().and_then(|report| report.get_array("actionLog").ok()).cloned().unwrap_or_default());
    let duration = i64::try_from(started.elapsed().as_millis()).unwrap_or(i64::MAX);
    let body = doc! {
        "name": REPORT_NAME,
        "formatVersion": REPORT_FORMAT_VERSION,
        "generatedAt": now,
        "generatedBy": requested_by,
        "durationMs": duration,
        "scope": scope,
        "summary": summary,
        "findings": findings.into_iter().map(Bson::Document).collect::<Vec<_>>(),
        "skipped": skipped,
        "actionLog": report::trim_action_log(&log),
        "history": history,
        "settings": scan_settings,
        "digest": digest,
        "user": user_id,
        "active": true,
    };
    let report = save_report(app, previous.as_ref(), body).await?;
    let duration_ms = i64::try_from(started.elapsed().as_millis()).unwrap_or(i64::MAX);
    Ok(Scanned { report, changed, saved: true, duration_ms })
}

// ------------------------------------------------------------------------------------------------ saving

/// `undefined` as MongoDB keeps it inside a value of a schema-less path : `null`.
fn stored_form(value: Bson) -> Bson {
    match value {
        Bson::Undefined => Bson::Null,
        Bson::Array(items) => Bson::Array(items.into_iter().map(stored_form).collect()),
        Bson::Document(document) => {
            Bson::Document(document.into_iter().map(|(key, value)| (key, stored_form(value))).collect())
        }
        other => other,
    }
}

/// A body as mongoose saves it : a path which is `undefined` is left out, `undefined` inside a value is `null`.
fn body_to_store(body: Document) -> Document {
    body.into_iter()
        .filter(|(_, value)| !matches!(value, Bson::Undefined))
        .map(|(key, value)| (key, stored_form(value)))
        .collect()
}

fn told(messages: Vec<String>) -> Thrown {
    Thrown::Errors(
        messages
            .into_iter()
            .map(|message| doc! { "message": message, "code": crate::consts::status::BAD_REQUEST })
            .collect(),
    )
}

/// What the check of the model sees : the document as JSON, as the Node.js backend checks it.
fn validated(document: &Document) -> Outcome<()> {
    let as_json =
        am_value::json::parse(&am_value::json::document_to_string(document)).unwrap_or(Bson::Document(Document::new()));
    crate::validation::validate("MongooseAmSecurityReports", &as_json, true).map_err(told)
}

/// Creates or updates the report through the steps of its model (`saveReport`) : the check, the document as
/// mongoose makes it, the write, then the local client and the pages of the admin panel are told. A body which
/// carries findings gets their digest.
///
/// # Errors
///
/// When the body is refused, or MongoDB fails.
pub async fn save_report(app: &Arc<App>, previous: Option<&Document>, body: Document) -> Outcome<Document> {
    let mut body = body;
    if body.contains_key("findings") && !body.get("digest").is_some_and(is_truthy) {
        let findings: Vec<Document> = body
            .get_array("findings")
            .map(|items| items.iter().filter_map(Bson::as_document).cloned().collect())
            .unwrap_or_default();
        let scope = body
            .get_document("scope")
            .ok()
            .or_else(|| previous.and_then(|report| report.get_document("scope").ok()))
            .cloned();
        body.insert("digest", report::digest(&findings, scope.as_ref()));
    }
    let mut body = body_to_store(body);
    let Some(model) = am_models::model(MODEL) else {
        return Err(Thrown::exception("The model of the security reports is not known."));
    };
    let (saved, method) = match previous {
        Some(previous) => {
            let id = previous.get("_id").cloned().unwrap_or(Bson::Null);
            let mut merged = previous.clone();
            if !merged.get("guid").is_some_and(is_truthy) {
                let guid = crate::sites::new_guid();
                body.insert("guid", guid.clone());
                merged.insert("guid", guid);
            }
            merged.extend(body.clone());
            validated(&merged)?;
            let update = crate::sites::with_models(|context| am_models::update(&model, &body, context))
                .map_err(|error| Thrown::exception(error.message()))?;
            let changed = documents(app, MODEL)
                .find_one_and_update(doc! { "_id": id }, update)
                .return_document(ReturnDocument::After)
                .await
                .map_err(db_error)?;
            let Some(changed) = changed else {
                return Err(Thrown::exception("The security report is not there any more."));
            };
            (changed, "PUT")
        }
        None => {
            if !body.get("guid").is_some_and(is_truthy) {
                body.insert("guid", crate::sites::new_guid());
            }
            validated(&body)?;
            let stored =
                match crate::sites::with_models(|context| am_models::create(&model, &Bson::Document(body), context)) {
                    Ok(stored) => stored,
                    Err(am_models::Error::Validation(errors)) => {
                        return Err(Thrown::Errors(
                            errors.answer().into_iter().filter_map(|error| error.as_document().cloned()).collect(),
                        ));
                    }
                    Err(error) => return Err(Thrown::exception(error.message())),
                };
            documents(app, MODEL).insert_one(&stored).await.map_err(db_error)?;
            (am_models::json_of(&model, &stored), "POST")
        }
    };
    crate::sites::written(app, MODEL).await;
    tell_listeners(app, &saved, method).await;
    Ok(saved)
}

/// The files the report is kept as in the repository, from the stored report ([`report_files`]). They are in the folder a
/// commit writes them to (`src/api_security_report/`) : the local client puts them where a pull puts them.
///
/// # Errors
///
/// A value the writer of YAML does not print.
pub fn git_files(stored: &Document) -> Result<Vec<(String, Vec<u8>)>, am_value::yaml::Unsupported> {
    // The row as `lean()` reads it : the ids are texts.
    let row: Document = stored.iter().map(|(key, value)| (key.clone(), lean(value))).collect();
    let folder = crate::git::kinds::SyncType::SecurityReport.folder();
    let dir = format!("{}/{}/{folder}", crate::listeners::REPO, crate::listeners::SRC);
    let mut files: Vec<(String, Vec<u8>)> = report_files::of(&row)?
        .into_iter()
        .map(|(file, content)| (format!("{dir}/{file}"), content.into_bytes()))
        .collect();
    let sorted = crate::sorting::sorted(&Bson::Document(report_files::yaml_row(&row)), None);
    files.push((format!("{dir}/{}", render::REPORT_YAML), am_value::yaml::write(&sorted)?.into_bytes()));
    Ok(files)
}

/// The local client and the tabs of the admin panel of the account get the files of the saved report
/// (`dataModifiedPostHook`).
async fn tell_listeners(app: &App, saved: &Document, method: &str) {
    let Some(user_id) = saved.get("user").map(|user| to_text(&lean(user))) else { return };
    let Ok(files) = git_files(saved) else { return };
    crate::listeners::data_modified(app, &user_id, MODEL, method, &files).await;
}

// ------------------------------------------------------------------------------------------------ the snapshot

/// What a request of an account knows about one database of one of its instances : what connects to it.
fn request_of_database(
    am: &crate::request::Common,
    instance: &Arc<Document>,
    engine: &Arc<dyn crate::engine::Engine>,
    database: &str,
) -> crate::request::AmData {
    let named = Named {
        instance: instance.get_str("name").unwrap_or_default().to_owned(),
        database: database.to_owned(),
        table: String::new(),
    };
    let kind = InstanceApi { kind: InstanceApiKind::GetAll, schema: false };
    request_of_table(am, named, Arc::clone(instance), Arc::clone(engine), kind, None)
}

/// A collection of the snapshot, as the Node.js backend builds it.
#[derive(Debug, Clone)]
struct Found {
    key: String,
    collection: Document,
}

/// The collection a schema describes (`collectionFromSchema`).
fn collection_of_schema(schema: &Document, type_of: &dyn Fn(&str) -> Option<String>) -> Document {
    let instance_name = text(schema, "instanceName");
    let instance_type = type_of(&instance_name);
    let mut columns = Vec::new();
    let mut relations = Vec::new();
    let mut links = Vec::new();
    let mut hashed = Vec::new();
    let mut encrypted = Vec::new();
    let mut required = Vec::new();
    let mut unique = Vec::new();
    let mut types = Document::new();
    let mut more_paths = false;
    if let Ok(properties) = schema.get_document("properties") {
        for (key, property) in properties {
            // A virtual field is no column of the table : it stands for the rows of another table which hold a value of
            // this one (`deep` reads them, the writes save them). It is never an owner, nor a column a hook filters by.
            let described = match property {
                Bson::Array(items) => items.first(),
                other => Some(other),
            };
            if let Some(Bson::Document(field)) = described.filter(|described| is_virtual_field(described)) {
                links.push(Bson::Document(link_of(key, field, true)));
                more_paths = true;
                continue;
            }
            columns.push(Bson::String(key.clone()));
            // An object with columns of its own.
            more_paths |= matches!(described, Some(Bson::Document(below)) if !below.contains_key("__type"));
            let Bson::Document(property) = property else { continue };
            let target = property
                .get("collection")
                .filter(|target| is_truthy(target))
                .or_else(|| property.get("table").filter(|target| is_truthy(target)));
            if let Some(target) = target {
                relations.push(Bson::Document(doc! { "column": key, "targetCollection": target.clone() }));
                links.push(Bson::Document(link_of(key, property, false)));
            }
            let conversions = property.get_document("conversions").ok();
            if conversions.and_then(|conversions| conversions.get("hashing")).is_some_and(is_truthy) {
                hashed.push(Bson::String(key.clone()));
            }
            if conversions.and_then(|conversions| conversions.get("encryption")).is_some_and(is_truthy) {
                encrypted.push(Bson::String(key.clone()));
            }
            if let Ok(kind) = property.get_str("__type") {
                types.insert(key.clone(), kind);
            }
            let validations = property.get_document("validations").ok();
            if validations.and_then(|validations| validations.get("required")).is_some_and(is_truthy) {
                required.push(Bson::String(key.clone()));
            }
            if validations.and_then(|validations| validations.get("unique")).is_some_and(is_truthy) {
                unique.push(Bson::String(key.clone()));
            }
        }
    }
    let calculated = schema
        .get_document("calculated")
        .ok()
        .and_then(|calculated| calculated.get("primaryKey"))
        .filter(|key| is_truthy(key))
        .cloned();
    let primary_key = calculated.unwrap_or_else(|| {
        if instance_type.as_deref() == Some("MONGO_DB") { Bson::String("_id".to_owned()) } else { Bson::Undefined }
    });
    let mut collection = doc! {
        "instanceName": given(schema, "instanceName"),
        "instanceType": instance_type.filter(|kind| !kind.is_empty()).unwrap_or_default(),
        "databaseName": given(schema, "databaseName"),
        "collectionName": given(schema, "collectionName"),
        "columns": columns,
        "primaryKey": primary_key,
        "hasSchema": true,
        "relations": relations,
        "links": links,
        "hashedColumns": hashed,
        "encryptedColumns": encrypted,
        "columnTypes": types,
        "requiredColumns": required,
        "uniqueColumns": unique,
        "fromLiveCatalog": false,
    };
    if more_paths {
        collection.insert("columnPaths", crate::instance::column_paths(schema));
    }
    collection
}

/// Looks for the secrets of the code in everything else of the account the repository holds (the states of the API testing
/// page, the test cases, the settings, the migrations…), and says in their findings where they are : who changes a secret
/// has to change it there too. Nothing is read of an account whose code holds none.
async fn secrets_elsewhere(app: &App, user_id: ObjectId, secrets: &[held_secrets::Found], findings: &mut [Document]) {
    use crate::git::kinds::SyncType;
    if secrets.is_empty() {
        return;
    }
    let mut places: Vec<Vec<String>> = vec![Vec::new(); secrets.len()];
    let parts = SyncType::ALL.into_iter().filter(|part| !matches!(part, SyncType::SecurityReport));
    for (part, model) in parts.filter_map(|part| Some((part, crate::git::model_of(part)?))) {
        let of = model.spec().collection;
        // (What can not be read here is no reason to fail a scan : the finding is there all the same.)
        let filter = if model == crate::sites::models::Model::Users {
            doc! { "_id": user_id }
        } else {
            doc! { "user": user_id }
        };
        let Ok(documents) = app.find(of, filter).await else { continue };
        for document in documents.iter() {
            let id = to_text(&lean(document.get("_id").unwrap_or(&Bson::Null)));
            for (secret, places) in secrets.iter().zip(&mut places) {
                let is_known = secret.held_in.iter().any(|(collection, known)| collection == of && *known == id);
                if is_known || !held_secrets::holds(&Bson::Document(Document::clone(document)), &secret.value) {
                    continue;
                }
                let named = ["name", "username", "collectionName", "apiId", "databaseName", "instanceName"]
                    .iter()
                    .find_map(|name| document.get(name).filter(|value| is_truthy(value)).map(to_text))
                    .unwrap_or(id.clone());
                places.push(format!("{} \"{named}\"", part.name()));
            }
        }
    }
    for (secret, places) in secrets.iter().zip(&places) {
        held_secrets::say_also_in(findings, secret, places);
    }
}

/// Whether a part of a schema describes a virtual field (`isVirtualField`).
fn is_virtual_field(property: &Bson) -> bool {
    matches!(property, Bson::Document(property) if property.get("isVirtualField").is_some_and(is_truthy))
}

/// A field of a schema which links its table to another one : a column which refers to it, or a virtual field whose
/// rows are rows of it. What the schema names of the other table and of the columns comes with it.
fn link_of(field: &str, property: &Document, is_virtual: bool) -> Document {
    let named = |name: &str| property.get(name).filter(|value| is_truthy(value)).map(to_text);
    let mut link = doc! { "field": field, "isVirtual": is_virtual };
    let target = named("collection").or_else(|| named("table"));
    for (key, value) in [
        ("targetCollection", target),
        ("targetInstance", named("instance")),
        ("targetDatabase", named("database")),
        ("column", named("column")),
        ("sourceColumn", named("s_columnVirtualLinker")),
        ("targetColumn", named("t_columnVirtualLinker")),
    ] {
        if let Some(value) = value {
            link.insert(key, value);
        }
    }
    link
}

fn key_of(instance: &str, database: &str, collection: &str) -> String {
    format!("{instance}\u{1}{database}\u{1}{collection}")
}

fn message_of(thrown: &Thrown) -> String {
    crate::system::indexes::said(thrown)
}

/// What a scan reads of an account in API Maker's own database, each list as MongoDB gives it.
struct Read {
    instances: Vec<Document>,
    schemas: Vec<Document>,
    groups: Vec<Document>,
    api_users: Vec<Document>,
    providers: Vec<Document>,
    api_settings: Vec<Document>,
    /// The settings of the system APIs which are in use : who may call each one.
    system_api_settings: Vec<Document>,
    /// The documents which hold pre-hooks, level by level ([`HOOK_LEVELS`]).
    hooks: [Vec<Document>; 4],
    /// Every document of hooks of the account, level by level, the inactive ones too : the folders of the hooks in
    /// git are named among all of them ([`crate::git::hooks::folders`]).
    hooks_all: [Vec<Document>; 4],
    custom_apis: Vec<Document>,
    /// The default secret of the account.
    secret: Option<Arc<Document>>,
    /// The secrets of the account which are in use, for the names in them.
    secrets: Vec<Document>,
    /// The other code of the account : the hooks of the system APIs (every document, the inactive ones too : their
    /// folders in git are named among all of them), the schedulers, the events, the WebSocket events, the utility
    /// classes, the process initializers, the migrations.
    system_api_hooks: Vec<Document>,
    schedulers: Vec<Document>,
    events: Vec<Document>,
    web_socket_events: Vec<Document>,
    utility_classes: Vec<Document>,
    process_initializers: Vec<Document>,
    database_migrations: Vec<Document>,
    /// The code of the test cases of an account with utility classes : which classes only they use.
    test_cases: Vec<Document>,
}

/// The levels pre-hooks are written at, in the order their hooks are listed.
const HOOK_LEVELS: [&str; 4] = ["INSTANCE", "DATABASE", "COLLECTION", "API"];

impl Read {
    /// Everything at once : reads which wait for each other no longer than the longest of them.
    async fn of(app: &App, user_id: ObjectId) -> Outcome<Self> {
        let of_user = doc! { "user": user_id };
        let active = doc! { "user": user_id, "active": true };
        let (
            system_api_hooks,
            schedulers,
            events,
            web_socket_events,
            utility_classes,
            process_initializers,
            database_migrations,
            system_api_settings,
            secrets,
        ) = tokio::join!(
            rows(app, collection::SYSTEM_API_HOOKS, of_user.clone(), None),
            rows(app, collection::SCHEDULERS, active.clone(), None),
            rows(app, collection::EVENTS, active.clone(), None),
            rows(app, collection::WEB_SOCKET_EVENTS, active.clone(), None),
            rows(app, collection::UTILITY_CLASSES, active.clone(), None),
            rows(app, collection::PROCESS_INITIALIZERS, active.clone(), None),
            rows(app, collection::DATABASE_MIGRATIONS, active.clone(), None),
            rows(
                app,
                collection::SYSTEM_API_SETTINGS,
                active.clone(),
                Some(doc! { "apiId": 1, "apiAccessType": 1, "authProviders": 1, "sysApiSettingCode": 1 })
            ),
            rows(app, collection::SECRETS, active.clone(), None),
        );
        let (
            instances,
            schemas,
            groups,
            api_users,
            providers,
            api_settings,
            instance_hooks,
            database_hooks,
            collection_hooks,
            api_hooks,
            custom_apis,
            secret,
        ) = tokio::join!(
            rows(app, collection::INSTANCES, active.clone(), None),
            rows(
                app,
                collection::SCHEMAS,
                active.clone(),
                Some(
                    doc! { "instanceName": 1, "databaseName": 1, "collectionName": 1, "properties": 1, "calculated": 1 }
                )
            ),
            rows(app, collection::GROUPS, of_user.clone(), None),
            rows(
                app,
                collection::API_USERS,
                of_user.clone(),
                Some(doc! { "guid": 1, "name": 1, "username": 1, "groupNames": 1, "active": 1 })
            ),
            rows(app, collection::AUTH_PROVIDERS, of_user.clone(), None),
            rows(
                app,
                collection::INSTANCE_API_SETTINGS,
                active.clone(),
                Some(doc! {
                    "name": 1, "instanceName": 1, "databaseName": 1, "collectionName": 1, "apiId": 1, "apiAccessType": 1,
                    "authProviders": 1, "enableCaching": 1, "acceptOnlyEncryptedData": 1, "instanceApiSettingCode": 1,
                    "rowAccess": 1, "rowOwner": 1, "personsMayWrite": 1, "serverWrites": 1, "databasePurpose": 1,
                })
            ),
            rows(app, collection::INSTANCE_HOOKS, of_user.clone(), None),
            rows(app, collection::DATABASE_HOOKS, of_user.clone(), None),
            rows(app, collection::COLLECTION_HOOKS, of_user.clone(), None),
            rows(app, collection::INSTANCE_API_HOOKS, of_user.clone(), None),
            rows(
                app,
                collection::CUSTOM_APIS,
                active.clone(),
                Some(doc! {
                    "guid": 1, "name": 1, "path": 1, "requestMethod": 1, "apiAccessType": 1, "authProviders": 1, "functionCode": 1,
                    "functionBasicInfo": 1, "versions": 1, "codeLanguage": 1, "codeRuntime": 1, "publicAccess": 1,
                })
            ),
            crate::instance::context::default_secret(app, user_id),
        );
        let hooks_all = [instance_hooks?, database_hooks?, collection_hooks?, api_hooks?];
        let utility_classes = utility_classes?;
        let test_cases = if utility_classes.is_empty() {
            Vec::new()
        } else {
            let code = doc! { "testCaseCode": 1, "codeLanguage": 1 };
            rows(app, collection::TEST_CASES, active.clone(), Some(code)).await?
        };
        Ok(Self {
            instances: instances?,
            schemas: schemas?,
            groups: groups?,
            api_users: api_users?,
            providers: providers?,
            api_settings: api_settings?,
            system_api_settings: system_api_settings?,
            hooks: hooks_all
                .clone()
                .map(|rows| rows.into_iter().filter(|row| row.get("active") == Some(&Bson::Boolean(true))).collect()),
            hooks_all,
            custom_apis: custom_apis?,
            secret: secret?,
            secrets: secrets?,
            system_api_hooks: system_api_hooks?,
            schedulers: schedulers?,
            events: events?,
            web_socket_events: web_socket_events?,
            utility_classes,
            process_initializers: process_initializers?,
            database_migrations: database_migrations?,
            test_cases,
        })
    }
}

/// The type of the instance of a name (`instanceTypes[i.name] = i.type`) : the last instance of a name counts.
fn type_of(instances: &[Document], name: &str) -> Option<String> {
    instances
        .iter()
        .rev()
        .find(|instance| instance.get_str("name").ok() == Some(name))
        .map(|instance| text(instance, "type"))
}

/// Keeps a collection among the ones which are known : the first of its key stays, unless the new one is to
/// `replace` it (in the place the first one has).
fn put(collections: &mut Vec<Found>, found: Found, replace: bool) {
    match collections.iter_mut().find(|known| known.key == found.key) {
        Some(known) if replace => known.collection = found.collection,
        Some(_) => {}
        None => collections.push(found),
    }
}

/// The collections API Maker knows : the ones its schemas describe. The last schema of a collection counts.
fn collections_of_schemas(schemas: &[Document], instances: &[Document]) -> Vec<Found> {
    let mut collections: Vec<Found> = Vec::new();
    for schema in schemas {
        let collection = collection_of_schema(schema, &|name| type_of(instances, name));
        let key = key_of(
            &text(&collection, "instanceName"),
            &text(&collection, "databaseName"),
            &text(&collection, "collectionName"),
        );
        put(&mut collections, Found { key, collection }, true);
    }
    collections
}

/// The databases API Maker keeps its own data in : a scan does not list them in a MongoDB server.
async fn own_databases(app: &App) -> [Option<String>; 2] {
    [Some(app.meta.database().name().to_owned()), app.logs.database(app).await.map(|logs| logs.name().to_owned())]
}

/// What a scan says of an instance before its server was asked anything.
fn instance_info(instance: &Document) -> Document {
    doc! { "_id": to_text(&lean(instance.get("_id").unwrap_or(&Bson::Null))), "name": given(instance, "name"), "type": given(instance, "type"), "reachable": false, "databases": [] }
}

/// The databases of an instance which do not tell their tables, and what their server says of each. As a warning : how many
/// they are, the first names, and why.
fn not_told(instance: &str, closed: &[(String, String)]) -> Option<String> {
    /// How many are named.
    const NAMED: usize = 5;
    let (_, why) = closed.first()?;
    let why = why.trim_end_matches('.');
    let names: Vec<String> = closed.iter().take(NAMED).map(|(name, _)| format!("\"{name}\"")).collect();
    let names = names.join(", ");
    Some(match closed.len() {
        1 => format!(
            "Database {names} of instance \"{instance}\" could not be listed : {why}. Only its collections already known were scanned."
        ),
        count => {
            let more = if count > NAMED { format!(" and {} more", count - NAMED) } else { String::new() };
            format!(
                "{count} databases of instance \"{instance}\" could not be listed : {names}{more}. The first one : {why}. Only their collections already known were scanned."
            )
        }
    })
}

/// The databases a live instance holds, and their tables as collections without a schema, kept where no schema
/// describes them. The databases are told as far as they were listed, also when the listing fails after them. One which does
/// not tell its tables (its login may not open it, it is offline, or gone since) is put into `closed` with what its server
/// says ([`not_told`]), and the others are listed all the same.
async fn list_live(
    app: &Arc<App>,
    am: &crate::request::Common,
    instances: &[Document],
    instance: &Arc<Document>,
    own_databases: &[Option<String>; 2],
    (databases, closed): (&mut Vec<String>, &mut Vec<(String, String)>),
    collections: &mut Vec<Found>,
) -> Outcome<()> {
    let name = text(instance, "name");
    let Some(engine) = app.engines.of_instance(instance).cloned() else {
        return Err(Thrown::exception(format!("Unknown instance type '{}'.", text(instance, "type"))));
    };
    let of_instance = request_of_database(am, instance, &engine, instance.get_str("dbName").unwrap_or_default());
    let names = engine.catalog().databases(app, &of_instance).await?;
    let kind = instance.get_str("type").unwrap_or_default();
    for database in names {
        let is_own = || kind == "MONGO_DB" && own_databases.iter().flatten().any(|own| *own == database);
        if database.is_empty() || live_catalog::is_of_the_server(kind, &database) || is_own() {
            continue;
        }
        if !databases.contains(&database) {
            databases.push(database.clone());
        }
        let of_database = request_of_database(am, instance, &engine, &database);
        let tables = match engine.catalog().tables(app, &of_database, &database).await {
            Ok(tables) => tables,
            Err(thrown) => {
                closed.push((database, message_of(&thrown)));
                continue;
            }
        };
        for table in tables {
            if table.is_empty() {
                continue;
            }
            let collection = doc! {
                "instanceName": &name,
                "instanceType": type_of(instances, &name).filter(|kind| !kind.is_empty()).unwrap_or_else(|| text(instance, "type")),
                "databaseName": &database,
                "collectionName": &table,
                "columns": [],
                "hasSchema": false,
                "relations": [],
                "hashedColumns": [],
                "encryptedColumns": [],
                "fromLiveCatalog": true,
            };
            put(collections, Found { key: key_of(&name, &database, &table), collection }, false);
        }
    }
    Ok(())
}

/// The instances of the account as the snapshot has them. When the live databases are asked for (`live`), each
/// server is listed ([`list_live`]) within [`LIVE_CATALOG_TIMEOUT`] : what it holds is added to the collections,
/// and a server which does not answer is told in the warnings, as a database which does not. The second part of the answer is
/// those databases, each with the name of its instance.
async fn instance_infos(
    app: &Arc<App>,
    am: &crate::request::Common,
    instances: &[Document],
    live: bool,
    collections: &mut Vec<Found>,
    warnings: &mut Vec<String>,
) -> (Vec<Document>, crate::FastSet<(String, String)>) {
    let own_databases = own_databases(app).await;
    let mut infos: Vec<Document> = Vec::new();
    let mut all_closed = crate::FastSet::default();
    for instance in instances {
        let mut info = instance_info(instance);
        if live {
            let name = text(instance, "name");
            let instance = Arc::new(instance.clone());
            let (mut databases, mut closed): (Vec<String>, Vec<(String, String)>) = Default::default();
            let found = (&mut databases, &mut closed);
            let listing = list_live(app, am, instances, &instance, &own_databases, found, collections);
            let listed = tokio::time::timeout(LIVE_CATALOG_TIMEOUT, listing).await;
            info.insert(
                "databases",
                databases.iter().map(|database| Bson::String(database.clone())).collect::<Vec<_>>(),
            );
            match listed {
                Ok(Ok(())) => {
                    info.insert("reachable", true);
                }
                Ok(Err(thrown)) => warnings.push(format!(
                    "Instance \"{name}\" could not be listed : {}. Only the collections already known were scanned for it.",
                    message_of(&thrown)
                )),
                Err(_) => warnings.push(format!(
                    "Instance \"{name}\" could not be listed : Instance \"{name}\" did not answer within {}s. Only the collections already known were scanned for it.",
                    LIVE_CATALOG_TIMEOUT.as_secs()
                )),
            }
            warnings.extend(not_told(&name, &closed));
            all_closed.extend(closed.into_iter().map(|(database, _)| (name.clone(), database)));
        }
        infos.push(info);
    }
    (infos, all_closed)
}

/// What the live databases say of their tables ([`live_catalog`]), put into the collections : the databases the groups
/// reach, of the servers which answered, each server within [`LIVE_CATALOG_TIMEOUT`]. A database which does not tell is
/// told in the warnings, and its tables stay as they are known. One which did not tell its tables before (`closed`) is not
/// asked again.
async fn read_catalogs(
    app: &Arc<App>,
    am: &crate::request::Common,
    (instances, groups): (&[Document], &[Document]),
    (infos, closed): (&[Document], &crate::FastSet<(String, String)>),
    collections: &mut [Found],
    warnings: &mut Vec<String>,
) {
    /// How many databases of a server are asked at once.
    const AT_ONCE: usize = 4;
    use futures_util::StreamExt as _;
    let reachable =
        |name: &str| infos.iter().any(|info| text(info, "name") == name && info.get_bool("reachable").unwrap_or(false));
    let of_instances =
        instances.iter().filter(|instance| reachable(&text(instance, "name"))).map(|instance| async move {
            let name = text(instance, "name");
            let engine = app.engines.of_instance(instance).cloned().filter(|engine| engine.is_sql())?;
            let instance = Arc::new(instance.clone());
            let databases: Vec<String> = infos
                .iter()
                .find(|info| text(info, "name") == name)
                .and_then(|info| info.get_array("databases").ok())
                .map(|names| {
                    let is_asked = |of: &String| {
                        live_catalog::is_reached(groups, &name, of) && !closed.contains(&(name.clone(), of.clone()))
                    };
                    names.iter().map(to_text).filter(is_asked).collect()
                })
                .unwrap_or_default();
            let count = databases.len();
            let asked = futures_util::stream::iter(databases)
                .map(|database| {
                    let of_database = request_of_database(am, &instance, &engine, &database);
                    let engine = &engine;
                    async move {
                        let tables = live_catalog::tables_of(app, &of_database, engine, &database).await;
                        (database, tables)
                    }
                })
                .buffer_unordered(AT_ONCE)
                .collect::<Vec<_>>();
            let read = tokio::time::timeout(LIVE_CATALOG_TIMEOUT, asked).await;
            (count > 0).then_some((name, read))
        });
    for (name, read) in futures_util::future::join_all(of_instances).await.into_iter().flatten() {
        let Ok(mut databases) = read else {
            warnings.push(format!(
                "The columns of the tables of instance \"{name}\" could not be read within {}s. Its tables without a schema were looked at one by one.",
                LIVE_CATALOG_TIMEOUT.as_secs()
            ));
            continue;
        };
        databases.sort_by(|(a, _), (b, _)| a.cmp(b));
        for (database, tables) in databases {
            let tables = match tables {
                Ok(tables) => tables.unwrap_or_default(),
                Err(thrown) => {
                    warnings.push(format!(
                        "The columns of the tables of \"{name}/{database}\" could not be read : {}.",
                        message_of(&thrown).trim_end_matches('.')
                    ));
                    continue;
                }
            };
            let of_database = |found: &&mut Found| {
                text(&found.collection, "instanceName") == name && text(&found.collection, "databaseName") == database
            };
            for found in collections.iter_mut().filter(of_database) {
                let table = text(&found.collection, "collectionName");
                // A schema can name a table without the schema it is in (`orders`, `public.orders`).
                let live = tables.get(&table).or_else(|| {
                    let mut named = tables.iter().filter(|(known, _)| rules::same_collection(known, &table));
                    named.next().filter(|_| named.next().is_none()).map(|(_, live)| live)
                });
                if let Some(live) = live {
                    live_catalog::complete(&mut found.collection, live);
                }
            }
        }
    }
}

/// Ties the collections to their instances : each collection gets the id of the instance of its name (the first of
/// a name), and its database is listed among the databases of that instance.
fn tie_to_instances(instance_infos: &mut [Document], collections: &mut [Found]) {
    let mut info_of_name: crate::FastMap<String, usize> = crate::FastMap::default();
    for (at, info) in instance_infos.iter().enumerate() {
        info_of_name.entry(text(info, "name")).or_insert(at);
    }
    // The databases each instance lists already.
    let mut listed: Vec<crate::FastSet<String>> = instance_infos
        .iter()
        .map(|info| {
            info.get_array("databases").map(|databases| databases.iter().map(to_text).collect()).unwrap_or_default()
        })
        .collect();
    for found in collections {
        let instance_name = text(&found.collection, "instanceName");
        if let Some(&at) = info_of_name.get(&instance_name) {
            let info = &mut instance_infos[at];
            found.collection.insert("instanceId", given(info, "_id"));
            let database = given(&found.collection, "databaseName");
            // `databases.contains(&database)` : the same value, a text as a text.
            let is_listed = match &database {
                Bson::String(name) => listed[at].contains(name),
                other => info.get_array("databases").is_ok_and(|databases| databases.contains(other)),
            };
            if let Ok(databases) = info.get_array_mut("databases")
                && !is_listed
            {
                if let Bson::String(name) = &database {
                    listed[at].insert(name.clone());
                }
                databases.push(database);
            }
        }
    }
}

/// A pre-hook as the snapshot has it : where it is, what it is, and what its code does (`ISecurityHookInfo`).
/// A hook the report can not read is told in the warnings.
async fn hook_of(
    level: &str,
    document: &Document,
    doc_id: &str,
    doc_name: &Bson,
    (hook, order): (&Document, usize),
    warnings: &mut Vec<String>,
) -> Document {
    let code = hook
        .get("hookCode")
        .filter(|code| is_truthy(code))
        .or_else(|| hook.get("hookCodeJS").filter(|code| is_truthy(code)))
        .map(to_text)
        .unwrap_or_default();
    let language =
        hook.get_str("codeLanguage").ok().filter(|language| !language.trim().is_empty()).unwrap_or("typescript");
    // Every language API Maker runs is read : TypeScript through the tree of its compiler, the others through their
    // tokens. A language API Maker does not run can not be read, and is said.
    let analysis = hook_analyzer::analyze_in(&code, Some(language)).await;
    if am_sandbox::Family::of_language(Some(language)).is_none() && !code.trim().is_empty() {
        warnings.push(format!(
            "Pre-hook \"{}\" ({} level, {}) is written in \"{language}\", a language which is not supported : the report takes it as a hook which limits no rows.",
            text(hook, "name"),
            level.to_lowercase(),
            to_text(doc_name),
        ));
    } else if let Some(error) = &analysis.parse_error {
        warnings.push(format!(
            "Pre-hook \"{}\" ({} level, {}) did not parse : {error}. Its verdict may be wrong.",
            text(hook, "name"),
            level.to_lowercase(),
            to_text(doc_name)
        ));
    }
    let mut out = doc! {
        "level": level,
        "docId": doc_id,
        "docName": doc_name.clone(),
        "instanceName": given(document, "instanceName"),
        "databaseName": given(document, "databaseName"),
        "collectionName": given(document, "collectionName"),
        "apiId": given(document, "apiId"),
        "hookId": to_text(&lean(hook.get("_id").unwrap_or(&Bson::Undefined))),
        "name": given(hook, "name"),
        "codeLanguage": language,
        // A hook runs when it says it is active, as a request reads it (`hooks::codes_of`) : one which says nothing
        // does not run.
        "isActive": hook.get("isActive").is_some_and(is_truthy),
        "groupNames": hook.get("groupNames").filter(|names| is_truthy(names)).cloned().unwrap_or_else(|| Bson::Array(Vec::new())),
        "code": code,
        "analysis": analysis.to_document(),
        "order": i64::try_from(order).unwrap_or(i64::MAX),
    };
    if let Some(runtime) = hook.get_str("codeRuntime").ok().filter(|runtime| !runtime.trim().is_empty()) {
        out.insert("codeRuntime", runtime);
    }
    out
}

/// The pre-hooks of every level, analysed, the folders the hooks have in git, by the ids of the hooks (a folder
/// each, named as the writer names them among every document of their level, `all`), and the folders of each level :
/// a hook added gets another one.
async fn hooks_of(
    levels: &[Vec<Document>; 4],
    all: &[Vec<Document>; 4],
    warnings: &mut Vec<String>,
) -> (Vec<Bson>, Document, Document) {
    use crate::sites::models::Model;
    let mut hooks: Vec<Bson> = Vec::new();
    let mut git_folders = Document::new();
    let mut taken = Document::new();
    let models = [Model::InstanceHooks, Model::DatabaseHooks, Model::CollectionHooks, Model::InstanceApiHooks];
    for ((documents, model), level) in all.iter().zip(models).zip(HOOK_LEVELS) {
        let mut folders: Vec<Bson> = Vec::new();
        for placed in crate::git::hooks::folders(model, documents).placed {
            folders.push(Bson::String(placed.folder.clone()));
            if !placed.hook_id.is_empty() {
                git_folders.insert(placed.hook_id, placed.folder);
            }
        }
        taken.insert(level, folders);
    }
    for (documents, level) in levels.iter().zip(HOOK_LEVELS) {
        for document in documents {
            let doc_id = to_text(&lean(document.get("_id").unwrap_or(&Bson::Null)));
            let doc_name = document
                .get("name")
                .filter(|name| is_truthy(name))
                .or_else(|| document.get("guid"))
                .map_or(Bson::Undefined, lean);
            let pre_hooks = document.get_array("preHooks").map(Vec::as_slice).unwrap_or_default();
            for (order, hook) in
                pre_hooks.iter().enumerate().filter_map(|(order, hook)| Some((order, hook.as_document()?)))
            {
                hooks.push(Bson::Document(hook_of(level, document, &doc_id, &doc_name, (hook, order), warnings).await));
            }
        }
    }
    (hooks, git_folders, taken)
}

/// `common.authProviders` of the default secret : the names as a list, `null` where there are none. A secret which
/// is not there or can not be read is told in the warnings.
fn providers_of_default_secret(app: &App, secret: Option<&Arc<Document>>, warnings: &mut Vec<String>) -> Bson {
    let Some(secret) = secret else {
        warnings.push("No default secret found : the person token requirement could not be read.".to_owned());
        return Bson::Null;
    };
    match app.keys_of_secret(secret) {
        Ok(keys) => {
            let named = keys.as_ref().as_ref().ok().and_then(|keys| {
                keys.get_document("common").ok().and_then(|common| common.get("authProviders")).cloned()
            });
            match named {
                Some(Bson::Array(names)) => Bson::Array(names),
                Some(Bson::String(name)) => Bson::Array(vec![Bson::String(name)]),
                _ => Bson::Null,
            }
        }
        Err(thrown) => {
            warnings.push(format!("The default secret could not be read : {}.", message_of(&thrown)));
            Bson::Null
        }
    }
}

/// The names of the secrets of the account and of the keys in them, never a value : a code which says
/// `getSecret('payments')` or keeps `'stripeKey'` in a constant names a secret and holds none. A secret which can not be
/// read gives its own name.
fn names_of_secrets(app: &App, secrets: Vec<Document>) -> Vec<Bson> {
    fn keys_in(keys: &Document, before: &str, names: &mut BTreeSet<String>) {
        for (key, value) in keys {
            let path = if before.is_empty() { key.clone() } else { format!("{before}.{key}") };
            if let Bson::Document(inner) = value {
                keys_in(inner, &path, names);
            }
            names.extend([key.clone(), path]);
        }
    }
    let mut names: BTreeSet<String> = BTreeSet::new();
    for secret in secrets {
        names.extend(secret.get_str("name").ok().map(str::to_owned));
        if let Ok(keys) = app.keys_of_secret(&Arc::new(secret))
            && let Ok(keys) = keys.as_ref()
        {
            keys_in(keys, "", &mut names);
        }
    }
    names.remove("");
    names.into_iter().map(Bson::String).collect()
}

/// How long the persons are asked for their groups, and how many different values of the column of their groups are read :
/// a column with more holds something else than groups.
const GROUPS_TIMEOUT: Duration = Duration::from_secs(5);
const MOST_GROUPS: usize = 1000;
/// How long the groups of the persons are remembered : an automatic scan can follow the last one a minute later, and a table
/// of a million persons is not read each time.
const GROUPS_REMEMBERED: Duration = Duration::from_secs(600);

/// The groups of the persons of an account, as they were read last : for the providers and the groups they were asked for.
type Remembered = parking_lot::Mutex<crate::FastMap<ObjectId, (std::time::Instant, String, Option<BTreeSet<String>>)>>;

/// The groups the persons of the auth providers have, read from the rows of the persons (`groupsColumn` of a provider, or of
/// the table its groups come from) : only when a group is in no active API user, so that somebody else may have it.
/// `None` when there is no such group, or when a table could not be read : a group is somebody's then. `anew` reads them
/// whatever is remembered.
pub(super) async fn groups_of_persons(
    app: &Arc<App>,
    am: &crate::request::Common,
    (providers, groups, api_users): (&[Document], &[Document], &[Document]),
    anew: bool,
    warnings: &mut Vec<String>,
) -> Option<BTreeSet<String>> {
    static REMEMBERED: std::sync::LazyLock<Remembered> = std::sync::LazyLock::new(Remembered::default);
    let is_active = |document: &&Document| !matches!(document.get("active"), Some(Bson::Boolean(false)));
    let of_api_users: BTreeSet<String> = api_users
        .iter()
        .filter(is_active)
        .filter_map(|user| user.get_array("groupNames").ok())
        .flatten()
        .map(to_text)
        .collect();
    let left: Vec<String> =
        groups.iter().map(|group| text(group, "name")).filter(|name| !of_api_users.contains(name)).collect();
    if left.is_empty() {
        return None;
    }
    // The tables with the groups of the persons, each with the column of the groups.
    let mut tables: BTreeSet<[String; 4]> = BTreeSet::new();
    for provider in providers.iter().filter(is_active) {
        let source = provider.get_document("groupsDataSource").ok().unwrap_or(provider);
        let named = |name: &str| source.get(name).filter(|value| is_truthy(value)).map(to_text);
        if let (Some(instance), Some(database), Some(table), Some(column)) = (
            named("instance"),
            named("database"),
            named("collection").or_else(|| named("table")),
            named("groupsColumn"),
        ) {
            tables.insert([instance, database, table, column]);
        }
    }
    let account = am.user_id()?;
    let asked_for = format!("{tables:?} {left:?}");
    if !anew
        && let Some((at, of, known)) = REMEMBERED.lock().get(&account)
        && at.elapsed() < GROUPS_REMEMBERED
        && *of == asked_for
    {
        return known.clone();
    }
    let read = futures_util::future::join_all(tables.iter().map(|table| async move {
        let read = tokio::time::timeout(GROUPS_TIMEOUT, groups_in(app, am, table)).await;
        (
            table,
            read.unwrap_or_else(|_| Err(Thrown::exception(format!("no answer within {}s", GROUPS_TIMEOUT.as_secs())))),
        )
    }))
    .await;
    let mut names: Option<BTreeSet<String>> = Some(BTreeSet::new());
    for ([instance, database, table, _], groups) in read {
        match groups {
            Ok(groups) => {
                if let Some(names) = &mut names {
                    names.extend(groups);
                }
            }
            Err(thrown) => {
                warnings.push(format!(
                    "The groups of the persons in \"{instance}/{database}/{table}\" could not be read : {}. A group no API user has is taken for the one of a person.",
                    message_of(&thrown).trim_end_matches('.')
                ));
                names = None;
            }
        }
    }
    REMEMBERED.lock().insert(account, (std::time::Instant::now(), asked_for, names.clone()));
    names
}

/// The groups the rows of a table name in a column : each different value of it once, split as a request splits it
/// (`admin, support`, or a list). `*` is no group : it stands for whatever the API user may call.
async fn groups_in(
    app: &Arc<App>,
    am: &crate::request::Common,
    [instance, database, table, column]: &[String; 4],
) -> Outcome<BTreeSet<String>> {
    use crate::instance::deep;
    let user = am.user_id().ok_or_else(|| Thrown::exception("The account has no id."))?;
    let of_name = doc! { "name": instance, "user": user, "active": true };
    let is_mongo = app
        .find_one(collection::INSTANCES, of_name)
        .await?
        .is_some_and(|instance| instance.get_str("type").ok() == Some("MONGO_DB"));
    let api_path = am.user.get_str("apiPath").unwrap_or_default();
    let limit = i32::try_from(MOST_GROUPS + 1).unwrap_or(i32::MAX);
    let internals = crate::request::Internals {
        is_internal_api_call: true,
        skip_api_access_check: true,
        skip_hook_execution: true,
        ..crate::request::Internals::default()
    };
    let values: Vec<Bson> = if is_mongo {
        let request_id = uuid::Uuid::new_v4().to_string();
        let pipeline = vec![doc! { "$group": { "_id": format!("${column}") } }, doc! { "$limit": limit }];
        let request = crate::request::ApiRequest {
            method: "POST".to_owned(),
            url: format!("/api/gen/{api_path}/{instance}/{database}/{table}/aggregate"),
            headers: doc! { crate::consts::header::REQUEST_ID: &request_id },
            params: doc! { "apiPath": api_path, "instanceName": instance, "database": database, "collection": table },
            query: Bson::Undefined,
            body: Bson::Array(pipeline.into_iter().map(Bson::Document).collect()),
            internals,
            request_id,
            request_time: 0,
            remote_ip: "127.0.0.1".to_owned(),
            there: None,
            files: None,
            secure: false,
        };
        let kind = InstanceApi { kind: InstanceApiKind::Aggregate, schema: false };
        let envelope = crate::instance::call(app, request, kind).await?;
        if let Some(errors) = envelope.get_array("errors").ok().filter(|errors| !errors.is_empty()) {
            return Err(Thrown::Errors(errors.iter().filter_map(|error| error.as_document().cloned()).collect()));
        }
        let rows = envelope.get_array("data").map(Vec::as_slice).unwrap_or_default();
        rows.iter().filter_map(|row| row.as_document()?.get("_id").cloned()).collect()
    } else {
        let of_table = doc! { "instanceName": instance, "databaseName": database, "collectionName": table, "user": user, "active": true };
        let schema = app.find_one(collection::SCHEMAS, of_table).await?;
        let body = doc! { "find": {}, "select": column, "groupBy": column, "limit": limit };
        let asked = deep::Asked { headers: Document::new(), body, with_schema: schema.is_some(), internals };
        let table = deep::Table { api_path, instance, database, collection: table };
        let rows = deep::query_table(app, &table, asked).await?;
        rows.iter().filter_map(|row| row.as_document()?.get(column).cloned()).collect()
    };
    if values.len() > MOST_GROUPS {
        return Err(Thrown::exception(format!("\"{column}\" has more than {MOST_GROUPS} different values")));
    }
    let mut names = BTreeSet::new();
    for value in &values {
        match value {
            Bson::Array(list) => names.extend(list.iter().map(to_text)),
            Bson::String(list) => names.extend(list.split(',').map(|name| name.trim().to_owned())),
            _ => {}
        }
    }
    names.retain(|name| !name.is_empty() && name != "*");
    Ok(names)
}

/// The groups as the snapshot has them (`ISecurityGroupInfo`), each with the API users which are in it and are
/// not switched off, by their user names.
fn groups_of(groups: &[Document], api_users: &[Document]) -> Vec<Bson> {
    let user_name = |api_user: &Document| {
        api_user
            .get("username")
            .filter(|name| is_truthy(name))
            .or_else(|| api_user.get("name"))
            .map_or(Bson::Undefined, Clone::clone)
    };
    groups
        .iter()
        .map(|group| {
            let name = group.get("name").cloned().unwrap_or(Bson::Undefined);
            let users: Vec<Bson> = api_users
                .iter()
                .filter(|api_user| !matches!(api_user.get("active"), Some(Bson::Boolean(false))))
                .filter(|api_user| api_user.get_array("groupNames").is_ok_and(|names| names.contains(&name)))
                .map(user_name)
                .collect();
            Bson::Document(doc! {
                "_id": to_text(&lean(group.get("_id").unwrap_or(&Bson::Null))),
                "name": name,
                "active": !matches!(group.get("active"), Some(Bson::Boolean(false))),
                "apisRegex": group.get("apisRegex").filter(|value| is_truthy(value)).cloned().unwrap_or_else(|| Bson::Document(Document::new())),
                "queryParams": group.get("queryParams").filter(|value| is_truthy(value)).cloned().unwrap_or_else(|| Bson::Document(Document::new())),
                "fields": group.get("fields").filter(|value| is_truthy(value)).cloned().unwrap_or_else(|| Bson::Document(Document::new())),
                "apiUserNames": users,
            })
        })
        .collect()
}

/// The API users as the snapshot has them (`ISecurityApiUserInfo`).
fn api_users_of(api_users: &[Document]) -> Vec<Bson> {
    api_users
        .iter()
        .map(|api_user| {
            Bson::Document(doc! {
                "_id": to_text(&lean(api_user.get("_id").unwrap_or(&Bson::Null))),
                "guid": given(api_user, "guid"),
                "name": given(api_user, "name"),
                "username": given(api_user, "username"),
                "groupNames": api_user.get("groupNames").filter(|names| is_truthy(names)).cloned().unwrap_or_else(|| Bson::Array(Vec::new())),
                "active": !matches!(api_user.get("active"), Some(Bson::Boolean(false))),
            })
        })
        .collect()
}

/// The auth providers as the snapshot has them (`ISecurityAuthProviderInfo`) : the users table of one is its
/// `collection`, else its `table`.
fn providers_of(providers: &[Document]) -> Vec<Bson> {
    providers
        .iter()
        .map(|provider| {
            let source = provider.get_document("groupsDataSource").ok();
            let has_source = source.is_some_and(|source| {
                source.get("collection").is_some_and(is_truthy) || source.get("table").is_some_and(is_truthy)
            });
            let collection = provider
                .get("collection")
                .filter(|value| is_truthy(value))
                .or_else(|| provider.get("table"))
                .map_or(Bson::Undefined, lean);
            Bson::Document(doc! {
                "_id": to_text(&lean(provider.get("_id").unwrap_or(&Bson::Null))),
                "name": given(provider, "name"),
                "generatorType": given(provider, "generatorType"),
                "active": !matches!(provider.get("active"), Some(Bson::Boolean(false))),
                "instance": given(provider, "instance"),
                "database": given(provider, "database"),
                "collection": collection,
                "usernameColumn": given(provider, "usernameColumn"),
                "passwordColumn": given(provider, "passwordColumn"),
                "passwordChangedAtColumn": given(provider, "passwordChangedAtColumn"),
                "groupsColumn": given(provider, "groupsColumn"),
                "select": given(provider, "select"),
                "condition": given(provider, "condition"),
                "expiresInSeconds": given(provider, "expiresInSeconds"),
                "sourceFieldOfUniqueId": given(provider, "sourceFieldOfUniqueId"),
                "hasGroupsDataSource": has_source,
                // Which application a token of Google (`clientId`) or Azure (`audience`, `issuer`) has to be made for.
                "clientId": given(provider, "clientId"),
                "audience": given(provider, "audience"),
                "issuer": given(provider, "issuer"),
                "tenant": given(provider, "tenant"),
                // What it is (its Basic Info) : the fix which carries a column in its token changes it.
                "code": code_text(provider, "dbTokenGeneratorCode"),
            })
        })
        .collect()
}

/// The settings of databases, collections and APIs as the snapshot has them (`ISecurityApiSettingInfo`).
fn api_settings_of(api_settings: &[Document]) -> Vec<Bson> {
    api_settings
        .iter()
        .map(|setting| {
            // What a table says of its rows, and what a database is for : only where the settings say it.
            let names = ["rowAccess", "rowOwner", "personsMayWrite", "serverWrites", "databasePurpose"];
            let said = names.iter().filter_map(|name| {
                let value = setting.get(name).filter(|value| !matches!(value, Bson::Null | Bson::Undefined))?;
                Some(((*name).to_owned(), value.clone()))
            });
            let mut out = doc! {
                "_id": to_text(&lean(setting.get("_id").unwrap_or(&Bson::Null))),
                "name": given(setting, "name"),
                "instanceName": given(setting, "instanceName"),
                "databaseName": given(setting, "databaseName"),
                "collectionName": given(setting, "collectionName"),
                "apiId": given(setting, "apiId"),
                "apiAccessType": given(setting, "apiAccessType"),
                "authProviders": given(setting, "authProviders"),
                "enableCaching": given(setting, "enableCaching"),
                "acceptOnlyEncryptedData": given(setting, "acceptOnlyEncryptedData"),
                "code": code_text(setting, "instanceApiSettingCode"),
            };
            out.extend(said);
            Bson::Document(out)
        })
        .collect()
}

/// The custom APIs as the snapshot has them (`ISecurityCustomApiInfo`) : whether the code of one, of any of its
/// versions, reads the databases (`g.sys.db`).
fn custom_apis_of(custom_apis: &[Document]) -> Vec<Bson> {
    custom_apis
        .iter()
        .map(|api| {
            let mut code =
                vec![api.get("functionCode").filter(|code| is_truthy(code)).map(to_text).unwrap_or_default()];
            for version in
                api.get_array("versions").map(Vec::as_slice).unwrap_or_default().iter().filter_map(Bson::as_document)
            {
                code.push(version.get("apiCodeStr").filter(|code| is_truthy(code)).map(to_text).unwrap_or_default());
            }
            let language =
                api.get_str("codeLanguage").ok().filter(|language| !language.trim().is_empty()).unwrap_or("typescript");
            let mut out = doc! {
                "_id": to_text(&lean(api.get("_id").unwrap_or(&Bson::Null))),
                "name": given(api, "name"),
                "path": given(api, "path"),
                "requestMethod": given(api, "requestMethod"),
                "apiAccessType": given(api, "apiAccessType"),
                "authProviders": given(api, "authProviders"),
                "usesSysDb": uses_sys_db(&code.join("\n")),
                "codeLanguage": language,
                "basicInfo": code_text(api, "functionBasicInfo"),
            };
            if let Some(said) = api.get("publicAccess").filter(|said| matches!(said, Bson::Document(_))) {
                out.insert("publicAccess", said.clone());
            }
            Bson::Document(out)
        })
        .collect()
}

/// What one piece of code is, where it is kept and where the panel opens it : a code unit of the snapshot, the
/// rules of the code read it ([`super::code::scanner`]).
struct UnitOf<'a> {
    kind: &'a str,
    role: &'a str,
    collection: &'a str,
    holder: &'a Document,
    name: String,
    language: String,
    code: String,
    /// `field`, and where the code is inside the document : `list` (`preHooks`, `eventListeners`), `itemId`, `versioned`.
    place: Document,
    page_route: &'a str,
    page_query: Document,
    public: bool,
    /// The file of the repository a commit writes the code to ([`crate::git::code_files`]).
    git_path: Option<String>,
}

impl UnitOf<'_> {
    fn into_document(self) -> Option<Bson> {
        if self.code.trim().is_empty() {
            return None;
        }
        let mut out = doc! {
            "kind": self.kind,
            "role": self.role,
            "collection": self.collection,
            "docId": to_text(&lean(self.holder.get("_id").unwrap_or(&Bson::Null))),
            "guid": given(self.holder, "guid"),
            "name": self.name,
            "codeLanguage": self.language,
            "public": self.public,
            "code": self.code,
            "place": self.place,
            "pageRoute": self.page_route,
            "pageQuery": self.page_query,
        };
        if let Some(path) = self.git_path {
            out.insert("gitPath", path);
        }
        Some(Bson::Document(out))
    }
}

/// The language a piece of code is written in : its own, else the one of what holds it, else TypeScript.
fn language_of(code_holder: &Document, holder: &Document) -> String {
    [code_holder, holder]
        .iter()
        .find_map(|document| document.get_str("codeLanguage").ok().filter(|language| !language.trim().is_empty()))
        .unwrap_or("typescript")
        .to_owned()
}

/// The text of a field of code.
fn code_text(document: &Document, field: &str) -> String {
    document.get(field).filter(|code| is_truthy(code)).map(to_text).unwrap_or_default()
}

/// Every piece of code of the account which runs, each once, with where it is kept : the code of the custom APIs and
/// the hooks of their versions, the hooks of the APIs of the tables and of the system APIs (before and after), the
/// schedulers, the listeners of the events, the WebSocket events, the utility classes, the process initializers,
/// the migrations, and the functions of the auth providers. Each says the file of the repository which holds it : the
/// hooks of the tables by their folders (`hook_folders`, by the ids of the hooks).
#[expect(clippy::too_many_lines, reason = "one block per kind of code, as the writers of git have them")]
fn code_units_of(read: &Read, hook_folders: &Document) -> Vec<Bson> {
    use crate::git::code_files;
    use crate::git::hooks::List;
    use crate::git::kinds::SyncType;
    let mut units: Vec<Bson> = Vec::new();
    let id_of = |document: &Document| to_text(&lean(document.get("_id").unwrap_or(&Bson::Null)));
    let name_of =
        |document: &Document| document.get("name").filter(|name| is_truthy(name)).map(to_text).unwrap_or_default();
    // A versioned item runs the code of its version in use : the fix is made there.
    let versioned = |kind: &str,
                     part: SyncType,
                     collection: &str,
                     field: &str,
                     route: &str,
                     query_key: &str,
                     holder: &Document,
                     units: &mut Vec<Bson>| {
        let unit = UnitOf {
            kind,
            role: "INTERNAL",
            collection,
            holder,
            name: name_of(holder),
            language: language_of(holder, holder),
            code: code_text(holder, field),
            place: doc! { "field": field, "versioned": holder.get_array("versions").is_ok_and(|versions| !versions.is_empty()) },
            page_route: route,
            page_query: doc! { query_key: id_of(holder) },
            public: false,
            git_path: code_files::item_code_file(part, holder),
        };
        units.extend(unit.into_document());
    };
    // The hooks a document holds, before and after its API, each in the file `file_of` names.
    let hooks = |kind: &str,
                 collection: &str,
                 holder: &Document,
                 route: &str,
                 query: &Document,
                 of_version: Option<&Document>,
                 file_of: &dyn Fn(List, &Document) -> Option<String>,
                 units: &mut Vec<Bson>| {
        let list_holder = of_version.unwrap_or(holder);
        for (list, role) in [(List::Pre, "PRE_HOOK"), (List::Post, "POST_HOOK")] {
            // The hooks before the code of a custom API are the ones of its version in use, the ones after it of
            // every version.
            if role == "PRE_HOOK" && of_version.is_some_and(|version| !version.get("isActive").is_some_and(is_truthy)) {
                continue;
            }
            for hook in list_holder
                .get_array(list.key())
                .map(Vec::as_slice)
                .unwrap_or_default()
                .iter()
                .filter_map(Bson::as_document)
            {
                // Only a hook which says it is active runs (`hooks::codes_of`).
                if !hook.get("isActive").is_some_and(is_truthy) {
                    continue;
                }
                let mut place = doc! { "field": "hookCode", "list": list.key(), "itemId": id_of(hook) };
                if let Some(version) = of_version {
                    place.insert("versionName", version.get("version").map_or(Bson::Null, Clone::clone));
                }
                let unit = UnitOf {
                    kind,
                    role,
                    collection,
                    holder,
                    name: format!("{} › {}", name_of(holder), name_of(hook)),
                    language: language_of(hook, holder),
                    code: code_text(hook, "hookCode"),
                    place,
                    page_route: route,
                    page_query: query.clone(),
                    public: false,
                    git_path: file_of(list, hook),
                };
                units.extend(unit.into_document());
            }
        }
    };
    // The file of a hook of a part of hooks, by the folder of the hook.
    let in_folder = |part: SyncType, folders: &Document, hook: &Document| {
        folders
            .get_str(id_of(hook))
            .ok()
            .map(|folder| code_files::hook_code_file(part, folder, hook.get_str("codeLanguage").ok()))
    };
    for api in &read.custom_apis {
        let unit = UnitOf {
            kind: "CUSTOM_API",
            role: "CUSTOM_API",
            collection: collection::CUSTOM_APIS,
            holder: api,
            name: name_of(api),
            language: language_of(api, api),
            code: code_text(api, "functionCode"),
            place: doc! { "field": "functionCode", "versioned": api.get_array("versions").is_ok_and(|versions| !versions.is_empty()) },
            page_route: "/api-info/custom-api",
            page_query: doc! { "custom_api": id_of(api) },
            public: api.get_str("apiAccessType").ok() == Some("IS_PUBLIC"),
            git_path: code_files::item_code_file(SyncType::CustomApis, api),
        };
        units.extend(unit.into_document());
        let query = doc! { "custom_api": id_of(api) };
        for version in
            api.get_array("versions").map(Vec::as_slice).unwrap_or_default().iter().filter_map(Bson::as_document)
        {
            let number = version.get("version").map(to_text).unwrap_or_default();
            let file_of = |list: List, hook: &Document| code_files::version_hook_file(api, &number, list, hook);
            hooks(
                "CUSTOM_API_HOOK",
                collection::CUSTOM_APIS,
                api,
                "/api-info/custom-api",
                &query,
                Some(version),
                &file_of,
                &mut units,
            );
        }
    }
    for (documents, (level, collection, part)) in read.hooks.iter().zip([
        ("INSTANCE", collection::INSTANCE_HOOKS, SyncType::InstanceHooks),
        ("DATABASE", collection::DATABASE_HOOKS, SyncType::DatabaseHooks),
        ("COLLECTION", collection::COLLECTION_HOOKS, SyncType::CollectionHooks),
        ("API", collection::INSTANCE_API_HOOKS, SyncType::InstanceApiHooks),
    ]) {
        for document in documents {
            let mut query =
                doc! { "database": format!("{}:{}", text(document, "instanceName"), text(document, "databaseName")) };
            if level == "COLLECTION" || level == "API" {
                query.insert(
                    "collection",
                    format!(
                        "{}:{}:{}",
                        text(document, "instanceName"),
                        text(document, "databaseName"),
                        text(document, "collectionName")
                    ),
                );
            }
            let kind = format!("{level}_HOOK");
            let file_of = |_: List, hook: &Document| in_folder(part, hook_folders, hook);
            hooks(&kind, collection, document, "/api-info/db-cell/layout", &query, None, &file_of, &mut units);
        }
    }
    // The folders of the hooks of the system APIs, named among all their documents.
    let mut system_folders = Document::new();
    for placed in crate::git::hooks::folders(crate::sites::models::Model::SystemApiHooks, &read.system_api_hooks).placed
    {
        if !placed.hook_id.is_empty() {
            system_folders.insert(placed.hook_id, placed.folder);
        }
    }
    for document in read.system_api_hooks.iter().filter(|document| document.get("active") == Some(&Bson::Boolean(true)))
    {
        let query = doc! { "system_api": given(document, "apiId") };
        let file_of = |_: List, hook: &Document| in_folder(SyncType::SystemApiHooks, &system_folders, hook);
        hooks(
            "SYSTEM_API_HOOK",
            collection::SYSTEM_API_HOOKS,
            document,
            "/api-info/system-api/layout",
            &query,
            None,
            &file_of,
            &mut units,
        );
    }
    for scheduler in &read.schedulers {
        versioned(
            "SCHEDULER",
            SyncType::Schedulers,
            collection::SCHEDULERS,
            "schedulerCode",
            "/api-info/schedulers/scheduler-layout",
            "am_scheduler",
            scheduler,
            &mut units,
        );
    }
    for event in &read.web_socket_events {
        versioned(
            "WEB_SOCKET_EVENT",
            SyncType::EventsWs,
            collection::WEB_SOCKET_EVENTS,
            "canUserConnectViaWSCode",
            "/api-info/web-socket-events",
            "am_ws_event",
            event,
            &mut units,
        );
    }
    for class in &read.utility_classes {
        versioned(
            "UTILITY_CLASS",
            SyncType::UtilityClasses,
            collection::UTILITY_CLASSES,
            "utilityClassCode",
            "/utility/utility-classes/utility-classes-internal/main",
            "utility_class",
            class,
            &mut units,
        );
    }
    for event in &read.events {
        for listener in event
            .get_array("eventListeners")
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter_map(Bson::as_document)
        {
            let unit = UnitOf {
                kind: "EVENT_LISTENER",
                role: "INTERNAL",
                collection: collection::EVENTS,
                holder: event,
                name: format!("{} › {}", name_of(event), name_of(listener)),
                language: language_of(listener, event),
                code: code_text(listener, "apiCodeStr"),
                place: doc! {
                    "field": "apiCodeStr", "list": "eventListeners", "itemId": id_of(listener),
                    "versioned": listener.get_array("versions").is_ok_and(|versions| !versions.is_empty()),
                },
                page_route: "/api-info/am-events/layout-tree",
                page_query: doc! { "am_events": id_of(event), "am_event_listener": id_of(listener) },
                public: false,
                git_path: code_files::listener_file(event, listener),
            };
            units.extend(unit.into_document());
        }
    }
    for (documents, kind, part, collection, field, route, key) in [
        (
            &read.process_initializers,
            "PROCESS_INITIALIZER",
            SyncType::ProcessInitializers,
            collection::PROCESS_INITIALIZERS,
            "processInitializerCode",
            "/api-info/process-initializers/main",
            "am_process_initializer",
        ),
        (
            &read.database_migrations,
            "DATABASE_MIGRATION",
            SyncType::DbMigrations,
            collection::DATABASE_MIGRATIONS,
            "dbMigrationScriptCode",
            "/utility/system-migration/main",
            "am_db_migration",
        ),
    ] {
        for document in documents {
            let unit = UnitOf {
                kind,
                role: "INTERNAL",
                collection,
                holder: document,
                name: name_of(document),
                language: language_of(document, document),
                code: code_text(document, field),
                place: doc! { "field": field, "versioned": false },
                page_route: route,
                page_query: doc! { key: id_of(document) },
                public: false,
                git_path: code_files::item_code_file(part, document),
            };
            units.extend(unit.into_document());
        }
    }
    // The functions of the auth providers are written in the language of the provider (its settings, `select` and
    // the rest, are TypeScript : they are no unit). A provider switched off makes no token : its code does not run.
    for provider in
        read.providers.iter().filter(|provider| !matches!(provider.get("active"), Some(Bson::Boolean(false))))
    {
        for (field, label) in [
            ("fieldsGeneratorFunCode", "Fields Generator"),
            ("customTokenGeneratorFunCode", "Token Generator"),
            ("customTokenValidatorFunCode", "Token Validator"),
        ] {
            let unit = UnitOf {
                kind: "AUTH_PROVIDER",
                role: "INTERNAL",
                collection: collection::AUTH_PROVIDERS,
                holder: provider,
                name: format!("{} ({label})", name_of(provider)),
                language: language_of(provider, provider),
                code: code_text(provider, field),
                place: doc! { "field": field, "versioned": false },
                page_route: "/permissions/auth-providers/layout",
                page_query: doc! {},
                public: false,
                git_path: code_files::provider_function_file(provider, field),
            };
            units.extend(unit.into_document());
        }
    }
    units
}

/// Everything the rules look at, read from the account and from its live databases (`buildSnapshot`), in the
/// shape of `ISecuritySnapshot`.
///
/// # Errors
///
/// When MongoDB fails.
pub async fn snapshot(
    app: &Arc<App>,
    user: &Arc<Document>,
    settings: &Document,
    warnings: &mut Vec<String>,
) -> Outcome<Document> {
    let user_id = user.get_object_id("_id").map_err(|_| Thrown::exception("The account has no id."))?;
    let read = Read::of(app, user_id).await?;

    // The collections API Maker knows, and the ones the live databases hold, when asked for.
    let mut collections = collections_of_schemas(&read.schemas, &read.instances);
    let live = settings.get("includeLiveCatalog").is_some_and(is_truthy);
    let am = crate::instance::context::of_account(app, Arc::clone(user)).await?;
    let (mut instance_infos, closed) =
        instance_infos(app, &am, &read.instances, live, &mut collections, warnings).await;
    if live {
        let of_account = (read.instances.as_slice(), read.groups.as_slice());
        read_catalogs(app, &am, of_account, (&instance_infos, &closed), &mut collections, warnings).await;
    }
    tie_to_instances(&mut instance_infos, &mut collections);

    let (hooks, hook_git_folders, hook_folders_taken) = hooks_of(&read.hooks, &read.hooks_all, warnings).await;
    let code_units = code_units_of(&read, &hook_git_folders);
    let default_secret_auth_providers = providers_of_default_secret(app, read.secret.as_ref(), warnings);
    let asked = (read.providers.as_slice(), read.groups.as_slice(), read.api_users.as_slice());
    let person_groups = groups_of_persons(app, &am, asked, false, warnings).await;

    let mut snapshot = doc! {
        "now": bson::DateTime::now(),
        "instances": instance_infos.into_iter().map(Bson::Document).collect::<Vec<_>>(),
        "collections": collections.into_iter().map(|found| Bson::Document(found.collection)).collect::<Vec<_>>(),
        "groups": groups_of(&read.groups, &read.api_users),
        "apiUsers": api_users_of(&read.api_users),
        "authProviders": providers_of(&read.providers),
        "defaultSecretAuthProviders": default_secret_auth_providers,
        "apiSettings": api_settings_of(&read.api_settings),
        "systemApiSettings": read.system_api_settings.iter().map(|setting| Bson::Document(doc! {
            "_id": to_text(&lean(setting.get("_id").unwrap_or(&Bson::Null))),
            "apiId": given(setting, "apiId"),
            "apiAccessType": given(setting, "apiAccessType"),
            "authProviders": given(setting, "authProviders"),
            "code": code_text(setting, "sysApiSettingCode"),
        })).collect::<Vec<_>>(),
        // Which of them ask for the token of a provider. Their code is among the code units.
        "webSocketEvents": read.web_socket_events.iter().map(|event| Bson::Document(doc! {
            "name": given(event, "name"),
            "authProviders": given(event, "authProviders"),
        })).collect::<Vec<_>>(),
        "hooks": hooks,
        "customApis": custom_apis_of(&read.custom_apis),
        "hookGitFolders": hook_git_folders,
        "hookFoldersTaken": hook_folders_taken,
        "codeUnits": code_units,
        "secretNames": names_of_secrets(app, read.secrets),
        "testCases": read.test_cases.iter().map(|case| Bson::Document(doc! {
            "codeLanguage": language_of(case, case),
            "code": code_text(case, "testCaseCode"),
        })).collect::<Vec<_>>(),
    };
    if let Some(names) = person_groups {
        snapshot.insert("personGroups", names.into_iter().map(Bson::String).collect::<Vec<_>>());
    }

    // The columns of the reachable collections which have no schema, read from the database.
    if live {
        fill_live_columns(app, &am, &read.instances, &mut snapshot, warnings).await;
    }
    Ok(snapshot)
}

/// Whether code reads the databases : `g.sys.db` (`/g\.sys\.db\b/`).
fn uses_sys_db(code: &str) -> bool {
    code.match_indices("g.sys.db").any(|(at, found)| {
        code[at + found.len()..].chars().next().is_none_or(|next| !(next.is_ascii_alphanumeric() || next == '_'))
    })
}

/// The columns of the collections the groups reach and which have no schema, so the owner column can be looked
/// for (`fillLiveColumns`).
async fn fill_live_columns(
    app: &Arc<App>,
    am: &crate::request::Common,
    instances: &[Document],
    snapshot: &mut Document,
    warnings: &mut Vec<String>,
) {
    let exposures = rules::exposures(&Snapshot::of(snapshot));
    let reachable: crate::FastSet<String> = snapshot
        .get_array("instances")
        .map(|items| {
            items
                .iter()
                .filter_map(Bson::as_document)
                .filter(|info| info.get_bool("reachable").unwrap_or(false))
                .map(|info| text(info, "name"))
                .collect()
        })
        .unwrap_or_default();
    // The instances by their names, the first of a name, as a search from the start finds it.
    let mut instance_named: crate::FastMap<&str, &Document> = crate::FastMap::default();
    for instance in instances {
        if let Ok(name) = instance.get_str("name") {
            instance_named.entry(name).or_insert(instance);
        }
    }
    let Ok(collections) = snapshot.get_array_mut("collections") else { return };
    // `byKey` keeps the last collection of a key.
    let mut place_of_key: crate::FastMap<String, usize> = crate::FastMap::default();
    for (at, collection) in collections.iter().enumerate() {
        if let Some(collection) = collection.as_document() {
            let key = key_of(
                &text(collection, "instanceName"),
                &text(collection, "databaseName"),
                &text(collection, "collectionName"),
            );
            place_of_key.insert(key, at);
        }
    }
    let mut read = 0;
    for (_, exposure) in exposures {
        let wanted = key_of(
            &exposure.collection.instance_name,
            &exposure.collection.database_name,
            &exposure.collection.collection_name,
        );
        let Some(found) =
            place_of_key.get(&wanted).and_then(|at| collections.get_mut(*at)).and_then(Bson::as_document_mut)
        else {
            continue;
        };
        let has_columns = found.get_array("columns").is_ok_and(|columns| !columns.is_empty());
        if found.get_bool("hasSchema").unwrap_or(false) || has_columns {
            continue;
        }
        if read >= LIVE_COLUMNS_LIMIT {
            warnings.push(format!("Columns were read for {LIVE_COLUMNS_LIMIT} collections only ; the owner column of the others could not be guessed."));
            break;
        }
        let instance_name = text(found, "instanceName");
        let Some(instance) = instance_named.get(instance_name.as_str()).copied() else {
            continue;
        };
        if !reachable.contains(&instance_name) {
            continue;
        }
        read += 1;
        let instance = Arc::new(instance.clone());
        let database = text(found, "databaseName");
        let table = text(found, "collectionName");
        let fields = async {
            let Some(engine) = app.engines.of_instance(&instance).cloned() else {
                return Err(Thrown::exception("Unknown instance type."));
            };
            let of_database = request_of_database(am, &instance, &engine, &database);
            engine.catalog().fields(app, &of_database, &database, &table).await
        };
        match tokio::time::timeout(LIVE_CATALOG_TIMEOUT, fields).await {
            Ok(Ok(fields)) => {
                let names: Vec<Bson> = fields
                    .iter()
                    .filter_map(|field| field.get("name").filter(|name| is_truthy(name)).cloned())
                    .collect();
                found.insert("columns", names);
                if instance.get_str("type").ok() == Some("MONGO_DB") && !found.get("primaryKey").is_some_and(is_truthy)
                {
                    found.insert("primaryKey", "_id");
                }
            }
            Ok(Err(thrown)) => warnings.push(format!(
                "Columns of \"{instance_name}/{database}/{table}\" could not be read : {}.",
                message_of(&thrown)
            )),
            Err(_) => {
                warnings
                    .push(format!("Columns of \"{instance_name}/{database}/{table}\" could not be read : timeout."));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_which_reads_the_database() {
        assert!(uses_sys_db("await g.sys.db.query()"));
        assert!(uses_sys_db("g.sys.db"));
        assert!(!uses_sys_db("g.sys.dbx()"));
        assert!(!uses_sys_db("g.sys.system"));
        assert!(!uses_sys_db("g.sys.db_x"));
    }

    #[test]
    fn a_schema_gives_columns_relations_and_protected_columns() {
        let schema = doc! {
            "instanceName": "pg",
            "databaseName": "shop",
            "collectionName": "public.orders",
            "properties": {
                "id": "number",
                "customer_id": { "__type": "number", "table": "public.customers" },
                "secret": { "__type": "string", "conversions": { "encryption": true } },
                "password": { "__type": "string", "conversions": { "hashing": true } },
            },
            "calculated": { "primaryKey": "id" },
        };
        let collection = collection_of_schema(&schema, &|_| Some("POSTGRE_SQL_DB".to_owned()));
        assert_eq!(collection.get_array("columns").map(Vec::len).ok(), Some(4));
        assert_eq!(
            collection.get_array("relations").ok().cloned(),
            Some(vec![Bson::Document(doc! { "column": "customer_id", "targetCollection": "public.customers" })])
        );
        assert_eq!(
            collection.get_array("hashedColumns").ok().cloned(),
            Some(vec![Bson::String("password".to_owned())])
        );
        assert_eq!(
            collection.get_array("encryptedColumns").ok().cloned(),
            Some(vec![Bson::String("secret".to_owned())])
        );
        assert_eq!(collection.get_str("primaryKey").ok(), Some("id"));
        // MongoDB keys its documents by `_id` when the schema says nothing, the other kinds say nothing.
        let mongo =
            collection_of_schema(&doc! { "instanceName": "m", "properties": {} }, &|_| Some("MONGO_DB".to_owned()));
        assert_eq!(mongo.get_str("primaryKey").ok(), Some("_id"));
        let unknown = collection_of_schema(&doc! { "instanceName": "x", "properties": {} }, &|_| None);
        assert_eq!(unknown.get("primaryKey"), Some(&Bson::Undefined));
        assert_eq!(unknown.get_str("instanceType").ok(), Some(""));
    }

    #[test]
    fn a_virtual_field_is_no_column_and_every_link_of_a_schema_is_kept() {
        let schema = doc! {
            "instanceName": "mongodb",
            "databaseName": "shop",
            "collectionName": "orders",
            "properties": {
                "_id": { "__type": "objectId", "isPrimaryKey": true },
                "customer_id": { "__type": "objectId", "collection": "customers", "column": "_id" },
                "total": "number",
                // The rows of other tables : one named by its linkers, a list, one in another database, one pointing at
                // the users table (never a column a person owns rows by).
                "items": {
                    "__type": "objectId", "isVirtualField": true, "collection": "order_items",
                    "s_columnVirtualLinker": "_id", "t_columnVirtualLinker": "order_id",
                },
                "notes": [{ "__type": "objectId", "isVirtualField": true, "table": "order_notes" }],
                "archived": { "__type": "objectId", "isVirtualField": true, "database": "archive", "collection": "orders" },
                "buyers": { "__type": "objectId", "isVirtualField": true, "collection": "customers" },
            },
        };
        let collection = collection_of_schema(&schema, &|_| Some("MONGO_DB".to_owned()));
        let texts = |name: &str| -> Vec<String> {
            collection.get_array(name).map(|items| items.iter().map(to_text).collect()).unwrap_or_default()
        };
        assert_eq!(texts("columns"), ["_id", "customer_id", "total"]);
        assert_eq!(
            collection.get_array("relations").ok().cloned(),
            Some(vec![Bson::Document(doc! { "column": "customer_id", "targetCollection": "customers" })])
        );
        let links: Vec<Document> =
            collection.get_array("links").expect("links").iter().filter_map(Bson::as_document).cloned().collect();
        assert_eq!(
            links,
            [
                doc! { "field": "customer_id", "isVirtual": false, "targetCollection": "customers", "column": "_id" },
                doc! {
                    "field": "items", "isVirtual": true, "targetCollection": "order_items",
                    "sourceColumn": "_id", "targetColumn": "order_id",
                },
                doc! { "field": "notes", "isVirtual": true, "targetCollection": "order_notes" },
                doc! {
                    "field": "archived", "isVirtual": true, "targetCollection": "orders", "targetDatabase": "archive",
                },
                doc! { "field": "buyers", "isVirtual": true, "targetCollection": "customers" },
            ]
        );
        // The report reads them back as they were written.
        let read = rules::Collection::of(&collection);
        assert_eq!(read.links.len(), 5);
        assert_eq!(read.links[1].target_column.as_deref(), Some("order_id"));
        assert_eq!(read.links[3].database.as_deref(), Some("archive"));
        assert_eq!(read.to_document().get_array("links").ok(), collection.get_array("links").ok());
    }

    #[test]
    fn the_git_files_of_a_report() {
        let stored = doc! {
            "_id": bson::oid::ObjectId::new(),
            "guid": "g",
            "name": REPORT_NAME,
            "formatVersion": 1,
            "generatedAt": bson::DateTime::from_millis(0),
            "summary": { "score": 100, "grade": "A", "gradeLabel": "Well protected", "open": 0, "skipped": 0, "fixed": 0, "counts": {} },
            "findings": [],
            "skipped": { "k": { "key": "k", "reason": "fine" } },
            "actionLog": [],
            "settings": { "autoScan": true },
            "digest": "d",
            "user": bson::oid::ObjectId::new(),
            "active": true,
            "createdAt": bson::DateTime::from_millis(0),
            "updatedAt": bson::DateTime::from_millis(0),
            "__v": 0,
        };
        let files = git_files(&stored).expect("files");
        let names: Vec<&str> = files.iter().map(|(path, _)| path.as_str()).collect();
        // The folder a commit writes them to : the local client and git put them in one place.
        assert_eq!(
            names,
            [
                "/repo/src/api_security_report/README.md",
                "/repo/src/api_security_report/report.md",
                "/repo/src/api_security_report/actions.yaml",
                "/repo/src/api_security_report/report.yaml",
            ]
        );
        let yaml = String::from_utf8(files[3].1.clone()).expect("text");
        let keys: Vec<&str> =
            yaml.lines().filter(|line| !line.starts_with(' ')).filter_map(|line| line.split(':').next()).collect();
        // Sorted, without what is local to the server or made by mongoose, what the files of the findings say, and the
        // moment of the scan : a scan which finds nothing new changes no file.
        assert_eq!(keys, ["active", "formatVersion", "name", "summary"]);
        let actions = String::from_utf8(files[2].1.clone()).expect("text");
        assert!(actions.contains("reason: fine"));
    }

    #[test]
    fn stored_values_have_no_undefined() {
        let body = doc! { "a": Bson::Undefined, "b": [{ "c": Bson::Undefined }], "d": 1 };
        assert_eq!(body_to_store(body), doc! { "b": [{ "c": Bson::Null }], "d": 1 });
    }

    fn texts(values: &[&str]) -> Vec<Bson> {
        values.iter().map(|value| Bson::String((*value).to_owned())).collect()
    }

    #[test]
    fn the_type_of_an_instance_is_the_one_of_the_last_of_its_name() {
        let instances = [
            doc! { "name": "a", "type": "MONGO_DB" },
            doc! { "name": "b", "type": "MYSQL" },
            doc! { "name": "a", "type": "MARIA_DB" },
            doc! { "name": "untyped" },
            doc! { "name": 5, "type": "POSTGRESQL" },
        ];
        assert_eq!(type_of(&instances, "a").as_deref(), Some("MARIA_DB"));
        assert_eq!(type_of(&instances, "b").as_deref(), Some("MYSQL"));
        // An instance which says no type has the type JavaScript reads there.
        assert_eq!(type_of(&instances, "untyped").as_deref(), Some("undefined"));
        assert_eq!(type_of(&instances, "nowhere"), None);
        assert_eq!(type_of(&instances, "5"), None, "a name is a text");
        assert_eq!(type_of(&[], "a"), None);
    }

    #[test]
    fn a_collection_is_kept_once_and_replaced_only_when_asked() {
        let found = |key: &str, mark: i32| Found { key: key.to_owned(), collection: doc! { "mark": mark } };
        let mut collections = Vec::new();
        put(&mut collections, found("a", 1), false);
        put(&mut collections, found("b", 2), true);
        // Known already : left as it is, or replaced where it stands.
        put(&mut collections, found("a", 3), false);
        assert_eq!(
            collections.iter().map(|found| found.collection.get_i32("mark").ok()).collect::<Vec<_>>(),
            [Some(1), Some(2)]
        );
        put(&mut collections, found("a", 4), true);
        put(&mut collections, found("c", 5), false);
        let kept: Vec<(&str, Option<i32>)> =
            collections.iter().map(|found| (found.key.as_str(), found.collection.get_i32("mark").ok())).collect();
        assert_eq!(kept, [("a", Some(4)), ("b", Some(2)), ("c", Some(5))]);
    }

    #[test]
    fn the_collections_of_the_schemas_are_the_last_schema_of_each_in_the_place_of_the_first() {
        let instances = [doc! { "name": "m", "type": "MONGO_DB" }, doc! { "name": "pg", "type": "POSTGRESQL" }];
        let schema = |instance: &str, table: &str, column: &str| {
            doc! { "instanceName": instance, "databaseName": "shop", "collectionName": table, "properties": { column: {} } }
        };
        let schemas = [
            schema("m", "orders", "first"),
            schema("pg", "orders", "of_pg"),
            schema("m", "orders", "second"),
            schema("gone", "orders", "x"),
            doc! {},
        ];
        let collections = collections_of_schemas(&schemas, &instances);
        let seen: Vec<(String, String, Vec<Bson>)> = collections
            .iter()
            .map(|found| {
                let collection = &found.collection;
                (
                    text(collection, "instanceName"),
                    text(collection, "instanceType"),
                    collection.get_array("columns").cloned().unwrap_or_default(),
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                ("m".to_owned(), "MONGO_DB".to_owned(), texts(&["second"])),
                ("pg".to_owned(), "POSTGRESQL".to_owned(), texts(&["of_pg"])),
                // A schema of an instance which is not there, and one which names nothing : kept, without a type.
                ("gone".to_owned(), String::new(), texts(&["x"])),
                ("undefined".to_owned(), String::new(), Vec::new()),
            ]
        );
        assert_eq!(collections[0].key, key_of("m", "shop", "orders"));
        assert_eq!(collections[3].key, key_of("undefined", "undefined", "undefined"));
        assert!(collections_of_schemas(&[], &instances).is_empty());
    }

    #[test]
    fn an_instance_is_told_by_its_id_its_name_and_its_type_before_it_is_listed() {
        let id = ObjectId::parse_str("65a000000000000000000001").expect("an id");
        let info = instance_info(&doc! { "_id": id, "name": "m", "type": "MONGO_DB", "host": "nowhere" });
        let expected = doc! { "_id": "65a000000000000000000001", "name": "m", "type": "MONGO_DB", "reachable": false, "databases": [] };
        assert_eq!(info, expected);
        let bare = instance_info(&doc! {});
        assert_eq!(bare.get_str("_id").ok(), Some("null"));
        assert_eq!((bare.get("name"), bare.get("type")), (Some(&Bson::Undefined), Some(&Bson::Undefined)));
    }

    #[test]
    fn collections_get_the_id_of_their_instance_and_their_database_is_listed_there_once() {
        let mut infos = vec![
            doc! { "_id": "i1", "name": "m", "databases": ["shop"] },
            doc! { "_id": "i2", "name": "pg", "databases": [] },
            // A second instance of a name : the first one is the one of the name.
            doc! { "_id": "i3", "name": "m", "databases": [] },
            doc! { "_id": "i4", "name": "odd", "databases": "no list" },
        ];
        let found = |instance: &str, database: Bson, table: &str| Found {
            key: String::new(),
            collection: doc! { "instanceName": instance, "databaseName": database, "collectionName": table },
        };
        let mut collections = vec![
            found("m", Bson::from("shop"), "orders"),
            found("m", Bson::from("crm"), "people"),
            found("m", Bson::from("crm"), "notes"),
            found("pg", Bson::from("shop"), "public.invoices"),
            found("pg", Bson::Int32(5), "a"),
            found("pg", Bson::Int32(5), "b"),
            found("gone", Bson::from("x"), "y"),
            found("odd", Bson::from("x"), "y"),
        ];
        tie_to_instances(&mut infos, &mut collections);
        let ids: Vec<Option<&str>> =
            collections.iter().map(|found| found.collection.get_str("instanceId").ok()).collect();
        assert_eq!(ids, [Some("i1"), Some("i1"), Some("i1"), Some("i2"), Some("i2"), Some("i2"), None, Some("i4")]);
        assert_eq!(infos[0].get_array("databases").ok(), Some(&texts(&["shop", "crm"])));
        // A database which is no text is listed as what it is, once.
        assert_eq!(infos[1].get_array("databases").ok(), Some(&vec![Bson::from("shop"), Bson::Int32(5)]));
        assert_eq!(infos[2].get_array("databases").map(Vec::len).ok(), Some(0));
        assert_eq!(infos[3].get_str("databases").ok(), Some("no list"));
    }

    #[tokio::test]
    async fn the_hooks_of_every_level_are_read_with_what_their_code_does() {
        let hook_id = ObjectId::parse_str("65a0000000000000000000aa").expect("an id");
        let doc_id = ObjectId::parse_str("65a0000000000000000000bb").expect("an id");
        let scoping =
            "g.req.query.find = { $and: [g.req.query.find || {}, { customer_id: g.req.auth.authAMDB._id }] };";
        let levels = [
            vec![doc! { "_id": doc_id, "name": "of the instance", "instanceName": "m", "preHooks": [
                { "_id": hook_id, "name": "scope", "hookCode": scoping, "isActive": false, "groupNames": ["app"] },
            ] }],
            vec![
                doc! { "_id": "d2", "name": "", "guid": "a-guid", "instanceName": "m", "databaseName": "shop", "preHooks": [
                    { "name": "on bun", "hookCode": "g.req.query.find = { user_id: g.req.auth.authAMDB._id };", "codeLanguage": "typescript", "codeRuntime": "bun" },
                    { "name": "empty", "hookCode": "  ", "codeLanguage": "javascript" },
                    { "name": "in cobol", "hookCode": "DISPLAY 'HELLO'.", "codeLanguage": "cobol" },
                ] },
            ],
            vec![
                doc! { "_id": "d3", "instanceName": "m", "databaseName": "shop", "collectionName": "orders", "preHooks": [
                    { "_id": "h3", "name": "broken", "hookCode": "const = ;" },
                    { "_id": "h4", "name": "js", "hookCode": "", "hookCodeJS": "var a = 1;", "codeLanguage": " ", "groupNames": [] },
                    "no hook", 5,
                ] },
            ],
            vec![
                doc! { "_id": "d4", "name": "one api", "apiId": "SCHEMA_GET_ALL", "preHooks": "no list" },
                doc! { "_id": "d5", "name": "none" },
            ],
        ];
        let mut warnings = Vec::new();
        let (hooks, folders, taken) = hooks_of(&levels, &levels, &mut warnings).await;
        let hooks: Vec<&Document> = hooks.iter().filter_map(Bson::as_document).collect();
        let seen: Vec<(&str, &str, &str)> = hooks
            .iter()
            .map(|hook| {
                (
                    hook.get_str("level").unwrap_or("?"),
                    hook.get_str("docId").unwrap_or("?"),
                    hook.get_str("name").unwrap_or("?"),
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                ("INSTANCE", "65a0000000000000000000bb", "scope"),
                ("DATABASE", "d2", "on bun"),
                ("DATABASE", "d2", "empty"),
                ("DATABASE", "d2", "in cobol"),
                ("COLLECTION", "d3", "broken"),
                ("COLLECTION", "d3", "js"),
            ]
        );
        // The first : where it is, what it is, and what its code was found to do.
        let scope = hooks[0];
        assert_eq!(scope.get_str("hookId").ok(), Some("65a0000000000000000000aa"));
        assert_eq!(scope.get_str("docName").ok(), Some("of the instance"));
        assert_eq!(
            (scope.get_str("instanceName").ok(), scope.get("databaseName")),
            (Some("m"), Some(&Bson::Undefined))
        );
        assert_eq!(scope.get_str("codeLanguage").ok(), Some("typescript"));
        assert_eq!(scope.get_bool("isActive").ok(), Some(false));
        assert_eq!(scope.get_array("groupNames").ok(), Some(&texts(&["app"])));
        assert_eq!(scope.get_str("code").ok(), Some(scoping));
        let analysis = scope.get_document("analysis").expect("an analysis");
        assert_eq!(analysis.get_array("identities").ok(), Some(&texts(&["authAMDB"])));
        assert_eq!(
            (analysis.get_bool("scopesQueryFind").ok(), analysis.get_str("mergeStyle").ok()),
            (Some(true), Some("AND"))
        );
        // A hook without an id, for every group, which does not say it is active : it does not run, as a request
        // reads it (only a hook whose `isActive` is true runs).
        assert_eq!(hooks[1].get_str("hookId").ok(), Some("undefined"));
        assert_eq!(
            (hooks[1].get_bool("isActive").ok(), hooks[1].get_array("groupNames").map(Vec::len).ok()),
            (Some(false), Some(0))
        );
        // The name of a document : its name, else its guid, else nothing.
        assert_eq!(hooks[1].get_str("docName").ok(), Some("a-guid"));
        assert_eq!(hooks[4].get("docName"), Some(&Bson::Undefined));
        // The folders of the hooks in git, by their ids : a folder each, named by the hook. A hook without an id has
        // none to be found by.
        assert_eq!(folders, doc! { "65a0000000000000000000aa": "scope", "h3": "broken", "h4": "js" });
        // The folders of each level, of the hooks with an id or without : a hook added gets another one.
        assert_eq!(
            taken,
            doc! {
                "INSTANCE": ["scope"], "DATABASE": ["on_bun", "empty", "in_cobol"],
                "COLLECTION": ["broken", "js", "hook", "hook--orders"], "API": [],
            }
        );
        // The code of every runtime is read : this hook on Bun reads the person and writes the filter of get-all. Its
        // runtime and its place in its list are kept.
        let on_bun = hooks[1].get_document("analysis").expect("an analysis");
        assert_eq!(on_bun.get_array("identities").ok(), Some(&texts(&["authAMDB"])));
        assert_eq!(on_bun.get_bool("scopesQueryFind").ok(), Some(true));
        assert_eq!(hooks[1].get_str("codeLanguage").ok(), Some("typescript"));
        assert_eq!((hooks[1].get_str("codeRuntime").ok(), hooks[1].get_i64("order").ok()), (Some("bun"), Some(0)));
        assert_eq!((hooks[3].get("codeRuntime"), hooks[3].get_i64("order").ok()), (None, Some(2)));
        // JavaScript where TypeScript is empty, and a language which is blank is TypeScript.
        assert_eq!(
            (hooks[5].get_str("code").ok(), hooks[5].get_str("codeLanguage").ok()),
            (Some("var a = 1;"), Some("typescript"))
        );
        // A language API Maker does not run is told, and so is code which does not parse. An empty one is not told.
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert_eq!(
            warnings[0],
            "Pre-hook \"in cobol\" (database level, a-guid) is written in \"cobol\", a language which is not supported : the report takes it as a hook which limits no rows."
        );
        assert!(
            warnings[1].starts_with("Pre-hook \"broken\" (collection level, undefined) did not parse : "),
            "{warnings:?}"
        );
        assert!(warnings[1].ends_with(". Its verdict may be wrong."), "{warnings:?}");
        // Nothing : nothing.
        let none = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
        let (hooks, folders, taken) = hooks_of(&none, &none, &mut warnings).await;
        assert!(hooks.is_empty() && folders.is_empty() && warnings.len() == 2);
        assert!(taken.values().all(|folders| folders.as_array().is_some_and(Vec::is_empty)));
        assert_eq!(HOOK_LEVELS, ["INSTANCE", "DATABASE", "COLLECTION", "API"]);
    }

    #[tokio::test]
    async fn the_providers_of_the_default_secret_are_a_list_or_nothing() {
        let key = [("am__passDBEncryptDecrypt", crate::testing::DB_KEY)];
        let (app, _root) = crate::testing::app_with(&key).await;
        let secret = |keys: &str| {
            let keys = app.encrypt_for_database(keys).expect("encrypted");
            Arc::new(doc! { "_id": ObjectId::new(), "name": "default", "keys": keys })
        };
        let read = |keys: &str| {
            let mut warnings = Vec::new();
            let providers = providers_of_default_secret(&app, Some(&secret(keys)), &mut warnings);
            (providers, warnings)
        };
        let none: Vec<String> = Vec::new();
        assert_eq!(read(r#"{"common":{"authProviders":["a","b"]}}"#), (Bson::Array(texts(&["a", "b"])), none.clone()));
        // One name is a list of one name.
        assert_eq!(read(r#"{"common":{"authProviders":"a"}}"#), (Bson::Array(texts(&["a"])), none.clone()));
        // Nothing named, or what is no name : nothing, and nothing to tell.
        for keys in [
            r#"{"common":{}}"#,
            r#"{"other":1}"#,
            r#"{"common":{"authProviders":5}}"#,
            r#"{"common":{"authProviders":null}}"#,
            "[1,2]",
        ] {
            assert_eq!(read(keys), (Bson::Null, none.clone()), "{keys}");
        }
        // A secret which is not there, and one which can not be read : told.
        let mut warnings = Vec::new();
        assert_eq!(providers_of_default_secret(&app, None, &mut warnings), Bson::Null);
        assert_eq!(warnings, ["No default secret found : the person token requirement could not be read."]);
        let (providers, warnings) = read("{oops");
        assert_eq!(providers, Bson::Null);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].starts_with("The default secret could not be read : "), "{warnings:?}");
        let unreadable = Arc::new(doc! { "_id": ObjectId::new(), "keys": "kept by another installation" });
        let mut warnings = Vec::new();
        assert_eq!(providers_of_default_secret(&app, Some(&unreadable), &mut warnings), Bson::Null);
        assert_eq!(warnings, ["The default secret could not be read : Unable to read secret data.."]);
    }

    #[test]
    fn groups_and_api_users_are_read_with_who_is_in_which_group() {
        let users = [
            doc! { "_id": "u1", "guid": "01M5S00000000000000000000A", "name": "App", "username": "app", "groupNames": ["g", "h"], "active": true },
            doc! { "_id": "u2", "name": "Named only", "username": "", "groupNames": ["g"] },
            doc! { "_id": "u3", "name": "Off", "username": "off", "groupNames": ["g"], "active": false },
            doc! { "_id": "u4", "groupNames": "g" },
        ];
        let groups = [
            doc! { "_id": "g1", "name": "g", "active": true, "apisRegex": { "allFields": true }, "queryParams": { "instanceNames": ["m"] } },
            doc! { "_id": "g2", "name": "h", "active": false, "apisRegex": null },
            doc! { "name": "nobody" },
            doc! {},
        ];
        let read = groups_of(&groups, &users);
        assert_eq!(
            read[0],
            // Who is in the group and is not switched off, by the user name, else by the name.
            Bson::Document(doc! {
                "_id": "g1", "name": "g", "active": true, "apisRegex": { "allFields": true },
                "queryParams": { "instanceNames": ["m"] }, "fields": {}, "apiUserNames": ["app", "Named only"],
            })
        );
        assert_eq!(
            read[1],
            Bson::Document(
                doc! { "_id": "g2", "name": "h", "active": false, "apisRegex": {}, "queryParams": {}, "fields": {}, "apiUserNames": ["app"] }
            )
        );
        // A group is on unless it says it is off.
        assert_eq!(
            read[2],
            Bson::Document(
                doc! { "_id": "null", "name": "nobody", "active": true, "apisRegex": {}, "queryParams": {}, "fields": {}, "apiUserNames": [] }
            )
        );
        // A group without a name : nobody names it.
        let nameless = read[3].as_document().expect("a group");
        assert_eq!(nameless.get("name"), Some(&Bson::Undefined));
        assert_eq!(nameless.get_array("apiUserNames").map(Vec::len).ok(), Some(0));

        let read = api_users_of(&users);
        assert_eq!(
            read[0],
            Bson::Document(
                doc! { "_id": "u1", "guid": "01M5S00000000000000000000A", "name": "App", "username": "app", "groupNames": ["g", "h"], "active": true }
            )
        );
        assert_eq!(
            read[1],
            Bson::Document(
                doc! { "_id": "u2", "guid": Bson::Undefined, "name": "Named only", "username": "", "groupNames": ["g"], "active": true }
            )
        );
        assert_eq!(read[2].as_document().and_then(|user| user.get_bool("active").ok()), Some(false));
        // Groups which are no list are kept as they were written.
        assert_eq!(
            read[3],
            Bson::Document(
                doc! { "_id": "u4", "guid": Bson::Undefined, "name": Bson::Undefined, "username": Bson::Undefined, "groupNames": "g", "active": true }
            )
        );
        assert!(groups_of(&[], &users).is_empty() && api_users_of(&[]).is_empty());
    }

    #[test]
    fn providers_settings_and_custom_apis_are_read_as_the_rules_take_them() {
        let id = ObjectId::parse_str("65a0000000000000000000cc").expect("an id");
        let providers = providers_of(&[
            doc! {
                "_id": id, "name": "users", "generatorType": "DB_TOKEN_GENERATOR", "instance": "m", "database": "shop",
                "collection": "customers", "table": "ignored", "usernameColumn": "email", "passwordColumn": "password",
                "passwordChangedAtColumn": "changedAt", "groupsColumn": "groups", "select": { "email": 1 },
                "condition": { "active": true }, "expiresInSeconds": 60, "sourceFieldOfUniqueId": "sub",
                "groupsDataSource": { "collection": "roles" }, "secretOfNoUse": "x",
                "dbTokenGeneratorCode": "let generator = { select: { email: 1 } };",
            },
            doc! { "name": "sql", "active": false, "collection": "", "table": "public.users", "groupsDataSource": { "table": "roles" } },
            doc! { "name": "bare", "groupsDataSource": { "collection": "" } },
        ]);
        assert_eq!(
            providers[0],
            Bson::Document(doc! {
                "_id": "65a0000000000000000000cc", "name": "users", "generatorType": "DB_TOKEN_GENERATOR", "active": true,
                "instance": "m", "database": "shop", "collection": "customers", "usernameColumn": "email",
                "passwordColumn": "password", "passwordChangedAtColumn": "changedAt", "groupsColumn": "groups",
                "select": { "email": 1 }, "condition": { "active": true }, "expiresInSeconds": 60,
                "sourceFieldOfUniqueId": "sub", "hasGroupsDataSource": true,
                "clientId": Bson::Undefined, "audience": Bson::Undefined, "issuer": Bson::Undefined, "tenant": Bson::Undefined,
                // What it is, as code : the fix which carries a column in its token changes it.
                "code": "let generator = { select: { email: 1 } };",
            })
        );
        // Which application a token of Google or Azure has to be made for.
        let sso = providers_of(&[
            doc! { "name": "google", "generatorType": "GOOGLE", "clientId": ["a", "b"] },
            doc! { "name": "azure", "generatorType": "AZURE", "audience": "", "issuer": "https://i", "tenant": "common" },
        ]);
        let field = |at: usize, name: &str| sso[at].as_document().and_then(|provider| provider.get(name)).cloned();
        assert_eq!(field(0, "clientId"), Some(Bson::Array(vec![Bson::from("a"), Bson::from("b")])));
        assert_eq!(
            (field(1, "audience"), field(1, "issuer"), field(1, "tenant")),
            (Some(Bson::from("")), Some(Bson::from("https://i")), Some(Bson::from("common")))
        );
        // The users table of a provider of an SQL database is its `table`.
        let sql = providers[1].as_document().expect("a provider");
        assert_eq!((sql.get_str("collection").ok(), sql.get_bool("active").ok()), (Some("public.users"), Some(false)));
        assert_eq!(sql.get_bool("hasGroupsDataSource").ok(), Some(true));
        let bare = providers[2].as_document().expect("a provider");
        assert_eq!(
            (bare.get("collection"), bare.get_bool("hasGroupsDataSource").ok()),
            (Some(&Bson::Undefined), Some(false))
        );
        assert_eq!((bare.get("select"), bare.get_bool("active").ok()), (Some(&Bson::Undefined), Some(true)));

        let settings = api_settings_of(&[
            doc! { "_id": "s1", "name": "s", "instanceName": "m", "databaseName": "shop", "collectionName": "orders", "apiId": "SCHEMA_GET_ALL", "apiAccessType": "IS_PUBLIC", "authProviders": ["users"], "enableCaching": true, "acceptOnlyEncryptedData": false, "instanceApiSettingCode": "the code", "more": 1 },
            doc! {},
        ]);
        assert_eq!(
            settings[0],
            Bson::Document(
                doc! { "_id": "s1", "name": "s", "instanceName": "m", "databaseName": "shop", "collectionName": "orders", "apiId": "SCHEMA_GET_ALL", "apiAccessType": "IS_PUBLIC", "authProviders": ["users"], "enableCaching": true, "acceptOnlyEncryptedData": false, "code": "the code" }
            )
        );
        let empty = settings[1].as_document().expect("settings");
        assert_eq!(empty.get_str("_id").ok(), Some("null"));
        // Settings without code have none : the fixes of their access find nothing to change.
        assert_eq!(empty.get_str("code").ok(), Some(""));
        assert!(
            empty.iter().skip(1).filter(|(name, _)| *name != "code").all(|(_, value)| *value == Bson::Undefined),
            "{empty}"
        );

        let apis = custom_apis_of(&[
            doc! { "_id": "c1", "name": "report", "path": "/report", "requestMethod": "POST", "apiAccessType": "IS_PUBLIC", "authProviders": ["users"], "functionCode": "return g.sys.db.gen.getAllGen({});", "functionBasicInfo": "the basic info" },
            // The code of any version counts, and what only begins like it does not.
            doc! { "_id": "c2", "name": "versions", "functionCode": "", "versions": [{ "apiCodeStr": "g.sys.dbx" }, { "apiCodeStr": "await g.sys.db\n.x" }, 5] },
            doc! { "_id": "c3", "name": "other", "functionCode": "g.sys.system.x()", "versions": [{ "apiCodeStr": "g.sys.dbx" }, {}] },
            doc! {},
        ]);
        assert_eq!(
            apis[0],
            Bson::Document(
                doc! { "_id": "c1", "name": "report", "path": "/report", "requestMethod": "POST", "apiAccessType": "IS_PUBLIC", "authProviders": ["users"], "usesSysDb": true, "codeLanguage": "typescript", "basicInfo": "the basic info" }
            )
        );
        let uses: Vec<Option<bool>> =
            apis.iter().map(|api| api.as_document().and_then(|api| api.get_bool("usesSysDb").ok())).collect();
        assert_eq!(uses, [Some(true), Some(true), Some(false), Some(false)]);
        assert_eq!(apis[1].as_document().and_then(|api| api.get("path")), Some(&Bson::Undefined));
    }

    /// Every piece of code names the file of the repository a commit writes it to : the version in use of an item, a
    /// hook by the folder of its part, a listener, a function of a provider. A hook of a system API is named among all
    /// the documents of the part, and only the hooks of the documents which are on are read.
    #[test]
    fn every_piece_of_code_names_its_file_in_the_repository() {
        let version = |code: &str| doc! { "name": "Original", "version": "-1", "isActive": true, "apiCodeStr": code, "preHooks": [], "postHooks": [] };
        let read = Read {
            instances: Vec::new(),
            schemas: Vec::new(),
            groups: Vec::new(),
            api_users: Vec::new(),
            providers: vec![
                doc! { "_id": "p1", "name": "tokens", "codeLanguage": "javascript", "fieldsGeneratorFunCode": "fields" },
            ],
            api_settings: Vec::new(),
            system_api_settings: Vec::new(),
            hooks: [
                Vec::new(),
                Vec::new(),
                vec![
                    doc! { "_id": "d1", "instanceName": "m", "databaseName": "shop", "collectionName": "orders", "active": true, "preHooks": [{ "_id": "h1", "name": "Row scope - orders", "isActive": true, "codeLanguage": "typescript", "hookCode": "hook" }] },
                ],
                Vec::new(),
            ],
            hooks_all: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
            custom_apis: vec![doc! {
                "_id": "a1", "name": "orders report", "codeLanguage": "javascript", "functionCode": "api",
                "versions": [{ "name": "Original", "version": "-1", "isActive": true, "apiCodeStr": "api", "preHooks": [{ "_id": "v1", "name": "check", "isActive": true, "hookCode": "hook" }], "postHooks": [] }],
            }],
            secret: None,
            secrets: Vec::new(),
            system_api_hooks: vec![
                doc! { "_id": "s1", "apiId": "GET_TOKEN", "active": true, "preHooks": [{ "_id": "y1", "name": "audit", "isActive": true, "hookCode": "on" }] },
                doc! { "_id": "s2", "apiId": "EMIT_EVENT", "active": false, "preHooks": [{ "_id": "y2", "name": "audit", "isActive": true, "hookCode": "off" }] },
            ],
            schedulers: vec![doc! { "_id": "c1", "name": "nightly", "schedulerCode": "x", "versions": [version("x")] }],
            events: vec![
                doc! { "_id": "e1", "name": "orders/created", "eventListeners": [{ "_id": "l1", "name": "notify", "apiCodeStr": "y", "versions": [version("y")] }] },
            ],
            web_socket_events: Vec::new(),
            utility_classes: vec![
                doc! { "_id": "u1", "name": "Tax", "folderPath": "utils/", "utilityClassCode": "z", "versions": [version("z")] },
            ],
            process_initializers: vec![doc! { "_id": "i1", "name": "warm up", "processInitializerCode": "w" }],
            database_migrations: vec![
                doc! { "_id": "m1", "name": "add index", "codeLanguage": "typescript", "dbMigrationScriptCode": "m" },
            ],
            test_cases: Vec::new(),
        };
        let units = code_units_of(&read, &doc! { "h1": "Row_scope-orders" });
        let files: Vec<(String, Option<String>)> = units
            .iter()
            .filter_map(Bson::as_document)
            .map(|unit| (text(unit, "kind"), unit.get_str("gitPath").ok().map(str::to_owned)))
            .collect();
        let file = |path: &str| Some(path.to_owned());
        assert_eq!(
            files,
            [
                ("CUSTOM_API".to_owned(), file("src/custom_apis/orders_report/orders_report.ts")),
                ("CUSTOM_API_HOOK".to_owned(), file("src/custom_apis/orders_report/pre-hooks/check.ts")),
                ("COLLECTION_HOOK".to_owned(), file("src/collection_hooks/Row_scope-orders/Row_scope-orders.ts")),
                ("SYSTEM_API_HOOK".to_owned(), file("src/system_api_hooks/audit/audit.ts")),
                ("SCHEDULER".to_owned(), file("src/schedulers/nightly/nightly.ts")),
                ("UTILITY_CLASS".to_owned(), file("src/utility_classes/utils---Tax/Tax.ts")),
                ("EVENT_LISTENER".to_owned(), file("src/events/orders-created/listeners/notify/notify.ts")),
                ("PROCESS_INITIALIZER".to_owned(), file("src/process_initializers/warm_up/warm_up.ts")),
                ("DATABASE_MIGRATION".to_owned(), file("src/database_migrations/add_index/add_index.ts")),
                ("AUTH_PROVIDER".to_owned(), file("src/auth_providers/tokens/tokens.fg.ts")),
            ]
        );
    }

    const SCOPING_HOOK: &str = "const me = g.req.auth.authAMDB.customer_id;\nif (!g.req.isApiRequestFromUser) return;\ng.req.query.find = { $and: [g.req.query.find || {}, { customer_id: me }] };\ng.req.body.find = { ...g.req.body.find, customer_id: me };\n";

    /// What an account keeps in API Maker's own database, list by list : two instances of one name, schemas which
    /// describe a collection twice, groups and API users which are off, providers of both kinds of database, hooks of
    /// every level and of several languages, custom APIs with versions.
    fn kept() -> Document {
        doc! {
            "instances": [
                { "name": "mongodb", "type": "MONGO_DB", "dbName": "shop" },
                { "name": "pg", "type": "POSTGRESQL", "dbName": "postgres" },
                { "name": "mongodb", "type": "MYSQL" },
            ],
            "schemas": [
                {
                    "instanceName": "mongodb", "databaseName": "shop", "collectionName": "orders",
                    "properties": {
                        "_id": { "__type": "objectId" },
                        "customer_id": { "__type": "objectId", "collection": "customers" },
                        "total": { "__type": "number" },
                        "card": { "__type": "string", "conversions": { "encryption": true } },
                    },
                    "calculated": { "primaryKey": "_id" },
                },
                {
                    "instanceName": "mongodb", "databaseName": "shop", "collectionName": "customers",
                    "properties": {
                        "_id": {}, "email": { "__type": "string" },
                        "password": { "__type": "string", "conversions": { "hashing": true } },
                        "groups": [],
                    },
                },
                {
                    "instanceName": "pg", "databaseName": "shop", "collectionName": "public.invoices",
                    "properties": { "id": {}, "owner_id": { "table": "public.users" } },
                    "calculated": { "primaryKey": "id" },
                },
                { "instanceName": "mongodb", "databaseName": "shop", "collectionName": "orders", "properties": { "_id": {} } },
                { "instanceName": "nowhere", "databaseName": "x", "collectionName": "y" },
            ],
            "groups": [
                {
                    "name": "shop_app", "active": true, "apisRegex": { "allFields": true },
                    "queryParams": {
                        "instanceNames": ["mongodb"], "databaseNames": ["mongodb:shop"],
                        "collectionNames": ["mongodb:shop:orders"],
                        "supportedApiNames": ["mongodb:shop:orders:SCHEMA_GET_ALL", "mongodb:shop:orders:SCHEMA_POST_AGGREGATE"],
                    },
                },
                { "name": "old", "active": false },
                { "name": "everything", "apisRegex": { "allInstances": true } },
            ],
            "apiUsers": [
                { "name": "app", "username": "app_user", "groupNames": ["shop_app", "everything"], "active": true },
                { "name": "gone", "groupNames": ["shop_app"], "active": false },
                { "name": "nameless", "username": "", "groupNames": ["old"] },
            ],
            "providers": [
                {
                    "name": "users_token", "generatorType": "DB_TOKEN_GENERATOR", "active": true, "instance": "mongodb",
                    "database": "shop", "collection": "customers", "usernameColumn": "email", "passwordColumn": "password",
                    "passwordChangedAtColumn": "changedAt", "groupsColumn": "groups", "select": { "_id": 1, "email": 1 },
                    "condition": { "active": true }, "expiresInSeconds": 3600,
                    "groupsDataSource": { "collection": "roles" },
                },
                { "name": "sql_users", "generatorType": "DB_TOKEN_GENERATOR", "table": "public.users", "collection": "", "groupsDataSource": { "table": "roles" } },
                { "name": "google", "generatorType": "GOOGLE", "active": false, "sourceFieldOfUniqueId": "sub" },
            ],
            "apiSettings": [
                { "name": "s1", "instanceName": "mongodb", "databaseName": "shop", "collectionName": "orders", "apiId": "__COLLECTION_SETTINGS__", "authProviders": ["users_token"], "enableCaching": true },
                { "name": "s2", "instanceName": "mongodb", "databaseName": "shop", "collectionName": "orders", "apiId": "SCHEMA_GET_ALL", "apiAccessType": "IS_PUBLIC" },
            ],
            "instanceHooks": [
                { "name": "of the instance", "instanceName": "mongodb", "preHooks": [
                    { "_id": ObjectId::parse_str("65a000000000000000000001").unwrap_or_default(), "name": "everywhere", "hookCode": "g.req.query.find = {};", "isActive": false },
                ] },
            ],
            "databaseHooks": [
                { "guid": "a-guid", "instanceName": "mongodb", "databaseName": "shop", "preHooks": [
                    { "_id": ObjectId::parse_str("65a000000000000000000002").unwrap_or_default(), "name": "in python", "hookCode": "g.req.query.find = {}", "codeLanguage": "python", "groupNames": ["shop_app"] },
                    { "name": "empty", "hookCode": "", "codeLanguage": "go" },
                ] },
            ],
            "collectionHooks": [
                { "name": "orders", "instanceName": "mongodb", "databaseName": "shop", "collectionName": "orders", "preHooks": [
                    { "_id": ObjectId::parse_str("65a000000000000000000003").unwrap_or_default(), "name": "scope", "hookCode": SCOPING_HOOK, "codeLanguage": "typescript", "isActive": true, "groupNames": ["shop_app"] },
                    { "_id": ObjectId::parse_str("65a000000000000000000004").unwrap_or_default(), "name": "broken", "hookCode": "const = ;", "hookCodeJS": "var a = 1;" },
                    { "_id": "h5", "name": "js only", "hookCodeJS": "g.req.body.find = { customer_id: g.req.auth.authAMDB._id };", "codeLanguage": "  " },
                    "not a hook",
                ] },
            ],
            "apiHooks": [
                { "name": "one api", "instanceName": "mongodb", "databaseName": "shop", "collectionName": "orders", "apiId": "SCHEMA_GET_ALL", "preHooks": [] },
                { "name": "no hooks" },
            ],
            "customApis": [
                { "name": "report", "path": "/report", "apiAccessType": "IS_PUBLIC", "functionCode": "return g.sys.db.gen.getAllGen({});" },
                { "name": "versions", "path": "/v", "functionCode": "", "versions": [{ "apiCodeStr": "g.sys.dbx" }, { "apiCodeStr": "await g.sys.db\n.x" }, 5] },
                { "name": "nothing" },
            ],
            "user": {},
            "settings": { "includeLiveCatalog": false },
        }
    }

    /// The rows of a list of [`kept`], as the rows of an account : read when they are active where the scan asks so.
    async fn keep(app: &App, account: &Document, user_id: ObjectId) {
        for (key, name) in [
            ("instances", collection::INSTANCES),
            ("schemas", collection::SCHEMAS),
            ("groups", collection::GROUPS),
            ("apiUsers", collection::API_USERS),
            ("providers", collection::AUTH_PROVIDERS),
            ("apiSettings", collection::INSTANCE_API_SETTINGS),
            ("instanceHooks", collection::INSTANCE_HOOKS),
            ("databaseHooks", collection::DATABASE_HOOKS),
            ("collectionHooks", collection::COLLECTION_HOOKS),
            ("apiHooks", collection::INSTANCE_API_HOOKS),
            ("customApis", collection::CUSTOM_APIS),
        ] {
            let rows: Vec<Document> = account
                .get_array(key)
                .map(Vec::as_slice)
                .unwrap_or_default()
                .iter()
                .filter_map(Bson::as_document)
                .map(|row| {
                    let mut row = row.clone();
                    row.insert("user", user_id);
                    if !row.contains_key("active") {
                        row.insert("active", true);
                    }
                    row
                })
                .collect();
            // A list the account does not have keeps nothing.
            if !rows.is_empty() {
                documents(app, name).insert_many(rows).await.expect("the rows are kept");
            }
        }
    }

    /// The whole scan of an account which is kept in MongoDB : what is read, in which order, and what is told.
    /// Then the same with the live databases : one instance which answers (the scratch server itself, by the
    /// connection string a test may give an instance), and the others which do not.
    #[tokio::test]
    async fn a_snapshot_is_what_the_account_keeps_and_what_its_live_databases_hold() {
        let Some((app, _root)) = crate::testing::installation("security_snapshot").await else { return };
        let user_id = ObjectId::new();
        let account = kept();
        keep(&app, &account, user_id).await;
        // Rows of another account, and rows which are off : not read.
        let other = ObjectId::new();
        documents(&app, collection::GROUPS)
            .insert_one(doc! { "user": other, "name": "of another account" })
            .await
            .expect("kept");
        documents(&app, collection::INSTANCES)
            .insert_one(doc! { "user": user_id, "active": false, "name": "off", "type": "MONGO_DB" })
            .await
            .expect("kept");
        let keys =
            app.encrypt_for_database(r#"{"common":{"authProviders":["users_token","google"]}}"#).expect("encrypted");
        let secret = doc! { "user": user_id, "isDefault": true, "active": true, "name": "default", "keys": keys };
        documents(&app, collection::SECRETS).insert_one(secret).await.expect("the secret is kept");
        let user = Arc::new(doc! {
            "_id": user_id,
            "settings": { "security": { "blockInlineSqlInFind": true, "allowInlineSqlInFind": true } },
        });

        let mut warnings = Vec::new();
        let snapshot = super::snapshot(&app, &user, &doc! {}, &mut warnings).await.expect("a snapshot");
        let list = |snapshot: &Document, key: &str| -> Vec<Document> {
            snapshot.get_array(key).expect("a list").iter().filter_map(Bson::as_document).cloned().collect()
        };
        let named = |rows: &[Document], key: &str| -> Vec<String> { rows.iter().map(|row| text(row, key)).collect() };
        assert!(snapshot.get_datetime("now").is_ok());
        // The instances which are on, as they are kept ; none was asked anything.
        let instances = list(&snapshot, "instances");
        assert_eq!(named(&instances, "name"), ["mongodb", "pg", "mongodb"]);
        assert_eq!(named(&instances, "type"), ["MONGO_DB", "POSTGRESQL", "MYSQL"]);
        assert!(instances.iter().all(|instance| instance.get_bool("reachable").ok() == Some(false)));
        assert!(instances.iter().all(|instance| instance.get_str("_id").is_ok_and(|id| id.len() == 24)));
        // The databases of an instance are the ones of its collections : of the first instance of the name.
        let databases = |instance: &Document| instance.get_array("databases").cloned().unwrap_or_default();
        assert_eq!(databases(&instances[0]), texts(&["shop"]));
        assert_eq!(databases(&instances[1]), texts(&["shop"]));
        assert!(databases(&instances[2]).is_empty());
        // The collections of the schemas : the last schema of a collection, where the first one stood.
        let collections = list(&snapshot, "collections");
        assert_eq!(named(&collections, "collectionName"), ["orders", "customers", "public.invoices", "y"]);
        assert_eq!(collections[0].get_array("columns").ok(), Some(&texts(&["_id"])));
        // The type of an instance is the one of the last of its name.
        assert_eq!(named(&collections, "instanceType"), ["MYSQL", "MYSQL", "POSTGRESQL", ""]);
        assert_eq!(collections[0].get_str("instanceId").ok(), instances[0].get_str("_id").ok());
        assert_eq!(collections[2].get_str("instanceId").ok(), instances[1].get_str("_id").ok());
        assert_eq!(collections[3].get("instanceId"), None, "a schema of an instance which is not there");
        assert_eq!(collections[1].get_array("hashedColumns").ok(), Some(&texts(&["password"])));
        assert_eq!(
            collections[2].get_array("relations").ok(),
            Some(&vec![Bson::Document(doc! { "column": "owner_id", "targetCollection": "public.users" })])
        );
        assert!(collections.iter().all(|found| found.get_bool("fromLiveCatalog").ok() == Some(false)));
        // Groups with who is in them, API users, providers, settings, custom APIs : in the order they are kept.
        let groups = list(&snapshot, "groups");
        assert_eq!(named(&groups, "name"), ["shop_app", "old", "everything"]);
        assert_eq!(groups[0].get_array("apiUserNames").ok(), Some(&texts(&["app_user"])));
        assert_eq!(groups[1].get_array("apiUserNames").ok(), Some(&texts(&["nameless"])));
        assert_eq!(groups[1].get_bool("active").ok(), Some(false));
        assert_eq!(named(&list(&snapshot, "apiUsers"), "name"), ["app", "gone", "nameless"]);
        let providers = list(&snapshot, "authProviders");
        assert_eq!(named(&providers, "collection"), ["customers", "public.users", "undefined"]);
        assert_eq!(named(&list(&snapshot, "apiSettings"), "apiId"), ["__COLLECTION_SETTINGS__", "SCHEMA_GET_ALL"]);
        let custom_apis = list(&snapshot, "customApis");
        assert_eq!(named(&custom_apis, "usesSysDb"), ["true", "true", "false"]);
        // The hooks of the four levels, level by level, and the folders of their documents.
        let hooks = list(&snapshot, "hooks");
        assert_eq!(named(&hooks, "name"), ["everywhere", "in python", "empty", "scope", "broken", "js only"]);
        assert_eq!(
            named(&hooks, "level"),
            ["INSTANCE", "DATABASE", "DATABASE", "COLLECTION", "COLLECTION", "COLLECTION"]
        );
        let scope = hooks[3].get_document("analysis").expect("an analysis");
        assert_eq!(scope.get_array("identities").ok(), Some(&texts(&["authAMDB"])));
        assert_eq!(scope.get_bool("guardsInternalCalls").ok(), Some(true));
        // The folders of the hooks in git, by their ids : a folder each, named by the hook (a hook without an id has
        // none to be found by).
        let folders = snapshot.get_document("hookGitFolders").expect("folders");
        let ids: Vec<&str> = folders.keys().map(String::as_str).collect();
        assert_eq!(
            ids,
            [
                "65a000000000000000000001",
                "65a000000000000000000002",
                "65a000000000000000000003",
                "65a000000000000000000004",
                "h5"
            ]
        );
        let folders: Vec<String> = folders.values().map(to_text).collect();
        assert_eq!(folders, ["everywhere", "in_python", "scope", "broken", "js_only"]);
        assert_eq!(snapshot.get_array("defaultSecretAuthProviders").ok(), Some(&texts(&["users_token", "google"])));
        // The switches an account kept of SQL written in queries are no part of a snapshot : nothing reads them.
        assert!(snapshot.get("security").is_none(), "{snapshot}");
        // What is told : the hooks the report can not read, one of them in a language API Maker does not run.
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert_eq!(
            warnings[0],
            "Pre-hook \"in python\" (database level, a-guid) is written in \"python\", a language which is not supported : the report takes it as a hook which limits no rows."
        );
        assert!(
            warnings[1].starts_with("Pre-hook \"broken\" (collection level, orders) did not parse : "),
            "{warnings:?}"
        );
        // The rules read it.
        let found = rules::evaluate(&Snapshot::of(&snapshot));
        assert!(found.iter().any(|finding| finding.get_str("type").ok() == Some("GROUP_ALL_INSTANCES")), "{found:?}");

        // The live databases. The server of this test is an instance of the account, with a database of two tables.
        let live = crate::testing::mongodb_of_instances().await.database("am_test_security_snapshot_live");
        let _ = live.drop().await;
        for table in ["orders", "customers"] {
            let row = doc! { "customer_id": 7, "total": 12.5 };
            live.collection::<Document>(table).insert_one(row).await.expect("a row");
        }
        let server = std::env::var("AM_TEST_MONGODB").expect("the server of the test");
        let instance = doc! {
            "user": user_id, "active": true, "name": "live", "type": "MONGO_DB", "dbName": live.name(),
            "connectionStringForTesting": server,
        };
        documents(&app, collection::INSTANCES).insert_one(instance).await.expect("kept");
        let mut warnings = Vec::new();
        let settings = doc! { "includeLiveCatalog": true };
        let snapshot = super::snapshot(&app, &user, &settings, &mut warnings).await.expect("a snapshot");
        let instances = list(&snapshot, "instances");
        assert_eq!(named(&instances, "name"), ["mongodb", "pg", "mongodb", "live"]);
        assert_eq!(named(&instances, "reachable"), ["false", "false", "false", "true"]);
        let listed = databases(&instances[3]);
        assert!(listed.contains(&Bson::from(live.name())), "{listed:?}");
        // Not the databases of MongoDB itself, nor API Maker's own.
        for own in ["admin", "local", "config", app.meta.database().name()] {
            assert!(!listed.contains(&Bson::from(own)), "{own} in {listed:?}");
        }
        // Its tables are collections without a schema, after the ones of the schemas. The group which reaches
        // every instance reaches them : their columns are read from the rows.
        let collections = list(&snapshot, "collections");
        assert_eq!(named(&collections[..4], "collectionName"), ["orders", "customers", "public.invoices", "y"]);
        let of_live: Vec<&Document> =
            collections.iter().filter(|found| found.get_str("databaseName").ok() == Some(live.name())).collect();
        let mut tables: Vec<String> = of_live.iter().map(|found| text(found, "collectionName")).collect();
        tables.sort_unstable();
        assert_eq!(tables, ["customers", "orders"]);
        for found in of_live {
            assert_eq!(
                (found.get_bool("fromLiveCatalog").ok(), found.get_bool("hasSchema").ok()),
                (Some(true), Some(false))
            );
            assert_eq!(
                (found.get_str("instanceName").ok(), found.get_str("instanceType").ok()),
                (Some("live"), Some("MONGO_DB"))
            );
            assert_eq!(found.get_str("instanceId").ok(), instances[3].get_str("_id").ok());
            let columns = found.get_array("columns").expect("columns");
            for column in ["_id", "customer_id", "total"] {
                assert!(columns.contains(&Bson::from(column)), "{column} in {columns:?}");
            }
            assert_eq!(found.get_str("primaryKey").ok(), Some("_id"));
        }
        // The instances which do not answer are told, each once, before everything else.
        let not_listed: Vec<&String> =
            warnings.iter().filter(|warning| warning.contains("could not be listed")).collect();
        assert_eq!(not_listed.len(), 3, "{warnings:?}");
        assert!(warnings[0].starts_with("Instance \"mongodb\" could not be listed : "), "{warnings:?}");
        assert!(warnings[1].starts_with("Instance \"pg\" could not be listed : "), "{warnings:?}");
        assert!(warnings[0].ends_with("Only the collections already known were scanned for it."));
        assert!(warnings[3].starts_with("Pre-hook \"in python\""), "{warnings:?}");
        assert!(warnings[4].starts_with("Pre-hook \"broken\""), "{warnings:?}");

        // An account without a default secret is told so, and one without an id is no account.
        let nobody = Arc::new(doc! { "_id": ObjectId::new() });
        let mut warnings = Vec::new();
        let empty = super::snapshot(&app, &nobody, &doc! {}, &mut warnings).await.expect("a snapshot");
        assert_eq!(warnings, ["No default secret found : the person token requirement could not be read."]);
        assert_eq!(empty.get("defaultSecretAuthProviders"), Some(&Bson::Null));
        for key in
            ["instances", "collections", "groups", "apiUsers", "authProviders", "apiSettings", "hooks", "customApis"]
        {
            assert_eq!(empty.get_array(key).map(Vec::len).ok(), Some(0), "{key}");
        }
        assert!(super::snapshot(&app, &Arc::new(doc! {}), &doc! {}, &mut warnings).await.is_err());
        let _ = live.drop().await;
        crate::testing::drop_database(&app).await;
    }

    #[test]
    fn databases_which_do_not_tell_their_tables_are_told_in_one_warning() {
        let closed = |count: usize| -> Vec<(String, String)> {
            (1..=count).map(|at| (format!("db{at}"), format!("permission denied for database \"db{at}\"."))).collect()
        };
        assert_eq!(super::not_told("pg", &[]), None);
        assert_eq!(
            super::not_told("pg", &closed(1)).as_deref(),
            Some(
                "Database \"db1\" of instance \"pg\" could not be listed : permission denied for database \"db1\". Only its collections already known were scanned."
            )
        );
        assert_eq!(
            super::not_told("pg", &closed(2)).as_deref(),
            Some(
                "2 databases of instance \"pg\" could not be listed : \"db1\", \"db2\". The first one : permission denied for database \"db1\". Only their collections already known were scanned."
            )
        );
        let many = super::not_told("pg", &closed(40)).unwrap_or_default();
        assert!(many.contains("\"db5\" and 35 more. The first one : ") && !many.contains("\"db6\""), "{many}");
    }

    /// The schemas of an account as the panel keeps them, with relations and virtual fields, scanned : what `deep` and
    /// the writes of virtual fields reach is reported where it belongs.
    #[tokio::test]
    async fn a_scan_follows_deep_and_virtual_fields_to_the_rows_persons_own() {
        let Some((app, _root)) = crate::testing::installation("security_virtual_fields").await else { return };
        let user_id = ObjectId::new();
        let to = |table: &str| doc! { "__type": "objectId", "collection": table };
        let virtual_of = |table: &str| doc! { "__type": "objectId", "isVirtualField": true, "collection": table };
        let schema = |table: &str, properties: Document| {
            doc! {
                "instanceName": "mongodb", "databaseName": "shop", "collectionName": table, "properties": properties,
                "calculated": { "primaryKey": "_id" },
            }
        };
        let grants = |table: &str, apis: &[&str]| -> Vec<String> {
            apis.iter().map(|api| format!("mongodb:shop:{table}:{api}")).collect()
        };
        let mut supported = grants("orders", &["SCHEMA_GET_ALL", "SCHEMA_POST_QUERY"]);
        supported.extend(grants(
            "order_items",
            &["SCHEMA_POST_QUERY", "SCHEMA_POST_BULK_INSERT", "SCHEMA_PUT_UPDATE_BY_ID"],
        ));
        supported.extend(grants("teams", &["SCHEMA_GET_ALL"]));
        let account = doc! {
            "instances": [{ "name": "mongodb", "type": "MONGO_DB", "dbName": "shop" }],
            "schemas": [
                schema("orders", doc! {
                    "_id": { "__type": "objectId", "isPrimaryKey": true }, "customer_id": to("customers"),
                    "total": { "__type": "number" }, "items": virtual_of("order_items"),
                }),
                schema("order_items", doc! {
                    "_id": { "__type": "objectId", "isPrimaryKey": true }, "order_id": to("orders"), "qty": { "__type": "number" },
                }),
                schema("customers", doc! {
                    "_id": { "__type": "objectId" }, "email": { "__type": "string" },
                    "password": { "__type": "string", "conversions": { "hashing": true } }, "groups": [],
                }),
                // The persons of a team are a virtual field : it makes no owner of a team.
                schema("teams", doc! {
                    "_id": { "__type": "objectId", "isPrimaryKey": true }, "name": { "__type": "string" },
                    "members": virtual_of("customers"),
                }),
            ],
            "groups": [{
                "name": "shop_app", "active": true, "apisRegex": {},
                "queryParams": {
                    "instanceNames": ["mongodb"], "databaseNames": ["mongodb:shop"],
                    "collectionNames": ["mongodb:shop:orders", "mongodb:shop:order_items", "mongodb:shop:teams"],
                    "supportedApiNames": supported,
                },
            }],
            "apiUsers": [{ "name": "app", "username": "app_user", "groupNames": ["shop_app"], "active": true }],
            "providers": [{
                "name": "users_token", "generatorType": "DB_TOKEN_GENERATOR", "active": true, "instance": "mongodb",
                "database": "shop", "collection": "customers", "usernameColumn": "email", "passwordColumn": "password",
                "groupsColumn": "groups", "select": { "_id": 1, "email": 1 }, "condition": { "active": true },
                "expiresInSeconds": 3600,
            }],
        };
        keep(&app, &account, user_id).await;
        let keys = app.encrypt_for_database(r#"{"common":{"authProviders":["users_token"]}}"#).expect("encrypted");
        let secret = doc! { "user": user_id, "isDefault": true, "active": true, "name": "default", "keys": keys };
        documents(&app, collection::SECRETS).insert_one(secret).await.expect("the secret is kept");
        let user = Arc::new(doc! { "_id": user_id });

        let mut warnings = Vec::new();
        let snapshot = super::snapshot(&app, &user, &doc! {}, &mut warnings).await.expect("a snapshot");
        let collections: Vec<rules::Collection> = snapshot
            .get_array("collections")
            .expect("collections")
            .iter()
            .filter_map(Bson::as_document)
            .map(rules::Collection::of)
            .collect();
        let orders = collections.iter().find(|found| found.collection_name == "orders").expect("orders");
        // A virtual field is no column : it is a link.
        assert_eq!(orders.columns, ["_id", "customer_id", "total"]);
        assert_eq!(orders.relations, [("customer_id".to_owned(), "customers".to_owned())]);
        let fields: Vec<(&str, bool)> =
            orders.links.iter().map(|link| (link.field.as_str(), link.is_virtual)).collect();
        assert_eq!(fields, [("customer_id", false), ("items", true)]);

        let findings = rules::evaluate(&rules::Snapshot::of(&snapshot));
        let finding = |key: &str| -> &Document {
            findings.iter().find(|finding| finding.get_str("key").ok() == Some(key)).unwrap_or_else(|| {
                panic!("no {key} : {:?}", findings.iter().map(|f| text(f, "key")).collect::<Vec<_>>())
            })
        };
        let value_of = |finding: &Document, label: &str| -> String {
            finding
                .get_array("evidence")
                .expect("evidence")
                .iter()
                .filter_map(Bson::as_document)
                .find(|line| line.get_str("label").ok() == Some(label))
                .map(|line| text(line, "value"))
                .unwrap_or_else(|| panic!("no evidence {label} in {finding}"))
        };
        // The items belong to the persons who own their orders : the person writes them, critical.
        let items = finding("ROW_SCOPE_THROUGH_PARENT|mongodb:shop:order_items");
        assert_eq!(items.get_str("severity").ok(), Some("CRITICAL"));
        assert_eq!(
            value_of(items, "Rows belong to persons through"),
            "order_items.order_id → orders, owned by \"customer_id\" (100%)"
        );
        assert_eq!(value_of(items, "Virtual fields with these rows"), "orders.items");
        assert_eq!(value_of(items, "Reached through deep and saves of"), "orders.items (virtual field)");
        // The orders are reached by the items too.
        let orders = finding("ROW_SCOPE_MISSING|mongodb:shop:orders");
        assert_eq!(orders.get_str("severity").ok(), Some("CRITICAL"));
        assert_eq!(value_of(orders, "Reached through deep and saves of"), "order_items.order_id");
        // A team names its persons through a virtual field only : nobody owns a team by it.
        let teams = finding("ROW_SCOPE_MISSING|mongodb:shop:teams");
        assert_eq!(teams.get_str("severity").ok(), Some("MEDIUM"));
        assert!(!findings.iter().any(|finding| text(finding, "key").ends_with("|mongodb:shop:teams")
            && text(finding, "type") == "ROW_SCOPE_THROUGH_PARENT"));
        crate::testing::drop_database(&app).await;
    }
}
