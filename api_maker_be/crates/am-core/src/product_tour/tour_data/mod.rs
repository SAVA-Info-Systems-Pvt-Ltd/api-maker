//! Tour data : a small shop made in a database of an instance of the person, the way that kind of database works, so
//! the steps of the tour have rows to show. Listed before it is made ([`listed`]), made in one click ([`add`]), and
//! removed in one click ([`remove`]).
//!
//! What it makes, in order : the database (unless the person picks one it has), the tables, the schemas, the rows. The
//! tables are the designs of the Table Designer ([`kinds::design`]), the rows go through the APIs of each table inside
//! the process, as a call does : conversions, counters and encryption run as for a call, and the orders go with their
//! lines by one master save. When a part fails, what this click made is taken back, and the answer says why.
//!
//! Tour data is found again by the first line of the code of its schemas ([`kinds::MARK`]) : no field of a person or of
//! a schema holds it. A second line says when the tour made the database : only then does a removal remove the
//! database, and only when it holds no table of the person. A database the person had is never removed.
//!
//! A connection string of PostgreSQL which names a database works in that one, whatever a call asks for
//! ([`connects_to`]) : tour data goes there, beside the tables the person has, and no other database is offered or
//! taken.
//!
//! A table goes with the tour data only when the tour made it ([`kinds::is_made_by_the_tour`]), never for its name
//! alone.

pub(crate) mod kinds;
pub(crate) mod shop;

use std::sync::Arc;
use std::time::{Duration, Instant};

use am_ddl::Kind;
use am_value::js::value::{is_truthy, to_text};
use bson::{Bson, Document, doc};

use crate::app::App;
use crate::consts::{InstanceApi, InstanceApiKind, header};
use crate::engine::Engine;
use crate::engine::script::{RunOptions, Statement, Transaction};
use crate::error::Thrown;
use crate::request::{AmData, ApiRequest, Internals};
use crate::sites::generic::{Call, Operation, Origin};
use crate::sites::hooks::common;
use crate::sites::models::Model;

use kinds::{Keys, MADE};
use shop::{TABLES, Table};

/// The start of [`kinds::MARK`] : what the facts look for at the start of a line of the code of a schema.
pub(crate) const MARK_START: &str = "// Tour data of the product tour";

/// The longest name of a database the tour makes or uses : what every kind of database takes.
const LONGEST_DATABASE: usize = 30;

/// How long the making or the removal of tour data holds the account : two clicks do not make it twice.
const HOLD: Duration = Duration::from_secs(300);

/// A refusal of the tour data, in words for the person.
fn refused(message: impl Into<String>) -> Thrown {
    Thrown::bad_request(message)
}

/// What a failure says, in a line.
fn said(thrown: &Thrown) -> String {
    crate::system::indexes::said(thrown)
}

/// The account the tour data is for : the person, who has an account of its own (a developer too).
struct Account {
    document: Arc<Document>,
    id: Bson,
    api_path: String,
}

impl Account {
    fn of(user: &Document) -> Result<Self, Thrown> {
        let api_path = user.get_str("apiPath").unwrap_or_default().to_owned();
        let id = user.get("_id").cloned().unwrap_or(Bson::Null);
        if api_path.is_empty() || matches!(id, Bson::Null) {
            return Err(refused("Tour data is for an account with instances : the root user has none."));
        }
        Ok(Self { document: Arc::new(user.clone()), id, api_path })
    }
}

/// Whether two names of databases are the same database : MySQL and MariaDB do not tell the case of the letters
/// apart, PostgreSQL and MongoDB do.
fn same_name(kind: Kind, left: &str, right: &str) -> bool {
    match kind {
        Kind::MySql | Kind::MariaDb => left.eq_ignore_ascii_case(right),
        _ => left == right,
    }
}

/// The name of a table of the shop a name of the server is, when it is one : with its schema, or without it.
fn shop_table_of(kind: Kind, name: &str) -> Option<&'static Table> {
    let base = match kind.default_schema() {
        Some(schema) => name.strip_prefix(&format!("{schema}.")).unwrap_or(name),
        None => name,
    };
    TABLES.iter().find(|table| table.name.eq_ignore_ascii_case(base))
}

/// What is wrong with a name of a database the person typed, when something is.
fn database_problem(name: &str) -> Option<String> {
    let starts = name.chars().next().is_some_and(|letter| letter.is_ascii_alphabetic());
    let words = name.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '_');
    (!starts || !words || name.len() > LONGEST_DATABASE).then(|| {
        format!("A name of a database is 1 to {LONGEST_DATABASE} letters, digits and _, and starts with a letter.")
    })
}

/// Whether a database is one the server keeps for itself : not one for tour data.
fn is_system_database(kind: Kind, name: &str) -> bool {
    let lower = name.to_lowercase();
    match kind {
        Kind::MongoDb => ["admin", "local", "config"].contains(&lower.as_str()),
        Kind::MySql | Kind::MariaDb => {
            ["mysql", "information_schema", "performance_schema", "sys"].contains(&lower.as_str())
        }
        Kind::PostgreSql => ["template0", "template1"].contains(&lower.as_str()),
    }
}

// ── Tour data on the account ─────────────────────────────────────────────────────────────────────────────────────────

/// Whether the code of a schema is the code of a schema of tour data : a line of it starts with the mark.
#[must_use]
pub(crate) fn is_tour_schema(code: &str) -> bool {
    code.lines().any(|line| line.trim_start().starts_with(MARK_START))
}

