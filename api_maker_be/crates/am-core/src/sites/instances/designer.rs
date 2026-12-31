//! The designer of tables of the panel : what a kind of database offers, the script of a design, a script split into
//! its statements, a script run on a database, and the script of a new database (`am_ddl`).
//!
//! A table or a database there is is read back into its design ([`describe`], [`describe_database`]), changed into
//! a new one ([`alter`], [`alter_database`]) and removed ([`drop_table`], [`drop_database`]). The schemas the account
//! keeps of the tables follow them : what differs between a table and its schema is found ([`sync_status`]), and the
//! code of the schema is changed to follow its table ([`sync_schema`]), keeping what the person wrote in it.
//!
//! Every page names the instance in its path (`/:apiPath/table-designer/:instanceName/...`), an instance of the
//! account of the path.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_ddl::Kind;
use am_value::js::value::{is_truthy, to_text};

use am_ddl::existing::{Query, Read, Rows};
use am_ddl::{Generated, has_errors};

use super::schema_sync::{self, Expected};
use super::{account, active_instance, body_of, id_of, reach};
use crate::app::App;
use crate::engine::Engine;
use crate::engine::script::{self as runner, MOST_STATEMENTS, Ran, RunOptions, Statement, Transaction};
use crate::error::Thrown;
use crate::recorder::Operation;
use crate::recorder::record::Asked;
use crate::request::{AmData, ApiRequest};
use crate::sites::definitions::{self, Defined};
use crate::sites::generic;
use crate::sites::models::Model;

/// The longest text of a statement an answer says back : the panel has the whole script.
const LONGEST_SHOWN: usize = 2000;

/// An error of a page : `{ message, code }`.
fn refused(message: impl Into<String>, code: i32) -> Thrown {
    Thrown::Errors(vec![doc! { "message": message.into(), "code": code }])
}

/// The account of the path, its instance of the path and the kind of database the instance is.
async fn instance_of(
    app: &App,
    request: &ApiRequest,
    api_path: &str,
) -> Result<(Arc<Document>, Arc<Document>, Kind), Thrown> {
    let user = account(app, api_path, "_id").await?;
    let name = request.param("instanceName").unwrap_or_default().to_owned();
    let Some(instance) = active_instance(app, &Bson::String(name.clone()), id_of(&user)?).await? else {
        return Err(refused(format!("Unable to get instance with name '{name}'."), 404));
    };
    let kind_name = instance.get_str("type").unwrap_or_default();
    let Some(kind) = Kind::of(kind_name) else {
        return Err(refused(format!("Tables of an instance of {kind_name} are not designed here."), 400));
    };
    Ok((user, instance, kind))
}

/// The object a body holds under `name`, or the body itself.
fn object_in(body: &Document, name: &str) -> Document {
    body.get_document(name).cloned().unwrap_or_else(|_| body.clone())
}

/// `GET /:apiPath/table-designer/:instanceName/meta` : the types of the kind of database of the instance, what its
/// tables can have, the suggestions of the designer and an example script.
pub(super) async fn meta(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let (_, instance, kind) = instance_of(app, request, api_path).await?;
    let mut meta = am_ddl::meta::of(kind);
    meta.insert("instanceName", instance.get_str("name").unwrap_or_default());
    if kind == Kind::MongoDb {
        meta.insert("firstCollection", app.settings.am.db.mongo.default_first_collection_name.as_str());
    }
    Ok(Bson::Document(meta))
}

/// `POST /:apiPath/table-designer/:instanceName/generate` : the script of a design (`{ design }`), or what is wrong
/// with it. Nothing runs.
pub(super) async fn generate(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let (_, _, kind) = instance_of(app, request, api_path).await?;
    let design = object_in(&body_of(request), "design");
    Ok(Bson::Document(am_ddl::table(kind, &design).to_document()))
}

/// `POST /:apiPath/table-designer/:instanceName/database-script` : the script which makes a database (`{ design }`),
/// its password as stars, or what is wrong with it. Nothing runs.
pub(super) async fn database_script(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let (_, _, kind) = instance_of(app, request, api_path).await?;
    let design = object_in(&body_of(request), "design");
    let first = &app.settings.am.db.mongo.default_first_collection_name;
    Ok(Bson::Document(am_ddl::database::generate(kind, &design, first).to_document()))
}

/// A statement as the panel is shown it : its line and its text, shortened when it is long.
fn shown(line: usize, text: &str) -> Document {
    let shortened: String = text.chars().take(LONGEST_SHOWN).collect();
    doc! {
        "line": i64::try_from(line).unwrap_or(i64::MAX),
        "text": shortened,
        "truncated": text.chars().nth(LONGEST_SHOWN).is_some(),
    }
}

/// The statements of a script, each as it runs and as it is shown.
///
/// # Errors
///
/// The statement of MongoDB which can not be read, with its line : nothing runs then.
fn statements_of(kind: Kind, script: &str) -> Result<Vec<(Statement, Document)>, Thrown> {
    if kind == Kind::MongoDb {
        let read = am_ddl::mongo::parse(script).map_err(|problem| {
            let line = i64::try_from(problem.line).unwrap_or(i64::MAX);
            Thrown::Errors(vec![doc! { "message": problem.to_string(), "code": 400, "line": line }])
        })?;
        return Ok(read
            .into_iter()
            .map(|statement| (Statement::Command(statement.command), shown(statement.line, &statement.text)))
            .collect());
    }
    Ok(am_ddl::script::split(kind, script)
        .into_iter()
        .map(|statement| {
            let view = shown(statement.line, &statement.text);
            (Statement::Sql(statement.text), view)
        })
        .collect())
}

/// `POST /:apiPath/table-designer/:instanceName/split` : the statements of a script (`{ script }`), as they would
/// run. Nothing runs.
pub(super) async fn split(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let (_, _, kind) = instance_of(app, request, api_path).await?;
    let script = body_of(request).get_str("script").unwrap_or_default().to_owned();
    match statements_of(kind, &script) {
        Ok(statements) => Ok(Bson::Document(doc! {
            "statements": statements.into_iter().map(|(_, view)| view).collect::<Vec<Document>>(),
            "problem": Bson::Null,
        })),
        // A script which can not be read is answered, not refused : the editor shows where.
        Err(Thrown::Errors(mut errors)) if !errors.is_empty() => {
            Ok(Bson::Document(doc! { "statements": Vec::<Document>::new(), "problem": errors.remove(0) }))
        }
        Err(thrown) => Err(thrown),
    }
}

/// A flag of a body, `default` when it says nothing.
fn flag(body: &Document, name: &str, default: bool) -> bool {
    match body.get(name) {
        Some(Bson::Boolean(flag)) => *flag,
        _ => default,
    }
}

/// `POST /:apiPath/table-designer/:instanceName/run-script` : runs a script (`{ database, script, stopOnError,
/// atomic }`) on the database of the instance, and says what became of each statement. With `record`
/// ([`crate::recorder::record::Asked`]) the statements which ran and changed something are recorded into a migration
/// script, which the answer names (`recorded`), or says why not (`recordError`, `recordSkipped`).
pub(super) async fn run_script(
    app: &Arc<App>,
    request: &ApiRequest,
    api_path: &str,
    person: Option<&Document>,
) -> Result<Bson, Thrown> {
    let (user, instance, kind) = instance_of(app, request, api_path).await?;
    let body = body_of(request);
    let script = body.get_str("script").unwrap_or_default();
    let options = RunOptions { stop_on_error: flag(&body, "stopOnError", true), atomic: flag(&body, "atomic", false) };
    if options.atomic && !kind.transactional_ddl() {
        return Err(refused(
            format!(
                "{} commits each statement which makes or changes a table by itself : a script can not run in one transaction.",
                kind.label()
            ),
            400,
        ));
    }
    let (statements, views): (Vec<Statement>, Vec<Document>) = statements_of(kind, script)?.into_iter().unzip();
    if statements.is_empty() {
        return Err(refused("The script holds no statement.", 400));
    }
    if statements.len() > MOST_STATEMENTS {
        return Err(refused(
            format!("A script runs {MOST_STATEMENTS} statements at most : this one holds {}.", statements.len()),
            400,
        ));
    }
    let database = databases_of(&body);
    let instance_name = instance.get_str("name").unwrap_or_default().to_owned();
    let (am, engine) = reach(app, &user, instance, &database, "").await?;
    let report = engine.catalog().run_script(app, &am, &database, &statements, options).await?;
    let mut answer = report_of(&report, views);
    if let Some(asked) = Asked::of(&body) {
        let texts = full_texts(kind, script);
        let kept = changing(&statements, &texts, &report);
        let place = Place { kind, instance: &instance_name, database: &database };
        let operation = asked.operation.filter(|operation| operation.has_statements()).unwrap_or(Operation::RunScript);
        let change = place.change(operation, &kept, options.atomic);
        record_into(app, &user, person, &asked, kind, change, &mut answer).await;
    }
    Ok(Bson::Document(answer))
}

/// Where a change of the designer was made : the instance, the database as the account names it.
struct Place<'a> {
    kind: Kind,
    instance: &'a str,
    database: &'a str,
}

impl Place<'_> {
    /// A change of the recorder made here : what the panel did, with the statements which ran.
    fn change(&self, operation: Operation, statements: &[String], atomic: bool) -> Document {
        let mut change = doc! {
            "operation": operation.name(),
            "instance": self.instance,
            "database": self.database,
            "statements": statements.iter().map(|text| crate::recorder::written_statement(text)).collect::<Vec<Bson>>(),
        };
        if atomic && self.kind.transactional_ddl() {
            change.insert("atomic", true);
        }
        change
    }
}

/// The whole text of each statement of a script, in the order [`statements_of`] gives them : what is shown of a
/// statement is cut, what is recorded is not.
fn full_texts(kind: Kind, script: &str) -> Vec<String> {
    if kind == Kind::MongoDb {
        return am_ddl::mongo::parse(script)
            .map(|read| read.into_iter().map(|statement| statement.text).collect())
            .unwrap_or_default();
    }
    am_ddl::script::split(kind, script).into_iter().map(|statement| statement.text).collect()
}

/// The statements of a run worth recording : the ones which ran (and stayed : a transaction which rolled back made
/// nothing), without the ones which only read.
fn changing(statements: &[Statement], texts: &[String], report: &runner::Report) -> Vec<String> {
    let mut kept = Vec::new();
    for ((statement, text), ran) in statements.iter().zip(texts).zip(&report.ran) {
        if !matches!(ran, Ran::Done { .. }) {
            continue;
        }
        match statement {
            Statement::Sql(sql) if !crate::recorder::sql_reads_only(sql) => kept.push(text.clone()),
            Statement::Command(command) if !crate::recorder::command_reads_only(command) => kept.push(text.clone()),
            _ => {}
        }
    }
    kept
}