/// Whether the code of a schema of tour data says the tour made its database.
fn says_made(code: &str) -> bool {
    code.lines().any(|line| line.trim_start().starts_with(MADE))
}

/// Tour data on the account : a database of an instance, with the schemas of its tables.
#[derive(Debug, Clone)]
pub(crate) struct Found {
    pub(crate) instance: String,
    /// The kind of database of the instance : none when the instance is gone.
    pub(crate) kind: Option<Kind>,
    pub(crate) database: String,
    /// The schemas : their ids, and the names of their tables, in the order of the shop.
    pub(crate) schemas: Vec<(Bson, String)>,
    /// The tour made the database.
    pub(crate) made: bool,
}

impl Found {
    /// What the facts and the panel are told.
    pub(crate) fn to_document(&self) -> Document {
        let tables: Vec<Bson> = self.schemas.iter().map(|(_, table)| Bson::String(table.clone())).collect();
        doc! {
            "instance": &self.instance,
            "type": self.kind.map_or("", Kind::name),
            "label": self.kind.map_or("", Kind::label),
            "database": &self.database,
            "tables": tables,
            "made": self.made,
        }
    }
}

/// The tour data of an account : its schemas say where it is.
///
/// # Errors
///
/// What the database of the installation says.
pub(crate) async fn found_on(app: &App, user: &Bson) -> Result<Vec<Found>, Thrown> {
    let schemas = common::of_account(app, Model::Schemas, user).await?;
    let instances = common::of_account(app, Model::Instances, user).await?;
    let mut found: Vec<Found> = Vec::new();
    for schema in &schemas {
        let code = schema.get_str("propertiesCode").unwrap_or_default();
        if !is_tour_schema(code) {
            continue;
        }
        let text = |name: &str| schema.get_str(name).unwrap_or_default().to_owned();
        let (instance, database, table) = (text("instanceName"), text("databaseName"), text("collectionName"));
        let kind = instances
            .iter()
            .find(|one| one.get_str("name").ok() == Some(instance.as_str()))
            .and_then(|one| Kind::of(one.get_str("type").unwrap_or_default()));
        let id = schema.get("_id").cloned().unwrap_or(Bson::Null);
        let group = found.iter_mut().find(|group| {
            group.instance == instance && same_name(group.kind.unwrap_or(Kind::MongoDb), &group.database, &database)
        });
        match group {
            Some(group) => {
                group.schemas.push((id, table));
                group.made |= says_made(code);
            }
            None => found.push(Found { instance, kind, database, schemas: vec![(id, table)], made: says_made(code) }),
        }
    }
    for group in &mut found {
        let kind = group.kind.unwrap_or(Kind::MongoDb);
        let place = |table: &str| {
            shop_table_of(kind, table)
                .and_then(|table| TABLES.iter().position(|one| one.name == table.name))
                .unwrap_or(TABLES.len())
        };
        group.schemas.sort_by_key(|(_, table)| place(table));
    }
    Ok(found)
}

// ── The instances ────────────────────────────────────────────────────────────────────────────────────────────────────

/// An instance the tour data can be made on : one of the account, in use, of a kind the tour knows.
struct Eligible {
    document: Arc<Document>,
    name: String,
    kind: Kind,
    /// It is the sample instance of a new account.
    sample: bool,
}

/// The instances the tour data can be made on, the person's own first.
async fn eligible(app: &App, account: &Account) -> Result<Vec<Eligible>, Thrown> {
    let mut found: Vec<Eligible> = common::of_account(app, Model::Instances, &account.id)
        .await?
        .into_iter()
        .filter(|instance| instance.get("active").is_none_or(is_truthy))
        .filter_map(|instance| {
            let name = instance.get_str("name").ok()?.to_owned();
            let kind = Kind::of(instance.get_str("type").unwrap_or_default())?;
            let sample = instance.get_str("connectionString").ok() == Some(super::sample::SAMPLE_CONNECTION_PATH);
            Some(Eligible { document: Arc::new(instance), name, kind, sample })
        })
        .collect();
    found.sort_by_key(|instance| instance.sample);
    Ok(found)
}

/// The instance a body names, of the account.
async fn instance_named(app: &App, account: &Account, body: &Document) -> Result<Eligible, Thrown> {
    let name = body.get_str("instance").unwrap_or_default().trim().to_owned();
    if name.is_empty() {
        return Err(refused("Name the instance to put tour data on."));
    }
    eligible(app, account).await?.into_iter().find(|instance| instance.name == name).ok_or_else(|| {
        refused(format!("No instance '{name}' takes tour data : it is made on MongoDB, MySQL, MariaDB and PostgreSQL."))
    })
}

/// What reaches a database of an instance : `""` for none.
async fn reach(
    app: &App,
    account: &Account,
    instance: &Eligible,
    database: &str,
) -> Result<(AmData, Arc<dyn Engine>), Thrown> {
    crate::sites::instances::reach(app, &account.document, Arc::clone(&instance.document), database, "").await
}

/// The database every call of an instance works in, when its connection string names one (PostgreSQL) : whatever
/// database the call asks for. `None` : a call works in the one it asks for.
async fn connects_to(app: &App, account: &Account, instance: &Eligible) -> Result<Option<String>, Thrown> {
    let (am, _) = reach(app, account, instance, "").await?;
    Ok(Some(app.links.database(app, &am, "")).filter(|named| !named.is_empty()))
}