/// Records a change into the script the body asked for : the answer says where (`recorded`) or why not
/// (`recordError`). A change with no statement which changed anything is not recorded (`recordSkipped`).
async fn record_into(
    app: &Arc<App>,
    user: &Arc<Document>,
    person: Option<&Document>,
    asked: &Asked,
    kind: Kind,
    change: Document,
    answer: &mut Document,
) {
    let has_statements = change.get_array("statements").is_ok_and(|statements| !statements.is_empty());
    let operation = change.get_str("operation").ok().and_then(Operation::of);
    if operation.is_some_and(Operation::has_statements) && !has_statements {
        answer.insert("recordSkipped", "Nothing was recorded : no statement which changes the database ran.");
        return;
    }
    let by = crate::recorder::record::recorded_by(person, user);
    let change = crate::recorder::record::completed(change, asked, Some(kind), &by);
    match crate::recorder::record::into_script(app, user, asked, change).await {
        Ok(recorded) => {
            answer.insert("recorded", recorded.to_document());
        }
        Err(message) => {
            answer.insert("recordError", message);
        }
    }
}

/// A report as the panel is given it : each statement with what became of it, and the counts.
fn report_of(report: &runner::Report, views: Vec<Document>) -> Document {
    let number = am_value::json5::number_value;
    #[expect(clippy::cast_precision_loss, reason = "counts of rows a JavaScript number holds")]
    let count = |value: u64| number(value as f64);
    let mut statements = Vec::with_capacity(views.len());
    for (index, (ran, mut view)) in report.ran.iter().zip(views).enumerate() {
        view.insert("index", i64::try_from(index).unwrap_or(i64::MAX));
        let (status, millis) = match ran {
            Ran::Done { millis, .. } => ("done", *millis),
            Ran::Failed { millis, .. } => ("failed", *millis),
            Ran::RolledBack { millis, .. } => ("rolledBack", *millis),
            Ran::Skipped => ("skipped", 0.0),
        };
        view.insert("status", status);
        view.insert("millis", number(millis));
        match ran {
            Ran::Done { answer, .. } | Ran::RolledBack { answer, .. } => {
                view.insert("rows", answer.rows.clone());
                view.insert("rowCount", count(answer.row_count));
                view.insert("affected", answer.affected.map_or(Bson::Null, count));
                view.insert("notices", answer.notices.clone());
            }
            Ran::Failed { error, .. } => {
                view.insert("error", error.clone());
            }
            Ran::Skipped => {}
        }
        statements.push(view);
    }
    let [done, failed, rolled_back, skipped] = report.counts().map(|value| i64::try_from(value).unwrap_or(i64::MAX));
    let transaction = match report.transaction {
        Some(Transaction::Committed) => Bson::from("committed"),
        Some(Transaction::RolledBack) => Bson::from("rolledBack"),
        None => Bson::Null,
    };
    doc! {
        "statements": statements,
        "done": done,
        "failed": failed,
        "rolledBack": rolled_back,
        "skipped": skipped,
        "millis": number(report.millis),
        "transaction": transaction,
    }
}

// ── Tables and databases there are ────────────────────────────────────────────────────────────────────────────────

/// The database of a body.
fn databases_of(body: &Document) -> String {
    body.get("database").filter(|database| is_truthy(database)).map(to_text).unwrap_or_default()
}

/// What holds a table the panel names, and the name of the table : its schema where tables are in schemas (the
/// panel names them `schema.table`), else the database.
fn owner_and_table(kind: Kind, database: &str, table: &str) -> (String, String) {
    match kind.default_schema() {
        Some(default) => match table.split_once('.') {
            Some((schema, name)) if !schema.is_empty() && !name.is_empty() => (schema.to_owned(), name.to_owned()),
            _ => (default.to_owned(), table.to_owned()),
        },
        None => (database.to_owned(), table.to_owned()),
    }
}

/// A text of a body, trimmed.
fn text_of(body: &Document, name: &str) -> String {
    body.get(name).filter(|value| is_truthy(value)).map(to_text).map(|text| text.trim().to_owned()).unwrap_or_default()
}

/// Asks the catalog of a database asked in SQL : the rows of each query which answered. When none answered, the
/// error of the first is the answer.
async fn catalog_rows(app: &App, am: &AmData, engine: &Arc<dyn Engine>, queries: &[Query]) -> Result<Rows, Thrown> {
    let Some(driver) = engine.sql() else { return Ok(Rows::new()) };
    let mut rows = Rows::new();
    let mut first_error = None;
    for query in queries {
        let built = am_sql::Built { sql: query.sql.clone(), ..am_sql::Built::default() };
        match driver.rows(app, am, &built).await {
            Ok(found) => {
                let found = found.into_iter().filter_map(|row| match row {
                    Bson::Document(row) => Some(row),
                    _ => None,
                });
                rows.insert(query.name.to_owned(), found.collect());
            }
            Err(thrown) => {
                first_error.get_or_insert(thrown);
            }
        }
    }
    match first_error {
        Some(thrown) if rows.is_empty() => Err(thrown),
        _ => Ok(rows),
    }
}

/// The first batch of the answer of a command of MongoDB which answers with a cursor.
fn first_batch(answer: &Document) -> Vec<Document> {
    answer
        .get_document("cursor")
        .ok()
        .and_then(|cursor| cursor.get_array("firstBatch").ok())
        .map(|batch| batch.iter().filter_map(Bson::as_document).cloned().collect())
        .unwrap_or_default()
}

/// A collection of MongoDB read back : its options and its indexes.
async fn collection_read(
    app: &App,
    am: &AmData,
    engine: &Arc<dyn Engine>,
    database: &str,
    name: &str,
) -> Result<Read, Thrown> {
    let Some(driver) = engine.documents() else { return Ok(Read::default()) };
    let client = driver.client(app, am).await?;
    let db = client.database(database);
    let said = |error: mongodb::error::Error| Thrown::exception(crate::engine::mongo::message_of(&error));
    let listed = db.run_command(doc! { "listCollections": 1, "filter": { "name": name } }).await.map_err(said)?;
    let Some(info) = first_batch(&listed).into_iter().next() else { return Ok(Read::default()) };
    let indexes = match db.run_command(doc! { "listIndexes": name }).await {
        Ok(answer) => first_batch(&answer),
        Err(_) => Vec::new(),
    };
    Ok(am_ddl::existing::collection(name, &info, &indexes))
}

/// A table read back into its design.
pub(crate) async fn table_read(
    app: &App,
    am: &AmData,
    engine: &Arc<dyn Engine>,
    kind: Kind,
    database: &str,
    table: &str,
) -> Result<Read, Thrown> {
    if kind == Kind::MongoDb {
        return collection_read(app, am, engine, database, table).await;
    }
    let (owner, name) = owner_and_table(kind, database, table);
    let queries = am_ddl::existing::queries(kind, &owner, &name);
    let rows = catalog_rows(app, am, engine, &queries).await?;
    Ok(am_ddl::existing::design_of(kind, &owner, &name, &rows))
}

/// What the catalog of a database says of a table itself, its comment among it, without its columns and what hangs on
/// them : one question, where [`table_read`] asks one for each part (seven of them). A
/// collection of MongoDB is read as a whole.
pub(crate) async fn table_itself(
    app: &App,
    am: &AmData,
    engine: &Arc<dyn Engine>,
    kind: Kind,
    database: &str,
    table: &str,
) -> Result<Read, Thrown> {
    if kind == Kind::MongoDb {
        return collection_read(app, am, engine, database, table).await;
    }
    let (owner, name) = owner_and_table(kind, database, table);
    let mut queries = am_ddl::existing::queries(kind, &owner, &name);
    queries.retain(|query| query.name == "table");
    let rows = catalog_rows(app, am, engine, &queries).await?;
    Ok(am_ddl::existing::design_of(kind, &owner, &name, &rows))
}

/// `POST /:apiPath/table-designer/:instanceName/describe` : a table there is (`{ database, table }`) as the
/// designer edits it, every field filled, with what of it the designer does not show (`notes`).
pub(super) async fn describe(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let (user, instance, kind) = instance_of(app, request, api_path).await?;
    let body = body_of(request);
    let database = databases_of(&body);
    let table = text_of(&body, "table");
    if table.is_empty() {
        return Err(refused("Name the table to read.", 400));
    }
    let (am, engine) = reach(app, &user, instance, &database, &table).await?;
    let read = table_read(app, &am, &engine, kind, &database, &table).await?;
    if !read.found {
        return Err(refused(format!("There is no table {table} in {database}."), 404));
    }
    Ok(Bson::Document(doc! { "design": read.design, "notes": read.notes, "kind": kind.name() }))
}

/// `POST /:apiPath/table-designer/:instanceName/alter` : the statements which change a table from the design it was
/// read with (`original`) into a new one (`design`), what each changes, or what is wrong with the new design. Nothing
/// runs.
pub(super) async fn alter(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let (_, _, kind) = instance_of(app, request, api_path).await?;
    let body = body_of(request);
    let database = databases_of(&body);
    let original = body.get_document("original").cloned().unwrap_or_default();
    let design = object_in(&body, "design");
    Ok(Bson::Document(am_ddl::alter::table(kind, &original, &design, &database).to_document()))
}

/// The statements of a script made here, each as it runs (in `run_database`) and as it is shown. A password of the
/// statements stays out of what is shown : the script holds stars in its place. A script of MongoDB may say `use` of
/// the database it runs in first, as the one which removes a database does.
fn runnable(kind: Kind, made: &Generated, run_database: &str) -> Result<(Vec<Statement>, Vec<Document>), Thrown> {
    if kind == Kind::MongoDb {
        let read =
            am_ddl::mongo::parse_in(&made.script, run_database).map_err(|problem| refused(problem.to_string(), 400))?;
        return Ok(read
            .into_iter()
            .map(|statement| (Statement::Command(statement.command), shown(statement.line, &statement.text)))
            .unzip());
    }
    let split = am_ddl::script::split(kind, &made.script);
    let views: Vec<Document> = if split.len() == made.statements.len() {
        split.iter().map(|statement| shown(statement.line, &statement.text)).collect()
    } else {
        made.statements.iter().enumerate().map(|(at, text)| shown(at + 1, text)).collect()
    };
    Ok((made.statements.iter().cloned().map(Statement::Sql).collect(), views))
}

/// Runs the statements of a script made here, in `run_database` of the server, and says what became of each.
async fn run_made(
    app: &App,
    am: &AmData,
    engine: &Arc<dyn Engine>,
    kind: Kind,
    run_database: &str,
    made: &Generated,
    atomic: bool,
) -> Result<Document, Thrown> {
    let (statements, views) = runnable(kind, made, run_database)?;
    let options = RunOptions { stop_on_error: true, atomic: atomic && kind.transactional_ddl() };
    let report = engine.catalog().run_script(app, am, run_database, &statements, options).await?;
    Ok(report_of(&report, views))
}