/// The databases of the server of an instance, but the ones it keeps for itself.
async fn databases_of(app: &App, account: &Account, instance: &Eligible) -> Result<Vec<String>, Thrown> {
    let (am, engine) = reach(app, account, instance, "").await?;
    let mut names = engine.catalog().databases(app, &am).await?;
    names.retain(|name| !name.is_empty() && !is_system_database(instance.kind, name));
    names.sort_by_key(|name| name.to_lowercase());
    Ok(names)
}

// ── What would be made ───────────────────────────────────────────────────────────────────────────────────────────────

/// The tables of the shop on a kind of database, with their rows : what the card lists.
fn tables_of(kind: Kind) -> Vec<Bson> {
    let counts = shop::counts();
    TABLES
        .iter()
        .map(|table| {
            let rows = counts.iter().find(|(name, _)| *name == table.name).map_or(0, |(_, count)| *count);
            Bson::Document(doc! {
                "name": kinds::table_name(kind, table.name),
                "base": table.name,
                "about": table.about,
                "rows": i64::try_from(rows).unwrap_or(0),
                "relations": table.points_at().count() > 0 || !table.many.is_empty(),
            })
        })
        .collect()
}

/// `tour-data` : the instances tour data can go on, what it would be on one (`{ instance }`, else the first of the
/// person's own which has none), the databases its server has, and the tour data on the account. `connectsTo` is the
/// database the connection string of the instance names, when every call works in that one : it is the only one offered.
///
/// # Errors
///
/// What the database of the installation says. A server which does not answer is told in the answer.
pub(crate) async fn listed(app: &Arc<App>, user: &Document, body: &Document) -> Result<Document, Thrown> {
    let account = Account::of(user)?;
    let instances = eligible(app, &account).await?;
    let found = found_on(app, &account.id).await?;
    let asked = body.get_str("instance").unwrap_or_default();
    let has_data = |name: &str| found.iter().any(|group| group.instance == name);
    let chosen = instances
        .iter()
        .find(|instance| instance.name == asked)
        .or_else(|| instances.iter().find(|instance| !instance.sample && !has_data(&instance.name)))
        .or_else(|| instances.first());
    let listed: Vec<Bson> = instances
        .iter()
        .map(|instance| {
            Bson::Document(doc! {
                "name": &instance.name,
                "type": instance.kind.name(),
                "label": instance.kind.label(),
                "sample": instance.sample,
                "hasTourData": has_data(&instance.name),
            })
        })
        .collect();
    let total: usize = shop::counts().iter().map(|(_, count)| count).sum();
    let mut answer = doc! {
        "instances": listed,
        "found": found.iter().map(|group| Bson::Document(group.to_document())).collect::<Vec<_>>(),
        "instance": Bson::Null,
        "rows": i64::try_from(total).unwrap_or(0),
    };
    let Some(instance) = chosen else { return Ok(answer) };
    let kind = instance.kind;
    let database = kinds::DEFAULT_DATABASE;
    answer.insert("instance", instance.name.as_str());
    answer.insert("type", kind.name());
    answer.insert("label", kind.label());
    answer.insert("database", database);
    answer.insert("tables", tables_of(kind));
    answer.insert("notes", kinds::notes(kind));
    answer.insert("connectsTo", Bson::Null);
    match databases_of(app, &account, instance).await {
        Ok(mut names) => {
            let named = connects_to(app, &account, instance).await?;
            answer.insert("reachable", true);
            answer.insert("problem", Bson::Null);
            answer.insert("taken", named.is_some() || names.iter().any(|name| same_name(kind, name, database)));
            if let Some(named) = named {
                names.retain(|name| same_name(kind, name, &named));
                answer.insert("database", named.as_str());
                answer.insert("connectsTo", named);
            }
            answer.insert("databases", names);
        }
        Err(thrown) => {
            answer.insert("reachable", false);
            answer.insert("problem", said(&thrown));
            answer.insert("taken", false);
            answer.insert("databases", Bson::Null);
        }
    }
    Ok(answer)
}

// ── Making it ────────────────────────────────────────────────────────────────────────────────────────────────────────

/// Where the tour data goes : the path of the account, the instance, the database.
struct Place<'a> {
    account: &'a Account,
    instance: &'a Eligible,
    database: String,
    /// The password of every customer, when they have one (the demo customers of the Database Installer) : hashed by
    /// the schema as it is saved.
    customer_password: Option<&'a str>,
}

/// What a click made so far : what is taken back when a later part fails.
#[derive(Default)]
struct Made {
    database: bool,
    tables: Vec<&'static str>,
    schemas: Vec<Bson>,
}

/// Runs statements in a database of the server, one after the other, and says what went wrong in a line.
async fn run(
    app: &App,
    am: &AmData,
    engine: &Arc<dyn Engine>,
    database: &str,
    statements: &[Statement],
    atomic: bool,
) -> Result<(), String> {
    let options = RunOptions { stop_on_error: true, atomic };
    let report =
        engine.catalog().run_script(app, am, database, statements, options).await.map_err(|thrown| said(&thrown))?;
    if let Some(error) = report.first_error() {
        return Err(error.get_str("message").map_or_else(|_| error.to_string(), str::to_owned));
    }
    if report.transaction == Some(Transaction::RolledBack) {
        return Err("the statements were taken back".to_owned());
    }
    Ok(())
}

/// The statements of what `am_ddl` made, as they run : commands of MongoDB, else statements of SQL.
fn runnable(kind: Kind, made: &am_ddl::Generated) -> Result<Vec<Statement>, String> {
    if let Some(issue) = made.issues.iter().find(|issue| issue.is_error()) {
        return Err(issue.message.clone());
    }
    if kind == Kind::MongoDb {
        let read = am_ddl::mongo::parse(&made.script).map_err(|problem| problem.to_string())?;
        return Ok(read.into_iter().map(|statement| Statement::Command(statement.command)).collect());
    }
    Ok(made.statements.iter().cloned().map(Statement::Sql).collect())
}

/// A call of an API of a table of the tour data, inside the process, as the person would make it : what it answered
/// (`data`).
async fn call(
    app: &Arc<App>,
    place: &Place<'_>,
    table: &str,
    kind: InstanceApiKind,
    body: Bson,
) -> Result<Bson, Thrown> {
    let tail = match kind {
        InstanceApiKind::MasterSave => "/master-save",
        _ => "/save-single-or-multiple",
    };
    let (api_path, instance) = (&place.account.api_path, &place.instance.name);
    let request_id = uuid::Uuid::new_v4().to_string();
    let url = format!("{}/{api_path}/{instance}/{}/{table}{tail}", crate::consts::path::SCHEMA, place.database);
    let params = doc! {
        "apiPath": api_path,
        "instanceName": instance,
        "database": &place.database,
        "collection": table,
    };
    let request = ApiRequest {
        method: "POST".to_owned(),
        url,
        headers: doc! { header::REQUEST_ID: request_id.clone() },
        params,
        query: Bson::Undefined,
        body,
        // A call of the server itself, as code of the account makes one : nobody is asked who calls, and the calls it
        // makes on its way (a unique value looked for, the highest number of a counter) are ones of its own too.
        internals: Internals {
            skip_api_access_check: true,
            is_api_request_from_user: Some(false),
            ..Internals::default()
        },
        request_id,
        request_time: 0,
        remote_ip: "127.0.0.1".to_owned(),
        there: None,
        files: None,
        secure: false,
    };
    let mut envelope = crate::boxed(crate::instance::call(app, request, InstanceApi { kind, schema: true })).await?;
    if let Some(Bson::Array(errors)) = envelope.get("errors")
        && !errors.is_empty()
    {
        return Err(Thrown::Errors(errors.iter().filter_map(|error| error.as_document().cloned()).collect()));
    }
    Ok(envelope.remove("data").unwrap_or(Bson::Null))
}

/// The rows an answer of a save holds.
fn saved_rows(answer: Bson) -> Vec<Document> {
    match answer {
        Bson::Array(rows) => rows.into_iter().filter_map(|row| row.as_document().cloned()).collect(),
        Bson::Document(row) => vec![row],
        _ => Vec::new(),
    }
}

/// Saves rows of a table, and keeps the keys they got : each saved row is found again by the column which tells the
/// rows apart. `numbers` are the numbers of the rows in the shop.
async fn save_rows(
    app: &Arc<App>,
    place: &Place<'_>,
    table: &'static Table,
    rows: Vec<(usize, Document)>,
    keys: &mut Keys,
) -> Result<usize, Thrown> {
    if rows.is_empty() {
        return Ok(0);
    }
    let kind = place.instance.kind;
    let name = kinds::table_name(kind, table.name);
    let body: Vec<Bson> = rows.iter().map(|(_, row)| Bson::Document(kinds::row_for(table, row, keys))).collect();
    let count = body.len();
    let saved = saved_rows(call(app, place, &name, InstanceApiKind::BulkInsert, Bson::Array(body)).await?);
    if let Some(natural) = table.natural {
        for (number, row) in &rows {
            let wanted = row.get(natural);
            let found = saved.iter().find(|saved| saved.get(natural) == wanted);
            if let Some(key) = found.and_then(|saved| saved.get(kinds::key(kind))) {
                keys.insert((table.name, *number), key.clone());
            }
        }
    }
    Ok(count)
}

/// Saves the orders with their lines, by one master save : the answer holds the orders in the order they were given.
async fn save_orders(
    app: &Arc<App>,
    place: &Place<'_>,
    orders: &[Document],
    lines: &[Document],
    keys: &mut Keys,
) -> Result<(usize, usize), Thrown> {
    let kind = place.instance.kind;
    let mut body = Vec::with_capacity(orders.len());
    for (at, order) in orders.iter().enumerate() {
        let number = i64::try_from(at + 1).unwrap_or(0);
        let mut row = kinds::row_for(&shop::ORDERS, order, keys);
        let items: Vec<Bson> = lines
            .iter()
            .filter(|line| line.get_i64("order_id").ok() == Some(number))
            .map(|line| {
                let mut item = kinds::row_for(&shop::ORDER_ITEMS, line, keys);
                // The master save gives each line the key of its order.
                item.remove("order_id");
                Bson::Document(item)
            })
            .collect();
        row.insert("items", items);
        body.push(Bson::Document(row));
    }
    let name = kinds::table_name(kind, shop::ORDERS.name);
    let saved = saved_rows(call(app, place, &name, InstanceApiKind::MasterSave, Bson::Array(body)).await?);
    for (at, row) in saved.iter().enumerate() {
        if let Some(key) = row.get(kinds::key(kind)) {
            keys.insert((shop::ORDERS.name, at + 1), key.clone());
        }
    }
    Ok((orders.len(), lines.len()))
}