/// Whether every statement of a report ran.
fn all_ran(report: &Document) -> bool {
    report.get_i64("failed").ok() == Some(0) && report.get_str("transaction").ok() != Some("rolledBack")
}

/// The database a statement which changes or removes a database runs in : not in that one.
pub(crate) fn outside(kind: Kind, database: &str) -> String {
    match kind {
        Kind::PostgreSql if database == "postgres" => "template1".to_owned(),
        Kind::PostgreSql => "postgres".to_owned(),
        Kind::MongoDb => database.to_owned(),
        _ => String::new(),
    }
}

/// [`outside`] for a statement which is run now. PostgreSQL : in the database the connection string names, which its login may open,
/// unless it is the one the statement is about.
pub(crate) async fn goes_outside(app: &App, am: &AmData, kind: Kind, database: &str) -> String {
    if kind == Kind::PostgreSql {
        let text = crate::engine::connection_string(app, am).await.ok();
        let named = text.and_then(|text| crate::engine::postgres::database_named_by(&text));
        if let Some(named) = named.filter(|named| named != database) {
            return named;
        }
    }
    outside(kind, database)
}

/// `POST /:apiPath/table-designer/:instanceName/drop-table` : the statement which removes a table (`{ database,
/// table, cascade, ifExists }`), and what became of it when the body says to run it (`run`). The schemas of the
/// account are the panel's to remove. A table removed is recorded when the body says where (`record`).
pub(super) async fn drop_table(
    app: &Arc<App>,
    request: &ApiRequest,
    api_path: &str,
    person: Option<&Document>,
) -> Result<Bson, Thrown> {
    let (user, instance, kind) = instance_of(app, request, api_path).await?;
    let body = body_of(request);
    let database = databases_of(&body);
    let instance_name = instance.get_str("name").unwrap_or_default().to_owned();
    let table = text_of(&body, "table");
    let (owner, name) = owner_and_table(kind, &database, &table);
    let schema = kind.default_schema().map(|_| owner.as_str());
    let made =
        am_ddl::alter::drop_table(kind, schema, &name, flag(&body, "cascade", false), flag(&body, "ifExists", false));
    let mut answer = made.to_document();
    if !flag(&body, "run", false) || has_errors(&made.issues) {
        return Ok(Bson::Document(answer));
    }
    let (am, engine) = reach(app, &user, instance, &database, &table).await?;
    let report = run_made(app, &am, &engine, kind, &database, &made, false).await?;
    let ran = all_ran(&report);
    answer.insert("report", report);
    if ran && let Some(asked) = Asked::of(&body) {
        let place = Place { kind, instance: &instance_name, database: &database };
        let mut change = place.change(Operation::DropTable, &made.statements, false);
        change.insert("table", table.as_str());
        record_into(app, &user, person, &asked, kind, change, &mut answer).await;
    }
    Ok(Bson::Document(answer))
}

/// `POST /:apiPath/table-designer/:instanceName/describe-database` : a database there is (`{ database }`) with the
/// options it was made with, and its tables.
pub(super) async fn describe_database(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let (user, instance, kind) = instance_of(app, request, api_path).await?;
    let body = body_of(request);
    let database = databases_of(&body);
    if database.is_empty() {
        return Err(refused("Name the database to read.", 400));
    }
    let (am, engine) = reach(app, &user, instance, &database, "").await?;
    let rows = catalog_rows(app, &am, &engine, &am_ddl::database::queries(kind, &database)).await?;
    let read = am_ddl::database::design_of(kind, &database, &rows);
    if !read.found {
        return Err(refused(format!("There is no database {database}."), 404));
    }
    let tables = engine.catalog().tables(app, &am, &database).await.unwrap_or_default();
    let answer = doc! { "design": read.design, "notes": read.notes, "tables": tables, "kind": kind.name() };
    Ok(Bson::Document(answer))
}

/// The filter of the schemas of the account for a database of an instance, by the name the account gives it.
fn schemas_filter(user: bson::oid::ObjectId, instance: &Document, database: &str) -> Document {
    doc! {
        "instanceName": instance.get_str("name").unwrap_or_default(),
        "databaseName": super::catalog::any_case(&regex_quoted(database)),
        "user": user,
    }
}

/// A name written into a regular expression as it is.
fn regex_quoted(name: &str) -> String {
    let mut quoted = String::with_capacity(name.len());
    for character in name.chars() {
        if "\\^$.|?*+()[]{}".contains(character) {
            quoted.push('\\');
        }
        quoted.push(character);
    }
    quoted
}

/// The schemas the account keeps for the tables of a database.
async fn schemas_of(
    app: &App,
    user: bson::oid::ObjectId,
    instance: &Document,
    database: &str,
) -> Result<Vec<Document>, Thrown> {
    let select = Bson::Document(
        doc! { "_id": 1, "name": 1, "collectionName": 1, "databaseName": 1, "properties": 1, "propertiesCode": 1 },
    );
    generic::find(app, Model::Schemas, &schemas_filter(user, instance, database), Some(&select), None, None, None).await
}

/// The schemas of a database renamed : they say the new name (`databaseName`). How many were.
pub(super) async fn move_schemas(
    app: &App,
    user: bson::oid::ObjectId,
    instance: &Document,
    from: &str,
    to: &str,
) -> Result<u64, Thrown> {
    let filter = generic::cast_filter(Model::Schemas, &schemas_filter(user, instance, from))?;
    let moved = generic::documents(app, Model::Schemas)
        .await
        .update_many(filter, doc! { "$set": { "databaseName": to } })
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    generic::written(app, Model::Schemas).await;
    let instance = instance.get_str("name").unwrap_or_default();
    for database in [from, to] {
        definitions::tell(app, user, Defined::of_table(instance, database, "")).await;
    }
    Ok(moved.modified_count)
}