/// Saves the rows of the shop, each table after the ones it points at : the categories which sit under another one
/// after the others. Says how many rows each table got.
async fn save_shop(app: &Arc<App>, place: &Place<'_>) -> Result<Vec<(&'static str, usize)>, Thrown> {
    let rows = shop::rows(bson::DateTime::now().timestamp_millis());
    let rows_of =
        |name: &str| rows.iter().find(|(table, _)| *table == name).map(|(_, rows)| rows.clone()).unwrap_or_default();
    let numbered = |rows: Vec<Document>| -> Vec<(usize, Document)> {
        rows.into_iter().enumerate().map(|(at, row)| (at + 1, row)).collect()
    };
    let mut keys = Keys::new();
    let mut counts = Vec::new();
    let (roots, under): (Vec<_>, Vec<_>) = numbered(rows_of(shop::CATEGORIES.name))
        .into_iter()
        .partition(|(_, row)| matches!(row.get("parent_id"), Some(Bson::Null) | None));
    let mut categories = save_rows(app, place, &shop::CATEGORIES, roots, &mut keys).await?;
    categories += save_rows(app, place, &shop::CATEGORIES, under, &mut keys).await?;
    counts.push((shop::CATEGORIES.name, categories));
    for table in [&shop::CUSTOMERS, &shop::PRODUCTS] {
        let mut rows = rows_of(table.name);
        if table.name == shop::CUSTOMERS.name
            && let Some(password) = place.customer_password
        {
            rows.iter_mut().for_each(|row| {
                row.insert("password", password);
            });
        }
        let count = save_rows(app, place, table, numbered(rows), &mut keys).await?;
        counts.push((table.name, count));
    }
    let (orders, lines) =
        save_orders(app, place, &rows_of(shop::ORDERS.name), &rows_of(shop::ORDER_ITEMS.name), &mut keys).await?;
    counts.push((shop::ORDERS.name, orders));
    counts.push((shop::ORDER_ITEMS.name, lines));
    let reviews = save_rows(app, place, &shop::REVIEWS, numbered(rows_of(shop::REVIEWS.name)), &mut keys).await?;
    counts.push((shop::REVIEWS.name, reviews));
    Ok(counts)
}

/// Makes the database, the tables, the schemas and the rows, noting in `made` what is there so far.
async fn fill(
    app: &Arc<App>,
    place: &Place<'_>,
    existing: bool,
    made: &mut Made,
) -> Result<Vec<(&'static str, usize)>, Thrown> {
    let (account, instance, database) = (place.account, place.instance, place.database.as_str());
    let kind = instance.kind;
    if !existing {
        // MongoDB makes a database with its first collection.
        made.database = true;
        if kind.is_sql() {
            let design = kinds::database_design(kind, database);
            let generated = am_ddl::database::generate(kind, &design, "");
            let statements = runnable(kind, &generated).map_err(refused)?;
            let outside = crate::sites::instances::designer::outside(kind, database);
            let (am, engine) = reach(app, account, instance, &outside).await?;
            if let Err(why) = run(app, &am, &engine, &outside, &statements, false).await {
                made.database = false;
                return Err(refused(format!(
                    "The server did not make the database {database} : {why} Pick a database you have instead."
                )));
            }
        }
    }
    let (am, engine) = reach(app, account, instance, database).await?;
    for table in &TABLES {
        let generated = am_ddl::table(kind, &kinds::design(kind, table));
        let statements = runnable(kind, &generated).map_err(refused)?;
        if let Err(why) = run(app, &am, &engine, database, &statements, kind.transactional_ddl()).await {
            return Err(refused(format!("The table {} could not be made : {why}", table.name)));
        }
        made.tables.push(table.name);
    }
    let schemas = common::of_account(app, Model::Schemas, &account.id).await?;
    let mut taken: Vec<String> =
        schemas.iter().filter_map(|schema| schema.get_str("name").ok().map(str::to_owned)).collect();
    for table in &TABLES {
        let collection = kinds::table_name(kind, table.name);
        let name = crate::sites::instances::schema_code::schema_name(&instance.name, database, &collection, &taken);
        taken.push(name.clone());
        let code = kinds::schema_code(kind, table, database, made.database, &name);
        let body = doc! {
            "guid": crate::sites::new_guid(),
            "instanceName": &instance.name,
            "databaseName": database,
            "collectionName": &collection,
            "propertiesCode": code,
            "active": true,
            // The schemas name their account by the text of its id.
            "user": to_text(&account.id),
        };
        let mut save = Call::new(Model::Schemas, Operation::Create);
        save.body = Bson::Document(body);
        save.origin = Origin::Internal;
        let saved = common::internal(app, save).await.map_err(|thrown| {
            refused(format!("The schema of {} could not be saved : {}", table.name, said(&thrown)))
        })?;
        let id = saved.as_document().and_then(|saved| saved.get("_id")).cloned().unwrap_or(Bson::Null);
        made.schemas.push(id);
    }
    save_shop(app, place).await.map_err(|thrown| refused(format!("The rows could not be saved : {}", said(&thrown))))
}

/// Removes a schema of the account through its route : its counters go with it.
async fn remove_schema(app: &Arc<App>, id: &Bson) -> Result<(), Thrown> {
    let mut call = Call::new(Model::Schemas, Operation::Remove);
    call.id = Some(to_text(id));
    call.origin = Origin::Internal;
    common::internal(app, call).await.map(|_| ())
}

/// Removes a database the tour made, with what it holds : the connections to it are closed first.
async fn drop_database(app: &App, account: &Account, instance: &Eligible, database: &str) -> Result<(), String> {
    let kind = instance.kind;
    let (statements, place) = if kind == Kind::MongoDb {
        (vec![Statement::Command(doc! { "dropDatabase": 1 })], database.to_owned())
    } else {
        let generated = am_ddl::database::drop(kind, database, true);
        (runnable(kind, &generated)?, crate::sites::instances::designer::outside(kind, database))
    };
    let (am, engine) = reach(app, account, instance, &place).await.map_err(|thrown| said(&thrown))?;
    engine.retire();
    let ran = run(app, &am, &engine, &place, &statements, false).await;
    engine.retire();
    ran
}

/// Removes tables of the shop from a database, the ones which point at others first. Says which could not go, and why.
async fn drop_tables(
    app: &App,
    account: &Account,
    instance: &Eligible,
    database: &str,
    tables: &[&'static str],
) -> Vec<(&'static str, String)> {
    let kind = instance.kind;
    let (am, engine) = match reach(app, account, instance, database).await {
        Ok(reached) => reached,
        Err(thrown) => {
            let why = said(&thrown);
            return tables.iter().map(|table| (*table, why.clone())).collect();
        }
    };
    let mut failed = Vec::new();
    for table in TABLES.iter().rev().filter(|table| tables.contains(&table.name)) {
        let generated = am_ddl::alter::drop_table(kind, kind.default_schema(), table.name, false, true);
        let statements = match runnable(kind, &generated) {
            Ok(statements) => statements,
            Err(why) => {
                failed.push((table.name, why));
                continue;
            }
        };
        if let Err(why) = run(app, &am, &engine, database, &statements, false).await {
            failed.push((table.name, why));
        }
    }
    failed
}

/// Takes back what a click made, the last first. What can not be taken back is logged : the answer says what failed.
async fn take_back(app: &Arc<App>, place: &Place<'_>, made: &Made) {
    for id in made.schemas.iter().rev() {
        if let Err(thrown) = remove_schema(app, id).await {
            tracing::warn!(?thrown, "the tour could not take back a schema of the tour data");
        }
    }
    let (account, instance, database) = (place.account, place.instance, place.database.as_str());
    if made.database {
        if let Err(why) = drop_database(app, account, instance, database).await {
            tracing::warn!(%why, database, "the tour could not take back the database of the tour data");
        }
    } else {
        for (table, why) in drop_tables(app, account, instance, database, &made.tables).await {
            tracing::warn!(%why, table, "the tour could not take back a table of the tour data");
        }
    }
}

/// `add-tour-data` : the shop made on an instance (`{ instance, database, existing }`) : in a new database of its name
/// (`tour_shop` when it names none), or in a database the server has when `existing` says so, where none of its tables
/// may be. Answers the tables with their rows, and the tables the steps use.
///
/// # Errors
///
/// What is refused before anything is made, and what failed : what was made is taken back then.
pub(crate) async fn add(app: &Arc<App>, user: &Document, body: &Document) -> Result<Document, Thrown> {
    add_with(app, user, body, None).await
}

/// [`add`], every customer saved with `customer_password` when there is one : the sample shop of the Database Installer,
/// whose demo customers log in.
///
/// # Errors
///
/// As [`add`].
pub(crate) async fn add_with(
    app: &Arc<App>,
    user: &Document,
    body: &Document,
    customer_password: Option<&str>,
) -> Result<Document, Thrown> {
    let started = Instant::now();
    let account = Account::of(user)?;
    let instance = instance_named(app, &account, body).await?;
    let existing = body.get_bool("existing").unwrap_or(false);
    let database = body.get_str("database").map(str::trim).unwrap_or_default();
    let database = if database.is_empty() { kinds::DEFAULT_DATABASE.to_owned() } else { database.to_owned() };
    if let Some(problem) = database_problem(&database) {
        return Err(refused(problem));
    }
    let key = format!("AM:important:lock:tour-data:{}", to_text(&account.id));
    let Some(held) = crate::locks::try_take(&app.events, &key, HOLD, 1).await else {
        return Err(refused("Tour data is being made or removed on this account. Try again in a minute."));
    };
    let place = Place { account: &account, instance: &instance, database, customer_password };
    let answer = add_held(app, &place, existing).await;
    crate::locks::release(&app.events, held).await;
    let mut answer = answer?;
    answer.insert("millis", i64::try_from(started.elapsed().as_millis()).unwrap_or(i64::MAX));
    Ok(answer)
}

/// What [`add`] does once it holds the account.
async fn add_held(app: &Arc<App>, place: &Place<'_>, existing: bool) -> Result<Document, Thrown> {
    let (account, instance, database) = (place.account, place.instance, place.database.as_str());
    let kind = instance.kind;
    let names: Vec<String> = TABLES.iter().map(|table| kinds::table_name(kind, table.name)).collect();
    // Tables asked for in another database than the one the connection string names would be made in that one.
    if let Some(named) = connects_to(app, account, instance).await?
        && !same_name(kind, &named, database)
    {
        return Err(refused(format!(
            "The connection string of {} names the database {named} : every call works in that one. Put the tour data in {named}, or take the name out of the connection string.",
            instance.name
        )));
    }
    // Schemas of these tables, tour data or not : nothing the person has is written over.
    let schemas = common::of_account(app, Model::Schemas, &account.id).await?;
    let taken: Vec<String> = schemas
        .iter()
        .filter(|schema| {
            schema.get_str("instanceName").ok() == Some(instance.name.as_str())
                && same_name(kind, schema.get_str("databaseName").unwrap_or_default(), database)
        })
        .filter_map(|schema| schema.get_str("collectionName").ok().map(str::to_owned))
        .filter(|table| names.iter().any(|name| same_name(kind, name, table)))
        .collect();
    if !taken.is_empty() {
        let tour = found_on(app, &account.id)
            .await?
            .into_iter()
            .any(|group| group.instance == instance.name && same_name(kind, &group.database, database));
        return Err(refused(if tour {
            format!("Tour data is on {} in {database} already.", instance.name)
        } else {
            format!("Schemas of {} are on the account already, in {database}.", taken.join(", "))
        }));
    }
    let databases = databases_of(app, account, instance)
        .await
        .map_err(|thrown| refused(format!("The server of {} does not answer : {}", instance.name, said(&thrown))))?;
    let there = databases.iter().any(|name| same_name(kind, name, database));
    if !existing && there {
        return Err(refused(format!(
            "A database {database} is there already. Pick it as a database you have, or give another name."
        )));
    }
    if existing {
        // MongoDB lists a database once it holds a collection : a name it does not list is one with none of them.
        if !there && kind != Kind::MongoDb {
            return Err(refused(format!("{} has no database {database}.", instance.name)));
        }
        let (am, engine) = reach(app, account, instance, database).await?;
        let tables = engine.catalog().tables(app, &am, database).await?;
        let clash: Vec<String> = names
            .iter()
            .filter(|name| tables.iter().any(|table| same_name(Kind::MySql, table, name)))
            .cloned()
            .collect();
        if !clash.is_empty() {
            return Err(refused(format!(
                "{database} has tables of these names already : {}. Pick another database.",
                clash.join(", ")
            )));
        }
    }
    let mut made = Made::default();
    let counts = match fill(app, place, existing, &mut made).await {
        Ok(counts) => counts,
        Err(thrown) => {
            take_back(app, place, &made).await;
            return Err(thrown);
        }
    };
    let pick = |table: &str| doc! { "instance": &instance.name, "database": database, "table": kinds::table_name(kind, table) };
    let tables: Vec<Bson> = counts
        .iter()
        .map(|(table, rows)| {
            Bson::Document(doc! {
                "name": kinds::table_name(kind, table),
                "base": *table,
                "rows": i64::try_from(*rows).unwrap_or(0),
            })
        })
        .collect();
    Ok(doc! {
        "instance": &instance.name,
        "type": kind.name(),
        "label": kind.label(),
        "database": database,
        "made": made.database,
        "tables": tables,
        "rows": i64::try_from(counts.iter().map(|(_, rows)| rows).sum::<usize>()).unwrap_or(0),
        "pick": pick(shop::FIRST_PICK),
        "relationPick": pick(shop::RELATION_PICK),
    })
}

// ── Removing it ──────────────────────────────────────────────────────────────────────────────────────────────────────

/// The tables a removal finds where the calls of an instance work.
#[derive(Default)]
struct There {
    /// The ones the tour made.
    ours: Vec<&'static str>,
    /// How many of the person are beside them.
    others: usize,
    /// The ones among those which have the name of a table of the shop.
    alike: Vec<String>,
    /// The database the calls work in, when it is not the one the tour data is in.
    elsewhere: Option<String>,
}

/// Looks for the tables of tour data in its database. A name alone makes no table one of the tour : the instance may
/// lead to another server by now, or to another database, where the person has an `orders` of their own. (Before
/// 25 December 2026 a removal took it. The tour also made its tables in the database a connection string names, and
/// said they were in the one it had made : they are found there, and go.)
async fn look(app: &App, account: &Account, instance: &Eligible, database: &str) -> Result<There, Thrown> {
    let kind = instance.kind;
    let (am, engine) = reach(app, account, instance, database).await?;
    let works_in = app.links.database(app, &am, database);
    let elsewhere = (!same_name(kind, &works_in, database)).then_some(works_in);
    let mut there = There { elsewhere, ..There::default() };
    for name in engine.catalog().tables(app, &am, database).await? {
        let Some(table) = shop_table_of(kind, &name) else {
            there.others += 1;
            continue;
        };
        let read = crate::sites::instances::designer::table_itself(app, &am, &engine, kind, database, &name).await?;
        if kinds::is_made_by_the_tour(kind, table, &read.design) {
            there.ours.push(table.name);
        } else {
            there.others += 1;
            there.alike.push(name);
        }
    }
    Ok(there)
}

/// `remove-tour-data` : the tour data of the account removed (`{ instance, database }` names one, else all of it) :
/// its tables, its schemas, and the database when the tour made it and it holds nothing else. Says what went, what
/// stayed and why.
///
/// # Errors
///
/// What the database of the installation says.
pub(crate) async fn remove(app: &Arc<App>, user: &Document, body: &Document) -> Result<Document, Thrown> {
    let account = Account::of(user)?;
    let key = format!("AM:important:lock:tour-data:{}", to_text(&account.id));
    let Some(held) = crate::locks::try_take(&app.events, &key, HOLD, 1).await else {
        return Err(refused("Tour data is being made or removed on this account. Try again in a minute."));
    };
    let answer = remove_held(app, &account, body).await;
    crate::locks::release(&app.events, held).await;
    answer
}

/// What [`remove`] does once it holds the account.
async fn remove_held(app: &Arc<App>, account: &Account, body: &Document) -> Result<Document, Thrown> {
    let instance_asked = body.get_str("instance").unwrap_or_default();
    let database_asked = body.get_str("database").unwrap_or_default();
    let instances = eligible(app, account).await?;
    let (mut removed, mut failed) = (Vec::new(), Vec::new());
    for group in found_on(app, &account.id).await? {
        let kind = group.kind.unwrap_or(Kind::MongoDb);
        if (!instance_asked.is_empty() && group.instance != instance_asked)
            || (!database_asked.is_empty() && !same_name(kind, &group.database, database_asked))
        {
            continue;
        }
        let told = |why: &str| doc! { "instance": &group.instance, "database": &group.database, "why": why };
        let Some(instance) = instances.iter().find(|one| one.name == group.instance) else {
            // The instance is gone : only the schemas are left of it.
            for (id, _) in &group.schemas {
                if let Err(thrown) = remove_schema(app, id).await {
                    tracing::warn!(?thrown, "the tour could not remove a schema of the tour data");
                }
            }
            removed.push(Bson::Document(doc! {
                "instance": &group.instance, "database": &group.database, "tables": 0, "databaseRemoved": false,
            }));
            continue;
        };
        let database = group.database.as_str();
        let There { ours, others, alike, elsewhere } = match look(app, account, instance, database).await {
            Ok(there) => there,
            Err(thrown) => {
                failed.push(Bson::Document(told(&format!("The server does not answer : {}", said(&thrown)))));
                continue;
            }
        };
        if let Some(works_in) = elsewhere.as_ref().filter(|_| ours.is_empty()) {
            failed.push(Bson::Document(told(&format!(
                "The connection string of {} names the database {works_in} now, where no tour data is. Take the name out of the connection string, then remove the tour data again.",
                instance.name
            ))));
            continue;
        }
        let whole = group.made && others == 0 && elsewhere.is_none();
        let refusals = if whole {
            match drop_database(app, account, instance, database).await {
                Ok(()) => Vec::new(),
                Err(why) => ours.iter().map(|table| (*table, why.clone())).collect(),
            }
        } else {
            drop_tables(app, account, instance, database, &ours).await
        };
        // A schema goes with its table : one whose table could not go stays, so the two still agree.
        for (id, table) in &group.schemas {
            let base = shop_table_of(kind, table).map(|table| table.name);
            if base.is_some_and(|base| refusals.iter().any(|(failed, _)| *failed == base)) {
                continue;
            }
            if let Err(thrown) = remove_schema(app, id).await {
                failed.push(Bson::Document(told(&format!("The schema of {table} : {}", said(&thrown)))));
            }
        }
        for (table, why) in &refusals {
            failed.push(Bson::Document(told(&format!("The table {table} stays : {why}"))));
        }
        let mut why = Vec::new();
        if let Some(works_in) = elsewhere.filter(|_| group.made) {
            why.push(format!(
                "The database {database} stays : the connection string of {} names {works_in}, so the tour can not look into it.",
                instance.name
            ));
        } else if group.made && others > 0 {
            why.push(format!("The database {database} stays : it holds tables of yours."));
        }
        if !alike.is_empty() {
            why.push(format!("Left alone, since the tour did not make them : {}.", alike.join(", ")));
        }
        let mut done = doc! {
            "instance": &group.instance,
            "database": database,
            "tables": i64::try_from(ours.len() - refusals.len()).unwrap_or(0),
            "databaseRemoved": whole && refusals.is_empty(),
        };
        if !why.is_empty() {
            done.insert("why", why.join(" "));
        }
        removed.push(Bson::Document(done));
    }
    Ok(doc! { "removed": removed, "failed": failed })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_schema_of_tour_data_is_known_by_its_first_line() {
        assert!(kinds::MARK.starts_with(MARK_START));
        let code = kinds::schema_code(Kind::MySql, &shop::ORDERS, "tour_shop", true, "n");
        assert!(is_tour_schema(&code) && says_made(&code));
        let kept = kinds::schema_code(Kind::MySql, &shop::ORDERS, "appdb", false, "n");
        assert!(is_tour_schema(&kept) && !says_made(&kept));
        assert!(!is_tour_schema("import { EType } from 'types';\nlet schema = {};"));
        // A schema of the person which only names the tour in a comment of its own is no tour data.
        assert!(!is_tour_schema("let schema = {}; // the product tour"));
    }

    #[test]
    fn a_name_of_a_database_is_one_every_kind_takes() {
        assert!(database_problem("tour_shop").is_none());
        assert!(database_problem("TOUR_SHOP").is_none());
        assert!(database_problem("a").is_none());
        for wrong in ["", "1shop", "tour-shop", "tour shop", "a;drop", "x".repeat(31).as_str(), "naïve"] {
            assert!(database_problem(wrong).is_some(), "{wrong}");
        }
    }

    #[test]
    fn the_databases_a_server_keeps_for_itself_are_left_out() {
        assert!(is_system_database(Kind::MongoDb, "admin"));
        assert!(is_system_database(Kind::MySql, "INFORMATION_SCHEMA"));
        assert!(is_system_database(Kind::PostgreSql, "template1"));
        assert!(!is_system_database(Kind::PostgreSql, "postgres"), "an app may use the database postgres");
        assert!(!is_system_database(Kind::MySql, "tour_shop"));
    }

    #[test]
    fn a_table_of_the_server_is_found_as_a_table_of_the_shop() {
        assert_eq!(shop_table_of(Kind::PostgreSql, "public.orders").map(|table| table.name), Some("orders"));
        assert_eq!(shop_table_of(Kind::MySql, "order_items").map(|table| table.name), Some("order_items"));
        assert!(shop_table_of(Kind::PostgreSql, "sales.orders").is_none(), "another schema is another table");
        assert!(shop_table_of(Kind::MySql, "invoices").is_none());
        assert!(same_name(Kind::MySql, "Tour_Shop", "tour_shop"));
        assert!(!same_name(Kind::PostgreSql, "Tour_Shop", "tour_shop"));
    }
}