/// `POST /:apiPath/table-designer/:instanceName/alter-database` : the statements which change a database from the
/// design it was read with (`original`) into a new one (`design`), what they change, and what became of them when
/// the body says to run them (`run`). The schemas of a database renamed follow it unless the body says to keep them
/// (`schemas: "keep"`).
pub(super) async fn alter_database(
    app: &Arc<App>,
    request: &ApiRequest,
    api_path: &str,
    person: Option<&Document>,
) -> Result<Bson, Thrown> {
    let (user, instance, kind) = instance_of(app, request, api_path).await?;
    let body = body_of(request);
    let database = databases_of(&body);
    let mut original = body.get_document("original").cloned().unwrap_or_default();
    let design = object_in(&body, "design");
    // The design it was read with names the database there is.
    if !database.is_empty() {
        original.insert("name", database.as_str());
    }
    let renamed = original.get_str("name").ok() != design.get_str("name").ok();
    let (am, engine) = reach(app, &user, Arc::clone(&instance), &database, "").await?;
    let tables = if renamed && matches!(kind, Kind::MySql | Kind::MariaDb | Kind::MongoDb) {
        engine.catalog().tables(app, &am, &database).await?
    } else {
        Vec::new()
    };
    let altered = am_ddl::database::alter(kind, &original, &design, &tables);
    let mut answer = altered.to_document();
    let made = &altered.generated;
    if !flag(&body, "run", false) || has_errors(&made.issues) || made.statements.is_empty() {
        return Ok(Bson::Document(answer));
    }
    // PostgreSQL renames a database when nobody uses it : the connections of this server to it go first.
    if renamed && kind == Kind::PostgreSql {
        engine.retire();
    }
    let place = goes_outside(app, &am, kind, &database).await;
    let report = run_made(app, &am, &engine, kind, &place, made, false).await?;
    let ran = all_ran(&report);
    answer.insert("report", report);
    if ran && renamed {
        engine.retire();
        if body.get_str("schemas").ok() != Some("keep") {
            let to = design.get_str("name").unwrap_or_default();
            let moved = move_schemas(app, id_of(&user)?, &instance, &database, to).await?;
            answer.insert("schemasMoved", i64::try_from(moved).unwrap_or(i64::MAX));
        }
    }
    if ran && let Some(asked) = Asked::of(&body) {
        // Each server writes the statements again : the change holds the designs.
        let instance_name = instance.get_str("name").unwrap_or_default();
        let change = doc! {
            "operation": Operation::AlterDatabase.name(),
            "instance": instance_name,
            "database": database.as_str(),
            "original": original,
            "design": design,
        };
        record_into(app, &user, person, &asked, kind, change, &mut answer).await;
    }
    Ok(Bson::Document(answer))
}

/// `POST /:apiPath/table-designer/:instanceName/drop-database` : the statements which remove a database (`{
/// database, force }`), the schemas the account keeps for its tables (the panel removes them when the person wants),
/// and what became of the statements when the body says to run them (`run`).
pub(super) async fn drop_database(
    app: &Arc<App>,
    request: &ApiRequest,
    api_path: &str,
    person: Option<&Document>,
) -> Result<Bson, Thrown> {
    let (user, instance, kind) = instance_of(app, request, api_path).await?;
    let body = body_of(request);
    let database = databases_of(&body);
    let force = flag(&body, "force", false);
    let made = am_ddl::database::drop(kind, &database, force);
    let mut answer = made.to_document();
    let schemas: Vec<Document> = schemas_of(app, id_of(&user)?, &instance, &database)
        .await?
        .iter()
        .map(|schema| doc! { "_id": schema.get("_id").cloned().unwrap_or(Bson::Null), "collectionName": schema.get("collectionName").cloned().unwrap_or(Bson::Null) })
        .collect();
    answer.insert("schemas", schemas);
    if !flag(&body, "run", false) || has_errors(&made.issues) {
        return Ok(Bson::Document(answer));
    }
    let instance_name = instance.get_str("name").unwrap_or_default().to_owned();
    let (am, engine) = reach(app, &user, instance, &database, "").await?;
    // The connections this server keeps open to the database go first : PostgreSQL removes no database a connection
    // is open to, and the pages of the panel which read its tables left theirs in the pools.
    engine.retire();
    let place = goes_outside(app, &am, kind, &database).await;
    let report = run_made(app, &am, &engine, kind, &place, &made, false).await?;
    let ran = all_ran(&report);
    if ran {
        engine.retire();
    }
    answer.insert("report", report);
    if ran && let Some(asked) = Asked::of(&body) {
        let mut change =
            doc! { "operation": Operation::DropDatabase.name(), "instance": &instance_name, "database": &database };
        if force {
            change.insert("force", true);
        }
        record_into(app, &user, person, &asked, kind, change, &mut answer).await;
    }
    Ok(Bson::Document(answer))
}

// ── Schemas which follow their tables ────────────────────────────────────────────────────────────────────────────

/// What a table says of its columns, the way a schema says it.
enum TableSays {
    /// There is no such table.
    Missing,
    /// A collection whose validator checks no fields : its documents follow no fixed fields.
    Free,
    Columns(Vec<Expected>),
}

async fn table_says(
    app: &App,
    am: &AmData,
    engine: &Arc<dyn Engine>,
    kind: Kind,
    database: &str,
    table: &str,
) -> Result<TableSays, Thrown> {
    if kind == Kind::MongoDb {
        let read = collection_read(app, am, engine, database, table).await?;
        if !read.found {
            return Ok(TableSays::Missing);
        }
        let expected = schema_sync::expected_of_design(&read.design);
        return Ok(if expected.is_empty() { TableSays::Free } else { TableSays::Columns(expected) });
    }
    let fields = engine.catalog().fields(app, am, database, table).await?;
    Ok(if fields.is_empty() {
        TableSays::Missing
    } else {
        TableSays::Columns(schema_sync::expected_of_fields(&fields))
    })
}

/// The columns the properties of a schema ask for, where the table differs from them : what the designer fills in
/// when the table follows its schema.
fn asked_columns(kind: Kind, properties: &Document, differences: &[schema_sync::Difference]) -> Document {
    let mut columns = Document::new();
    for difference in differences {
        if !matches!(difference.what, "missingInTable" | "type" | "maxLength" | "required")
            || columns.contains_key(&difference.field)
        {
            continue;
        }
        if let Some(column) = properties
            .get(&difference.field)
            .and_then(|property| am_ddl::sync::column_for(kind, &difference.field, property))
        {
            columns.insert(difference.field.clone(), column);
        }
    }
    columns
}

/// `POST /:apiPath/table-designer/:instanceName/sync-status` : for each schema the account keeps of the tables of a
/// database (`{ database, tables }`, the tables named, or all), whether its table says what it says : what differs,
/// and the columns the schema would ask for.
pub(super) async fn sync_status(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let (user, instance, kind) = instance_of(app, request, api_path).await?;
    let body = body_of(request);
    let database = databases_of(&body);
    let named: Option<Vec<String>> = body.get_array("tables").ok().map(|tables| tables.iter().map(to_text).collect());
    let schemas = schemas_of(app, id_of(&user)?, &instance, &database).await?;
    let (am, engine) = reach(app, &user, instance, &database, "").await?;
    let mut statuses = Vec::new();
    for schema in &schemas {
        let table = schema.get("collectionName").map(to_text).unwrap_or_default();
        if named.as_ref().is_some_and(|named| !named.contains(&table)) {
            continue;
        }
        let properties = schema.get_document("properties").cloned().unwrap_or_default();
        let mut status = doc! {
            "table": &table,
            "schemaId": schema.get("_id").cloned().unwrap_or(Bson::Null),
            "schemaName": schema.get("name").cloned().unwrap_or(Bson::Null),
        };
        match table_says(app, &am, &engine, kind, &database, &table).await {
            Ok(TableSays::Columns(expected)) => {
                let differences = schema_sync::differences(&expected, &properties, kind == Kind::MongoDb);
                status.insert("state", if differences.is_empty() { "inSync" } else { "differs" });
                status.insert("columns", asked_columns(kind, &properties, &differences));
                status.insert(
                    "differences",
                    differences.iter().map(schema_sync::Difference::to_document).collect::<Vec<Document>>(),
                );
            }
            Ok(TableSays::Missing) => {
                status.insert("state", "tableMissing");
            }
            Ok(TableSays::Free) => {
                status.insert("state", "free");
            }
            Err(thrown) => {
                status.insert("state", "unreadable");
                status.insert("message", crate::system::indexes::said(&thrown));
            }
        }
        statuses.push(Bson::Document(status));
    }
    Ok(Bson::Array(statuses))
}

/// `POST /:apiPath/table-designer/:instanceName/sync-schema` : the code of the schema of a table changed to say what
/// the table says (`{ database, table, renames: [{ from, to }], renamedFrom, only }`) : the columns renamed keep
/// what their properties say, a table renamed finds its schema by its old name (`renamedFrom`), `only` names the
/// fields to settle (the answer names the old name, `renamedFrom`, when the schema was found by it). A table without a
/// schema gets the code of a new one. Nothing is saved : the panel saves the
/// code as the person saves a schema.
pub(super) async fn sync_schema(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let (user, instance, kind) = instance_of(app, request, api_path).await?;
    let user_id = id_of(&user)?;
    let body = body_of(request);
    let database = databases_of(&body);
    let table = text_of(&body, "table");
    let renamed_from = text_of(&body, "renamedFrom");
    let renames: Vec<(String, String)> = body
        .get_array("renames")
        .map(|renames| {
            renames
                .iter()
                .filter_map(Bson::as_document)
                .map(|rename| (text_of(rename, "from"), text_of(rename, "to")))
                .filter(|(from, to)| !from.is_empty() && !to.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let only: Option<Vec<String>> = body.get_array("only").ok().map(|only| only.iter().map(to_text).collect());
    let schemas = schemas_of(app, user_id, &instance, &database).await?;
    let named = |name: &str| schemas.iter().find(|schema| schema.get_str("collectionName").ok() == Some(name)).cloned();
    // The schema of a table renamed is found by its old name : the answer says so (`renamedFrom`), and the panel
    // moves it to the new name even when its code does not change.
    let (schema, moved_from) = match named(&table) {
        Some(schema) => (Some(schema), Bson::Null),
        None if !renamed_from.is_empty() => match named(&renamed_from) {
            Some(schema) => (Some(schema), Bson::String(renamed_from.clone())),
            None => (None, Bson::Null),
        },
        None => (None, Bson::Null),
    };
    let instance_name = instance.get_str("name").unwrap_or_default().to_owned();
    let (am, engine) = reach(app, &user, instance, &database, &table).await?;
    let expected = match table_says(app, &am, &engine, kind, &database, &table).await? {
        TableSays::Columns(expected) => expected,
        TableSays::Free => Vec::new(),
        TableSays::Missing => return Err(refused(format!("There is no table {table} in {database}."), 404)),
    };
    let Some(schema) = schema else {
        let name = super::databases::generated_name(app, &instance_name, &database, &table, user_id).await?;
        return Ok(Bson::Document(doc! {
            "schemaId": Bson::Null,
            "schemaName": &name,
            "collectionName": &table,
            "before": "",
            "after": schema_sync::fresh(Some(&name), &expected),
            "changed": [format!("a new schema of {} properties", expected.len())],
            "differences": Vec::<Document>::new(),
        }));
    };
    let properties = schema.get_document("properties").cloned().unwrap_or_default();
    let mut differences = schema_sync::differences(&expected, &properties, kind == Kind::MongoDb);
    if let Some(only) = &only {
        differences.retain(|difference| only.contains(&difference.field));
    }
    let code = schema.get_str("propertiesCode").unwrap_or_default().to_owned();
    let patched = schema_sync::patched(&code, &expected, &differences, &renames)
        .await?
        .map_err(|message| refused(message, 400))?;
    Ok(Bson::Document(doc! {
        "schemaId": schema.get("_id").cloned().unwrap_or(Bson::Null),
        "schemaName": schema.get("name").cloned().unwrap_or(Bson::Null),
        "collectionName": &table,
        "renamedFrom": moved_from,
        "before": code,
        "after": patched.code,
        "changed": patched.changed,
        "differences": differences.iter().map(schema_sync::Difference::to_document).collect::<Vec<Document>>(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::script::{Answer, Report};

    #[test]
    fn a_script_is_split_into_what_runs_and_what_is_shown() {
        let read =
            statements_of(Kind::PostgreSql, "CREATE TABLE a (x int);\n\nCREATE TABLE b (y int);").expect("statements");
        assert_eq!(read.len(), 2);
        assert_eq!(read[1].0, Statement::Sql("CREATE TABLE b (y int)".to_owned()));
        assert_eq!(read[1].1, doc! { "line": 3_i64, "text": "CREATE TABLE b (y int)", "truncated": false });
        let read = statements_of(Kind::MongoDb, "db.createCollection(\"a\")").expect("statements");
        assert_eq!(read[0].0, Statement::Command(doc! { "create": "a" }));
        let Err(Thrown::Errors(errors)) = statements_of(Kind::MongoDb, "\ndb.a.find()") else { panic!("refused") };
        assert_eq!(errors[0].get_i64("line").ok(), Some(2));
        assert_eq!(errors[0].get_i32("code").ok(), Some(400));
        let long = "x".repeat(LONGEST_SHOWN + 5);
        let view = shown(1, &long);
        assert_eq!(view.get_str("text").map(str::len).ok(), Some(LONGEST_SHOWN));
        assert_eq!(view.get_bool("truncated").ok(), Some(true));
    }

    #[test]
    fn a_report_says_what_became_of_each_statement() {
        let report = Report {
            ran: vec![
                Ran::Done {
                    millis: 1.5,
                    answer: Answer { rows: vec![], row_count: 0, affected: Some(3), notices: vec!["n".to_owned()] },
                },
                Ran::Failed { millis: 2.0, error: doc! { "message": "no", "code": "42P01" } },
                Ran::Skipped,
            ],
            transaction: None,
            millis: 4.25,
        };
        let views = vec![shown(1, "a"), shown(2, "b"), shown(3, "c")];
        let made = report_of(&report, views);
        assert_eq!(made.get_i64("done").ok(), Some(1));
        assert_eq!(made.get_i64("failed").ok(), Some(1));
        assert_eq!(made.get_i64("skipped").ok(), Some(1));
        assert_eq!(made.get("transaction"), Some(&Bson::Null));
        let statements = made.get_array("statements").expect("statements");
        let first = statements[0].as_document().expect("a statement");
        assert_eq!(first.get_str("status").ok(), Some("done"));
        assert_eq!(first.get_i32("affected").ok(), Some(3));
        assert_eq!(first.get_f64("millis").ok(), Some(1.5));
        let second = statements[1].as_document().expect("a statement");
        assert_eq!(second.get_document("error").ok(), Some(&doc! { "message": "no", "code": "42P01" }));
        assert_eq!(statements[2].as_document().and_then(|third| third.get_str("status").ok()), Some("skipped"));
        let rolled = Report { ran: vec![Ran::Skipped], transaction: Some(Transaction::RolledBack), millis: 0.0 };
        assert_eq!(report_of(&rolled, vec![shown(1, "a")]).get_str("transaction").ok(), Some("rolledBack"));
    }

    #[test]
    fn a_design_is_taken_from_its_place_in_the_body_or_is_the_body() {
        assert_eq!(object_in(&doc! { "design": { "name": "a" } }, "design"), doc! { "name": "a" });
        assert_eq!(object_in(&doc! { "name": "b" }, "design"), doc! { "name": "b" });
        assert!(flag(&doc! { "x": true }, "x", false));
        assert!(flag(&doc! { "x": "yes" }, "x", true));
        assert!(!flag(&doc! {}, "x", false));
    }
}
