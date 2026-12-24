//! What a write of a table makes old of what was kept : the answers of the table, the ones which hold rows of it or of a table
//! the database changes with it ([`crate::links`]), the ones of custom APIs which name one of these, and what is read for
//! tokens.
//!
//! What an account keeps ([`Keeps`]) and what a write makes old of it ([`Plan`]) is worked out once, and again when something it
//! follows from changed. A write costs one look at that, and one command to Redis when somebody was given an answer which can be
//! old now. An account which keeps nothing has no work with its writes.
//!
//! (While the changes of other servers can not be heard nothing of it gets older than what is told once more :
//! [`am_meta::events::listen`] says every two seconds that everything can be old.)

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use am_ddl::Kind;
use am_value::js::value::is_truthy;
use bson::oid::ObjectId;
use bson::{Bson, Document, doc};
use parking_lot::RwLock;

use crate::app::{App, Derived, collection};
use crate::cache::{self, Change, Place, Stale, one_name};
use crate::consts::text;
use crate::error::Outcome;
use crate::links::sql::{self, Columns, Does, Event};
use crate::links::{self, Graph, Reached, Table, TableOf, Together};
use crate::number_of;
use crate::request::{AmData, Common};
use crate::sites::definitions::Defined;

/// The collections all of it follows from.
pub(crate) const READ_FROM: [&str; 8] = [
    collection::USERS,
    collection::SECRETS,
    collection::INSTANCES,
    collection::SCHEMAS,
    collection::INSTANCE_API_SETTINGS,
    collection::SYSTEM_API_SETTINGS,
    collection::CUSTOM_APIS,
    collection::AUTH_PROVIDERS,
];

/// How many tables of a database a write counts one by one. One which reaches more counts for all of them.
const MOST_TABLES: usize = 200;

/// What was worked out.
#[derive(Debug, Default)]
pub(crate) struct Memory {
    /// By account.
    keeps: Derived<Keeps, ObjectId>,
    /// By the number of what is written.
    plans: Derived<Plan, u128>,
    texts: Texts,
}

impl Memory {
    pub(crate) fn forget(&self) {
        self.keeps.clear();
        self.plans.clear();
    }

    /// What a text somebody wrote does, as a statement or as many.
    pub(crate) fn read(&self, kind: Kind, text: &str) -> Arc<Known> {
        self.texts.read(kind, text)
    }

    /// What an account keeps, when that was worked out before.
    fn keeps(&self, am: &Common) -> Option<Arc<Keeps>> {
        self.keeps.get(&am.user_id()?)
    }

    /// What makes this old, as it was worked out with the same graph.
    fn plan(&self, number: u128, graph: Option<&Arc<Graph>>) -> Option<Arc<Plan>> {
        self.plans.get(&number).filter(|plan| match (&plan.graph, graph) {
            (Some(then), Some(now)) => Arc::ptr_eq(then, now),
            (None, None) => true,
            _ => false,
        })
    }
}

/// How many texts are known at most.
const MOST_TEXTS: usize = 1_000;
/// For how many texts it is noted that they came once.
const ONCE: usize = 1 << 10;

/// What texts of statements do, of the ones which are sent again and again : such a text is not read with each request. Nothing
/// makes that old : it is said by the text alone.
#[derive(Debug, Default)]
struct Texts {
    /// By their numbers.
    known: RwLock<crate::FastMap<u128, Arc<Known>>>,
    /// The numbers of texts which came once, each in the place it falls on. A text with its values in it comes never again : it
    /// is not kept.
    once: OnceLock<Box<[AtomicU64]>>,
}

/// What a statement does.
#[derive(Debug, Default)]
pub(crate) struct Known {
    pub(crate) does: Does,
    /// The number of that. (Statements which do the same have the same, whatever values are in their texts.)
    number: OnceLock<u128>,
}

impl Known {
    pub(crate) fn of(does: Does) -> Arc<Self> {
        Arc::new(Self { does, number: OnceLock::new() })
    }

    fn number(&self) -> u128 {
        *self.number.get_or_init(|| number_of(&self.does))
    }
}

impl Texts {
    fn read(&self, kind: Kind, text: &str) -> Arc<Known> {
        let number = number_of(&(kind.name(), text));
        if let Some(known) = self.known.read().get(&number) {
            return Arc::clone(known);
        }
        let read = Known::of(sql::read_any(kind, text));
        if self.came_before(number) {
            let mut known = self.known.write();
            if known.len() >= MOST_TEXTS {
                known.clear();
            }
            known.insert(number, Arc::clone(&read));
        }
        read
    }

    /// Whether a text came a moment ago. It is noted that it came now.
    fn came_before(&self, number: u128) -> bool {
        let once = self.once.get_or_init(|| (0..ONCE).map(|_| AtomicU64::default()).collect());
        #[expect(clippy::cast_possible_truncation, reason = "one half says where, the other one which")]
        let (place, short) = ((number >> 64) as usize % ONCE, number as u64);
        once[place].swap(short, Ordering::Relaxed) == short
    }
}

/// What a request did to the rows of its table, as far as it says so. (Of a table of MongoDB nothing depends on it.)
#[derive(Debug, Default, Clone)]
pub struct Rows {
    inserted: bool,
    updated: Option<BTreeSet<String>>,
    deleted: bool,
}

impl Rows {
    /// Rows came.
    pub fn insert(&mut self) {
        self.inserted = true;
    }

    /// These columns of rows were given values.
    pub fn update<'a>(&mut self, columns: impl Iterator<Item = &'a String>) {
        let updated = self.updated.get_or_insert_default();
        for column in columns {
            let column = column.to_lowercase();
            // (`orders.name` can be a column of the table, too.)
            updated.extend(column.rsplit_once('.').map(|(_, last)| last.to_owned()));
            updated.insert(column);
        }
    }

    /// Rows went.
    pub fn delete(&mut self) {
        self.deleted = true;
    }

    /// What was done : anything, when nothing was said.
    fn events(&self) -> Vec<Event> {
        let mut events = Vec::new();
        if self.inserted {
            events.push(Event::Insert);
        }
        if let Some(columns) = &self.updated {
            events.push(Event::Update(Columns::Some(columns.clone())));
        }
        if self.deleted {
            events.push(Event::Delete);
        }
        if events.is_empty() { any_event().to_vec() } else { events }
    }
}

/// Everything which can be done to rows.
pub(crate) fn any_event() -> [Event; 3] {
    [Event::Insert, Event::Update(Columns::All), Event::Delete]
}

/// What an account keeps which goes by the rows of tables. A table is named by the name of its instance and as
/// [`crate::links`] names it.
#[derive(Debug, Default)]
pub(crate) struct Keeps {
    /// The tables whose answers are kept by their settings, each with its database and its name as its settings name them.
    tables: BTreeMap<(String, Table), (String, String)>,
    /// The databases whose tables are, each with its name as its settings have it.
    databases: BTreeMap<(String, String), String>,
    /// The custom APIs which name a table (`resetCacheOnModificationOf`) : what the keys of their answers start with.
    lists: BTreeMap<(String, Table), Vec<String>>,
    /// The tables the users of tokens are read from ([`crate::db_tokens::table_key`]).
    tokens: BTreeSet<String>,
    /// Answers of system APIs are kept, which can be made of any table.
    of_system_apis: bool,
    /// Every database which is named.
    named: BTreeSet<String>,
}

impl Keeps {
    /// Whether answers are kept which a write can make old.
    fn answers(&self) -> bool {
        self.of_system_apis || !self.tables.is_empty() || !self.databases.is_empty() || !self.lists.is_empty()
    }

    /// Whether something is read from tables for tokens, and kept.
    fn sources(&self) -> bool {
        !self.tokens.is_empty()
    }

    fn anything(&self) -> bool {
        self.answers() || self.sources()
    }

    /// The database and the name the answers of a table are kept under, when its settings keep them.
    fn names_of(&self, instance: &str, table: &Table) -> Option<(&str, &str)> {
        if let Some((database, name)) = self.tables.get(&(instance.to_owned(), table.clone())) {
            return Some((database, name));
        }
        let database = self.databases.get(&(instance.to_owned(), table.0.clone()))?;
        Some((database, ""))
    }
}

/// What a write makes old.
#[derive(Debug, Default)]
pub(crate) struct Plan {
    /// What was known of the database when it was made.
    graph: Option<Arc<Graph>>,
    stale: Stale,
    /// Somebody keeps an answer of one of its tables by settings, or a custom API names one, or nobody knows what the write
    /// reaches : Redis is told whoever asks.
    is_told: bool,
    tokens: Vec<String>,
    /// Statements which were foreseen ([`foresee`]) : nobody can tell which tables they write.
    is_counted: bool,
    /// They make nothing old when they find no row to write.
    goes_by_rows: bool,
}

impl Plan {
    fn is_nothing(&self) -> bool {
        self.stale.is_empty() && !self.is_of_sources()
    }

    /// Whether something is read again for tokens.
    fn is_of_sources(&self) -> bool {
        !self.tokens.is_empty()
    }

    /// Whether it is the plan of statements which were foreseen also when they found rows to write, or none (`wrote`).
    fn is_of(&self, wrote: bool) -> bool {
        wrote || !self.goes_by_rows
    }
}

/// What statements make old which run next ([`foresee`]).
#[derive(Debug, Clone)]
pub(crate) enum Foreseen {
    /// This.
    Plan(Arc<Plan>),
    /// Nobody can tell which tables they write : their connection counts the rows ([`tell_of_counted`]).
    Counted(Arc<Graph>),
    /// Nobody knows yet how the tables hang together, or the statements change that : it is looked at once they ran.
    Later(Arc<Known>),
}

/// Whether anything is kept of the account of a request which goes by the rows of tables.
pub(crate) async fn keeps_anything(app: &App, am: &AmData) -> bool {
    keeps(app, &am.common).await.is_none_or(|keeps| keeps.anything())
}

/// Whether answers of the account of a request are kept, as far as this process knows.
pub(super) fn keeps_answers(app: &App, am: &AmData) -> bool {
    app.written.keeps(&am.common).is_some_and(|keeps| keeps.answers())
}

/// Whether nothing is kept of the account of a request which goes by the rows of tables, as far as this process knows.
pub(crate) fn keeps_nothing(app: &App, am: &AmData) -> bool {
    app.written.keeps(&am.common).is_some_and(|keeps| !keeps.anything())
}

/// What the account of a request keeps. `None` when nobody can say.
async fn keeps(app: &App, am: &Common) -> Option<Arc<Keeps>> {
    match app.written.keeps(am) {
        Some(keeps) => Some(keeps),
        None => keeps_anew(app, am).await,
    }
}

#[am_boxed::boxed]
async fn keeps_anew(app: &App, am: &Common) -> Option<Arc<Keeps>> {
    let user = am.user_id()?;
    let generation = app.written.keeps.generation();
    let account = account_of(app, am, user).await;
    let keeps = keeps_by_settings(app, &account, user).await?;
    app.written.keeps.put(user, Arc::clone(&keeps), generation);
    // Whoever writes first is to know what the write reaches : the databases are read now.
    if keeps.anything()
        && let Some(app) = app.me()
    {
        let keeps = Arc::clone(&keeps);
        tokio::spawn(async move { read_links(&app, &account, &keeps).await });
    }
    Some(keeps)
}

/// The account of a request as it is now. (The request can know the one of before a change.)
async fn account_of(app: &App, am: &Common, user: ObjectId) -> Arc<Document> {
    let now = app.find_one(collection::USERS, doc! { "_id": user }).await.ok().flatten();
    now.unwrap_or_else(|| Arc::clone(&am.user))
}

/// What the settings of an account keep, for whoever touches no row : a save of a definition. No database is reached for it, so
/// nothing is noted.
async fn keeps_by_settings(app: &App, account: &Arc<Document>, user: ObjectId) -> Option<Arc<Keeps>> {
    if let Some(keeps) = app.written.keeps.get(&user) {
        return Some(keeps);
    }
    match keeps_of(app, account, user).await {
        Ok(keeps) => Some(Arc::new(keeps)),
        Err(thrown) => {
            tracing::error!(?thrown, "it is not known what an account keeps");
            None
        }
    }
}

/// Reads how the tables hang together of the databases something is kept of.
async fn read_links(app: &App, account: &Arc<Document>, keeps: &Keeps) {
    let of_tables = keeps.tables.keys().chain(keeps.lists.keys()).map(|(instance, table)| (instance, &table.0));
    let of_databases = keeps.databases.keys().map(|(instance, database)| (instance, database));
    let databases: BTreeSet<(&String, &String)> = of_tables.chain(of_databases).collect();
    let user = account.get_object_id("_id").ok();
    for (instance, database) in databases {
        let found = app.find_one(collection::INSTANCES, doc! { "name": instance, "user": user }).await;
        let Ok(Some(instance)) = found else { continue };
        if let Ok((am, _)) = crate::sites::instances::reach(app, account, instance, database, "").await {
            // (While nothing was kept nobody told of the changes of its tables.)
            app.links.renew(app, &am, database, &keeps.named);
        }
    }
}

/// The database of an account as its server knows it : a connection string can name the one every request works on.
pub(crate) async fn real_database(app: &App, account: &Arc<Document>, instance: &str, database: &str) -> String {
    let user = account.get_object_id("_id").ok();
    let found = app.find_one(collection::INSTANCES, doc! { "name": instance, "user": user }).await;
    let Ok(Some(found)) = found else { return database.to_owned() };
    if found.get_str("type").ok().and_then(Kind::of) != Some(Kind::PostgreSql) {
        return database.to_owned();
    }
    match crate::instance::context::of_account(app, Arc::clone(account)).await {
        Ok(common) => app.links.database_of(app, &common, &found, database),
        Err(_) => database.to_owned(),
    }
}

async fn keeps_of(app: &App, account: &Arc<Document>, user: ObjectId) -> Outcome<Keeps> {
    let mut keeps = Keeps::default();
    let settings = app.find(collection::INSTANCE_API_SETTINGS, doc! { "enableCaching": true, "user": user }).await?;
    for setting in settings.iter() {
        let instance = setting.get_str("instanceName").unwrap_or_default().to_owned();
        let asked = setting.get_str("databaseName").unwrap_or_default();
        let database = real_database(app, account, &instance, asked).await.to_lowercase();
        keeps.named.insert(database.clone());
        let name = setting.get_str("collectionName").unwrap_or_default();
        if name == text::DATABASE_SETTINGS {
            keeps.databases.insert((instance, database), asked.to_owned());
        } else {
            keeps.tables.insert((instance, (database, one_name(name))), (asked.to_owned(), name.to_owned()));
        }
    }
    let custom_apis = app.find(collection::CUSTOM_APIS, doc! { "active": true, "user": user }).await?;
    for custom_api in custom_apis.iter().filter(|api| api.get("enableCaching").is_some_and(is_truthy)) {
        let Ok(resets) = custom_api.get_array("resetCacheOnModificationOf") else { continue };
        let Ok(id) = custom_api.get_object_id("_id") else { continue };
        let answers = format!("AM:temp:user:{}:custom-api:{}", user.to_hex(), id.to_hex());
        for entry in resets.iter().filter_map(Bson::as_str) {
            let Some((instance, asked, name)) = super::after::table_named_by(entry) else { continue };
            let database = real_database(app, account, &instance, &asked).await.to_lowercase();
            keeps.named.insert(database.clone());
            let named = keeps.lists.entry((instance, (database, one_name(&name)))).or_default();
            if !named.contains(&answers) {
                named.push(answers.clone());
            }
        }
    }
    let system_apis = app.find(collection::SYSTEM_API_SETTINGS, doc! { "enableCaching": true, "user": user }).await?;
    let is_kept = |settings: &Arc<Document>| {
        let api = settings.get_str("apiId").ok().and_then(crate::system::SystemApi::of_id);
        api.is_some_and(crate::system::SystemApi::can_be_kept)
    };
    keeps.of_system_apis = system_apis.iter().any(is_kept);
    keeps.tokens = super::after::tables_of_tokens(app, user).await?;
    Ok(keeps)
}

/// What is written.
struct What {
    table: Arc<TableOf>,
    events: Vec<Event>,
    /// It is the table of the request, written by one of its APIs.
    is_own: bool,
}

/// A request which writes begins : what is needed to know whom to tell once it wrote is read meanwhile. Nothing is waited for.
pub(crate) fn begins(app: &App, am: &AmData) {
    if let Some(keeps) = app.written.keeps(&am.common) {
        if !keeps.answers() {
            return;
        }
        let table = app.links.own_table(app, am);
        app.links.of(app, am, &table.database, &keeps.named, true);
        read_names(app, am);
    } else if let Some(app) = app.me().filter(|_| am.common.user_id().is_some()) {
        let (account, api) = (Arc::clone(&am.common.user), am.common.api.clone());
        tokio::spawn(async move {
            if let Ok(mut common) = super::context::of_account(&app, account).await {
                common.api = api;
                keeps_of_account(&app, &common).await;
            }
        });
    }
}

/// What this process knows of the tables somebody asks for is read again, when that gets old : through the instance of a
/// request, and through the others which are on its server. Nothing is waited for.
pub(super) fn read_names(app: &App, am: &AmData) {
    let together = app.links.known_together(app, am);
    let own = together.is_none().then(|| app.links.place(app, am));
    let places = together.iter().flat_map(|together| together.iter()).map(|(_, place)| place).chain(&own);
    let due: Vec<Place> = places.filter(|place| app.answers.is_due(place)).cloned().collect();
    if !due.is_empty()
        && let Some(app) = app.me()
    {
        tokio::spawn(async move { app.answers.read_names_of(&due).await });
    }
}

/// The databases of its server a write is followed into besides its own : the ones something is kept of by settings, and the
/// ones whose tables somebody asks for, through whatever instance of the server. A view of any of them can show what is
/// written. `None` when nobody can say which these are : Redis does not answer.
///
/// (A connection which reaches one database of its server is followed in that one.)
async fn databases_around<'a>(app: &App, am: &AmData, keeps: &'a Keeps) -> Option<Cow<'a, BTreeSet<String>>> {
    if is_one_database(am) || !keeps.answers() {
        return Some(Cow::Borrowed(&keeps.named));
    }
    let known = app
        .links
        .known_together(app, am)
        .and_then(|together| app.answers.databases_asked_for(together.iter().map(|(_, place)| place), &keeps.named));
    let asked = match known {
        Some(asked) => Some(asked),
        None => databases_asked_for(app, am, keeps).await,
    };
    match asked {
        Some(asked) if asked.is_empty() => Some(Cow::Borrowed(&keeps.named)),
        Some(mut all) => {
            all.extend(keeps.named.iter().cloned());
            Some(Cow::Owned(all))
        }
        // (Where no answer can be kept at all, none can be old.)
        None => app.answers.unavailable().map(|_| Cow::Borrowed(&keeps.named)),
    }
}

/// The databases whose tables somebody asks for, for [`databases_around`], when this process has to ask for that.
#[am_boxed::boxed]
async fn databases_asked_for(app: &App, am: &AmData, keeps: &Keeps) -> Option<BTreeSet<String>> {
    let together = app.links.together(app, am).await;
    let places: Vec<&Place> = together.iter().map(|(_, place)| place).collect();
    app.answers.databases_asked_for_by_now(&places, &keeps.named).await
}

/// What an account keeps is worked out, for whoever asks next.
pub(crate) async fn keeps_of_account(app: &App, common: &Common) {
    keeps(app, common).await;
}

/// A table is read whose answers are kept, and none was : what a write of it reaches is to be known by the first one.
pub(crate) async fn meets(app: &App, am: &AmData) {
    let Some(keeps) = keeps(app, &am.common).await else { return };
    let table = app.links.own_table(app, am);
    app.links.of(app, am, &table.database, &keeps.named, false);
    app.links.meet(app, am, &table);
}

/// Whether what a request writes now is in a transaction somebody opened with a statement of their own (`BEGIN`) : nobody else
/// sees it before that one is committed, which tells it then ([`sql::Does::ends_earlier`]). Until then nothing is asked for it :
/// the database would answer once that transaction gives back what it holds, which waits for this.
pub(super) async fn is_told_later(app: &App, am: &AmData, database: &str) -> bool {
    crate::engine::anybody_in_a_transaction() && am.engine.is_in_a_transaction(app, am, database).await
}

/// The table of a request was written : what was kept and can be old now goes, before anything else is done.
pub(crate) async fn tell(app: &App, am: &mut AmData) {
    am.common.is_told = true;
    let (database, table) = (am.common.base_param("dbUser"), am.common.base_param("collection"));
    if is_told_later(app, am, database).await {
        return;
    }
    let table = Some(table).filter(|name| !name.is_empty()).unwrap_or(&am.common.api.collection_name);
    let table = app.links.table(app, am, database, table);
    tell_of(app, am, What { table, events: am.common.rows.events(), is_own: true }).await;
}

/// A write of the table of a request changed no row : what is kept is still true. (A trigger can have run for the statement :
/// then it is told as any other write.)
pub(crate) async fn tell_of_none(app: &App, am: &mut AmData) {
    if !am.common.wrote || am.common.is_told {
        return;
    }
    if is_told_later(app, am, am.common.base_param("dbUser")).await {
        am.common.is_told = true;
        return;
    }
    let runs_triggers = match keeps(app, &am.common).await {
        _ if am.is_documents() => false,
        Some(keeps) if !keeps.anything() => false,
        Some(keeps) => {
            let table = app.links.own_table(app, am);
            let graph = app.links.known(app, am, &table.database, &keeps.named).await;
            graph.is_none_or(|graph| graph.has_triggers(&table.table))
        }
        None => true,
    };
    if runs_triggers {
        tell(app, am).await;
    }
    am.common.is_told = true;
}

/// A stage of a pipeline wrote a collection (`$out`, `$merge`).
pub(crate) async fn tell_of_collection(app: &App, am: &AmData, database: &str, collection: &str) {
    let table = app.links.table(app, am, database, collection);
    tell_of(app, am, What { table, events: any_event().to_vec(), is_own: false }).await;
}

async fn tell_of(app: &App, am: &AmData, what: What) {
    if let Some(keeps) = app.written.keeps(&am.common) {
        if !keeps.anything() {
            return;
        }
        // (The same table is written again and again : what that makes old is worked out once.)
        if let Some(around) = databases_around(app, am, &keeps).await
            && let Some(graph) = app.links.of(app, am, &what.table.database, &around, true)
            && let Some(plan) = app.written.plan(what.number(am, Some(&graph)).0, Some(&graph))
        {
            return carry_out(app, am, &keeps, &plan).await;
        }
    }
    tell_of_new(app, am, &what).await;
}

/// [`tell_of`] for the first write of its kind.
#[am_boxed::boxed]
async fn tell_of_new(app: &App, am: &AmData, what: &What) {
    let generation = app.written.plans.generation();
    let Some(keeps) = keeps(app, &am.common).await else {
        // (Nobody can say what is kept : what is known for sure is told.)
        let mut stale = Stale::default();
        stale.group(&what.table.key);
        stale.table(&what.table.place, &what.table.database, &what.table.table.1);
        app.answers.tell(&stale, Change::Written(cache::for_answers(&am.common).as_deref())).await;
        return;
    };
    if !keeps.anything() {
        return;
    }
    let plan = plan(app, am, &keeps, what, generation).await;
    carry_out(app, am, &keeps, &plan).await;
}

/// Statements somebody wrote ran, in one of `homes` ([`links::Links::homes`]) : what they make old goes.
pub(crate) async fn tell_of_statements(app: &App, am: &AmData, homes: &[String], known: &Known) {
    let does = &known.does;
    if !does.is_unknown && !does.ends_earlier {
        if does.is_plain() && !app.links.calls_somebody(app, am, homes, does) {
            return;
        }
        if let Some(keeps) = app.written.keeps(&am.common) {
            if !keeps.anything() {
                return;
            }
            // (The same statements are sent again and again, with other values : what they make old is worked out once.)
            if let Some(around) = databases_around(app, am, &keeps).await
                && let Some(graph) = app.links.now(app, am, homes, &around)
                && let Some(plan) = app.written.plan(number_of_statements(app, am, homes, known), Some(&graph))
            {
                return carry_out(app, am, &keeps, &plan).await;
            }
        }
    }
    tell_of_new_statements(app, am, homes, known).await;
}

/// What the plan of statements is found by, which run in one of `homes`.
fn number_of_statements(app: &App, am: &AmData, homes: &[String], known: &Known) -> u128 {
    let instance = app.links.instance(app, am);
    number_of(&("statements", instance.number, homes, known.number()))
}

/// [`tell_of_statements`] for the first ones which do this.
#[am_boxed::boxed]
async fn tell_of_new_statements(app: &App, am: &AmData, homes: &[String], known: &Known) {
    let does = &known.does;
    let is_one = is_one_database(am);
    let home = homes.first().map(String::as_str).filter(|_| is_one);
    if does.is_unknown {
        return links::changed(app, am, None).await;
    }
    if does.ends_earlier {
        // What was written and made before it is seen by everybody from now on.
        return links::changed(app, am, home).await;
    }
    let generation = app.written.plans.generation();
    let Some(keeps) = keeps(app, &am.common).await else { return tell_everything(app, am, home).await };
    if !keeps.anything() {
        return;
    }
    let (reached, graph) = match databases_around(app, am, &keeps).await {
        Some(around) => app.links.followed(app, am, homes, does, Some(&around)).await.unzip(),
        None => (None, None),
    };
    let changes_links = does.changes_tables || reached.as_ref().is_some_and(|reached| reached.defines);
    if changes_links {
        // (Such a statement can be about the whole server : `DROP DATABASE two`.)
        return links::changed(app, am, home.filter(|_| !does.changes_databases)).await;
    }
    match &reached {
        Some(reached) if reached.is_anywhere() => tell_everything(app, am, home).await,
        Some(reached) => {
            let plan = Arc::new(if reached.is_nothing() {
                Plan { graph, ..Plan::default() }
            } else {
                made_old(app, am, &keeps, graph, "", Some(reached)).await
            });
            if reached.changed.is_empty() && !does.changes_indexes {
                app.written.plans.put(number_of_statements(app, am, homes, known), Arc::clone(&plan), generation);
            }
            carry_out(app, am, &keeps, &plan).await;
            if !reached.changed.is_empty() {
                links::tables_changed(app, am, &reached.changed).await;
            }
        }
        None => {
            tell_everything(app, am, home).await;
            if does.defines() {
                links::changed(app, am, home).await;
            }
        }
    }
    if does.changes_indexes {
        links::indexes_changed(app, am, homes.first().map_or("", String::as_str)).await;
    }
}

/// Statements run next in one transaction, in the database of a request, whoever wrote them : what they make old once they are
/// done ([`tell_of_foreseen`]). `None` : nothing which is kept.
///
/// The same statements are sent again and again, with other values : what they do is worked out once.
#[am_boxed::boxed]
pub(crate) async fn foresee(app: &App, am: &AmData, texts: &[&str]) -> Option<Foreseen> {
    let kind = Kind::of(am.engine.name())?;
    let read = || Known::of(sql::read_any(kind, &texts.join(";\n")));
    let generation = app.written.plans.generation();
    let Some(keeps) = keeps(app, &am.common).await else { return Some(Foreseen::Later(read())) };
    let can_keep = keeps.answers() && app.answers.unavailable().is_none();
    if !can_keep && !keeps.sources() {
        return None;
    }
    read_names(app, am);
    let database = app.links.database(app, am, am.common.base_param("dbUser"));
    let Some(graph) = app.links.of(app, am, &database, &keeps.named, true) else {
        return Some(Foreseen::Later(read()));
    };
    let instance = app.links.instance(app, am);
    let number = number_of(&("foreseen", instance.number, &database, texts));
    let plan = if let Some(plan) = app.written.plan(number, Some(&graph)) {
        plan
    } else {
        let known = read();
        let does = &known.does;
        let homes = std::slice::from_ref(&database);
        let reached = app.links.followed(app, am, homes, does, None).await.map(|(reached, _)| reached);
        let is_later = does.is_unknown || does.defines() || does.changes_indexes;
        let stays = |reached: &Reached| !reached.defines && reached.changed.is_empty();
        let Some(reached) = reached.filter(stays).filter(|_| !is_later) else { return Some(Foreseen::Later(known)) };
        let mut plan = if reached.is_untold() {
            Plan { graph: Some(Arc::clone(&graph)), is_counted: true, ..Plan::default() }
        } else {
            made_old(app, am, &keeps, Some(Arc::clone(&graph)), &database, Some(&reached)).await
        };
        plan.goes_by_rows = graph.goes_by_rows(does, &database);
        let plan = Arc::new(plan);
        app.written.plans.put(number, Arc::clone(&plan), generation);
        plan
    };
    match plan {
        plan if plan.is_counted => Some(Foreseen::Counted(graph)),
        plan if plan.is_nothing() => None,
        plan => Some(Foreseen::Plan(plan)),
    }
}

/// What [`foresee`] goes by is another once this is.
pub(crate) fn seen(app: &App) -> (u64, u64) {
    (app.written.plans.generation(), app.links.version())
}

/// The database of a request is asked how its tables hang together, when something is kept its tables can make old : whoever
/// writes first is to know. What is known already is read again, and when it is another now, what was kept goes.
pub(crate) async fn prepare(app: &App, am: &AmData) {
    let Some(keeps) = keeps(app, &am.common).await.filter(|keeps| keeps.anything()) else { return };
    let database = app.links.database(app, am, am.common.base_param("dbUser"));
    app.links.renew(app, am, &database, &keeps.named);
}

/// Whether statements which were foreseen made something old ([`tell_of_foreseen`]), as far as this process can say without asking
/// anybody. (When it can not, they did.) The account keeps what it kept when they were foreseen.
pub(crate) fn can_be_old_by(app: &App, foreseen: &Foreseen, wrote: bool) -> bool {
    match foreseen {
        Foreseen::Plan(plan) => plan.is_of(wrote) && (plan.is_of_sources() || is_asked_for(app, plan)),
        Foreseen::Counted(_) | Foreseen::Later(_) => true,
    }
}

/// Statements which were foreseen are done : what they made old goes. `wrote` : they changed rows, as far as somebody can say.
pub(crate) async fn tell_of_foreseen(app: &App, am: &AmData, foreseen: &Foreseen, wrote: bool) {
    let database = || app.links.database(app, am, am.common.base_param("dbUser"));
    match foreseen {
        Foreseen::Plan(plan) if !plan.is_of(wrote) => {}
        Foreseen::Plan(plan) => match keeps(app, &am.common).await {
            Some(keeps) => carry_out(app, am, &keeps, plan).await,
            None => tell_everything(app, am, Some(&database())).await,
        },
        Foreseen::Counted(_) => tell_everything(app, am, Some(&database())).await,
        Foreseen::Later(known) => {
            tell_of_statements(app, am, std::slice::from_ref(&database()), known).await;
        }
    }
}

/// What statements did as their connection counted it, each table with its schema and its name.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Counted {
    /// Rows of these tables were written.
    pub(crate) written: BTreeSet<(String, String)>,
    /// These were made, or changed.
    pub(crate) made: BTreeSet<(String, String)>,
}

/// Statements are done whose rows their connection counted : what is old by that goes.
pub(crate) async fn tell_of_counted(app: &App, am: &AmData, graph: &Graph, counted: &Counted) {
    let database = app.links.database(app, am, am.common.base_param("dbUser"));
    let named = |(schema, name): &(String, String)| links::table(&database, schema, name);
    if counted.made.iter().any(|table| !graph.has(&named(table))) {
        return links::changed(app, am, Some(&database)).await;
    }
    let tables: BTreeSet<Table> = counted.written.union(&counted.made).map(named).collect();
    if tables.is_empty() {
        return;
    }
    let Some(keeps) = keeps(app, &am.common).await else { return tell_everything(app, am, Some(&database)).await };
    let plan = made_old(app, am, &keeps, None, &database, Some(&graph.counted(&tables))).await;
    carry_out(app, am, &keeps, &plan).await;
}

/// Every kept answer of the server of a request is old, or the ones of a database of it.
pub(crate) async fn tell_everything(app: &App, am: &AmData, database: Option<&str>) {
    match keeps(app, &am.common).await {
        Some(keeps) if !keeps.anything() => {}
        Some(keeps) => {
            let around = Around::of(app, am, &keeps).await;
            let mut plan = Plan::default();
            around.each(|names, instance, place| names.any(&mut plan, instance, place, database));
            carry_out(app, am, &keeps, &plan).await;
        }
        None => {
            let mut stale = Stale::default();
            for (_, place) in app.links.together(app, am).await.iter() {
                match database {
                    Some(database) => stale.database(place, database),
                    None => stale.instance(place),
                }
            }
            app.answers.tell(&stale, Change::Written(None)).await;
        }
    }
}

/// What was kept of an account goes with what it changed of its definitions ([`crate::sites::definitions`]) : the answers of
/// the tables, the ones which hold rows of these, the ones of the custom APIs which name one, and the ones of these APIs.
pub(crate) async fn made_with(app: &App, am: &Common, changed: &Defined) -> Stale {
    let mut plan = Plan::default();
    let Some(user) = am.user_id() else { return plan.stale };
    let account = user.to_hex();
    for (kind, ids) in [("custom-api", &changed.custom_apis), ("system-api", &changed.system_apis)] {
        for id in ids {
            plan.stale.group(&format!("AM:temp:user:{account}:{kind}:{id}"));
        }
    }
    let place = |instance: &str| Place::new(&account, instance);
    let now = account_of(app, am, user).await;
    let Some(keeps) = keeps_by_settings(app, &now, user).await else {
        changed.tables.iter().for_each(|[instance, ..]| plan.stale.instance(&place(instance)));
        return plan.stale;
    };
    if changed.everything {
        for ((instance, _), (database, table)) in &keeps.tables {
            plan.stale.instance(&place(instance));
            plan.stale.answers_of(&place(instance), database, table);
        }
        keeps.databases.keys().for_each(|(instance, _)| plan.stale.instance(&place(instance)));
    }
    // (Told also when nothing is kept of a table by now : its settings can have said so a moment ago.)
    for [instance, database, table] in &changed.tables {
        let found = app.find_one(collection::INSTANCES, doc! { "name": instance, "user": user }).await.ok().flatten();
        let default_schema =
            found.and_then(|instance| app.engines.kind_of(&instance)).and_then(|kind| kind.default_schema);
        let names = Names { keeps: &keeps, account: account.clone(), default_schema };
        if database.is_empty() {
            names.any(&mut plan, instance, &place(instance), None);
            continue;
        }
        let real = real_database(app, &now, instance, database).await.to_lowercase();
        if table.is_empty() {
            names.any(&mut plan, instance, &place(instance), Some(&real));
        } else {
            plan.stale.answers_of(&place(instance), database, table);
            if let Some(schema) = default_schema.filter(|_| !table.contains('.')) {
                plan.stale.answers_of(&place(instance), database, &format!("{schema}.{table}"));
            }
            names.one(&mut plan, instance, &place(instance), &(real, one_name(table)));
        }
    }
    plan.stale
}

/// Tables and views were made, changed or removed a moment ago : what was kept of them since, and of what shows them now, goes.
pub(crate) async fn tell_of_changed(app: &App, am: &AmData, tables: &BTreeSet<Table>) {
    let Some(keeps) = keeps(app, &am.common).await.filter(|keeps| keeps.anything()) else { return };
    let Some(around) = databases_around(app, am, &keeps).await else { return tell_everything(app, am, None).await };
    let databases: BTreeSet<String> = tables.iter().map(|(database, _)| database.clone()).collect();
    let mut reached = Reached::of_tables(tables.clone());
    for database in &databases {
        match app.links.known(app, am, database, &around).await {
            Some(graph) => reached.extend(&graph.shown_with(tables)),
            None => {
                return tell_everything(app, am, is_one_database(am).then_some(database.as_str())).await;
            }
        }
    }
    let plan = made_old(app, am, &keeps, None, "", Some(&reached)).await;
    carry_out(app, am, &keeps, &plan).await;
}

/// What the tables of a database are made of changed (an index) : what was kept of that goes.
pub(crate) async fn tell_of_made(app: &App, am: &AmData, database: &str) {
    let Some(keeps) = keeps(app, &am.common).await else { return tell_everything(app, am, Some(database)).await };
    let mut plan = Plan::default();
    if keeps.answers() {
        Around::of(app, am, &keeps).await.each(|_, _, place| plan.stale.made(place, database));
    }
    carry_out(app, am, &keeps, &plan).await;
}

/// Tells what is old.
async fn carry_out(app: &App, am: &AmData, keeps: &Keeps, plan: &Plan) {
    if is_said(app, keeps, plan) {
        say(app, am, keeps, plan).await;
    }
}

/// Whether anybody has to know what a write makes old : what is read for tokens and the like goes by it, or somebody can have an
/// answer which is old now, as far as this process knows.
fn is_said(app: &App, keeps: &Keeps, plan: &Plan) -> bool {
    plan.is_of_sources() || (keeps.answers() && !plan.stale.is_empty() && is_asked_for(app, plan))
}

/// Whether somebody can have an answer a write makes old, as far as this process knows.
fn is_asked_for(app: &App, plan: &Plan) -> bool {
    plan.is_told || !app.answers.nobody_asks(&plan.stale)
}

#[am_boxed::boxed]
async fn say(app: &App, am: &AmData, keeps: &Keeps, plan: &Plan) {
    if keeps.answers() && !plan.stale.is_empty() && (plan.is_told || !app.answers.nobody_asks_by_now(&plan.stale).await)
    {
        let made_for = cache::for_answers(&am.common);
        app.answers.tell(&plan.stale, Change::Written(made_for.as_deref())).await;
    }
    super::after::sources_written(app, &plan.tokens).await;
}

/// Whether the connections of an instance reach one database of its server.
fn is_one_database(am: &AmData) -> bool {
    matches!(Kind::of(am.engine.name()), Some(Kind::PostgreSql | Kind::MongoDb))
}

impl What {
    /// What its plan is found by, and what is done to the rows, as far as something goes by it.
    fn number(&self, am: &AmData, graph: Option<&Arc<Graph>>) -> (u128, Vec<Event>) {
        let events = graph.map(|graph| graph.told_apart(&self.table.table, &self.events)).unwrap_or_default();
        let api = self.is_own.then_some((am.kind.kind, am.kind.schema));
        (number_of(&("table", self.table.number, api, &events)), events)
    }
}

/// What a write makes old, as it was worked out for an earlier one. `generation` : of the plans, before it was asked what is
/// kept. (A plan which is made with what was kept before is not taken for the next write.)
async fn plan(app: &App, am: &AmData, keeps: &Keeps, what: &What, generation: u64) -> Arc<Plan> {
    let TableOf { database, table, .. } = &*what.table;
    let graph = match databases_around(app, am, keeps).await {
        Some(around) => app.links.known(app, am, database, &around).await,
        None => None,
    };
    let (number, events) = what.number(am, graph.as_ref());
    if let Some(plan) = app.written.plan(number, graph.as_ref()) {
        return plan;
    }
    let reached = graph.as_ref().map(|graph| graph.follow(table, &events));
    let mut plan = made_old(app, am, keeps, graph, database, reached.as_deref()).await;
    if what.is_own {
        match super::after::referring_tables(app, am).await {
            Ok(tables) => {
                plan.is_told |= !tables.is_empty();
                for start in tables {
                    plan.stale.group(&start);
                }
            }
            Err(thrown) => tracing::error!(?thrown, "the tables which refer to a written one are not known"),
        }
    }
    let plan = Arc::new(plan);
    app.written.plans.put(number, Arc::clone(&plan), generation);
    plan
}

/// What goes with what a write reached : `None` when nobody knows what it did.
async fn made_old(
    app: &App,
    am: &AmData,
    keeps: &Keeps,
    graph: Option<Arc<Graph>>,
    database: &str,
    reached: Option<&Reached>,
) -> Plan {
    let mut plan = Plan { graph, ..Plan::default() };
    let around = Around::of(app, am, keeps).await;
    let Some(reached) = reached else {
        // Whatever is there can be written.
        let database = is_one_database(am).then_some(database);
        around.each(|names, instance, place| names.any(&mut plan, instance, place, database));
        return plan;
    };
    around.each(|names, instance, place| {
        for of in reached.tables.iter().map(|(of, _)| of).collect::<BTreeSet<_>>() {
            let tables = || reached.tables.range((of.clone(), String::new())..).take_while(|table| table.0 == *of);
            if tables().count() > MOST_TABLES {
                names.any(&mut plan, instance, place, Some(of));
                continue;
            }
            plan.stale.any_table(place, of);
            tables().for_each(|table| names.one(&mut plan, instance, place, table));
        }
        for (of, start) in &reached.starting {
            plan.stale.tables_starting(place, of, start);
            plan.stale.any_table(place, of);
            for table in names.known(instance).filter(|(database, name)| database == of && name.starts_with(start)) {
                names.one(&mut plan, instance, place, &table);
            }
        }
        for of in &reached.databases {
            names.any(&mut plan, instance, place, Some(of));
        }
        for (of, _) in &reached.changed {
            plan.stale.made(place, of);
        }
    });
    plan
}

/// The instances whose tables a request can change.
struct Around<'a> {
    names: Names<'a>,
    together: Together,
}

impl<'a> Around<'a> {
    async fn of(app: &App, am: &AmData, keeps: &'a Keeps) -> Self {
        let together = app.links.together(app, am).await;
        let account = am.common.user_id().map(|id| id.to_hex()).unwrap_or_default();
        let default_schema = app.engines.kind_of(&am.instance).and_then(|kind| kind.default_schema);
        let names = Names { keeps, account, default_schema };
        Self { names, together }
    }

    fn each(&self, mut what: impl FnMut(&Names<'_>, &str, &Place)) {
        for (instance, place) in &*self.together {
            what(&self.names, instance, place);
        }
    }
}

/// What is kept of the tables of an account, by their names.
struct Names<'a> {
    keeps: &'a Keeps,
    account: String,
    default_schema: Option<&'static str>,
}

impl Names<'_> {
    /// A table can hold other rows now.
    fn one(&self, plan: &mut Plan, instance: &str, place: &Place, table: &Table) {
        let named = (instance.to_owned(), table.clone());
        if let Some((database, name)) = self.keeps.names_of(instance, table) {
            plan.is_told = true;
            // (The answers of a table are kept under the name it is asked by.)
            let name = if name.is_empty() { &table.1 } else { name };
            match self.default_schema.filter(|_| !name.contains('.')) {
                Some(schema) => plan.stale.answers_of(place, database, &format!("{schema}.{name}")),
                None => plan.stale.answers_of(place, database, name),
            }
        }
        plan.stale.table(place, &table.0, &table.1);
        for answers in self.keeps.lists.get(&named).into_iter().flatten() {
            plan.is_told = true;
            plan.stale.group(answers);
        }
        if let Some(key) = crate::db_tokens::table_key(&self.account, instance, &table.1)
            && self.keeps.tokens.contains(&key)
            && !plan.tokens.contains(&key)
        {
            plan.tokens.push(key);
        }
    }

    /// Any table of a database can hold other rows now, or any one of the instance.
    fn any(&self, plan: &mut Plan, instance: &str, place: &Place, database: Option<&str>) {
        plan.is_told = true;
        match database {
            // (An answer made of what nobody can tell falls under a counter of the server, too.)
            Some(database) => {
                plan.stale.database(place, database);
                plan.stale.any_table(place, database);
                plan.stale.made(place, database);
            }
            None => plan.stale.instance(place),
        }
        let is_there = |(of, _): &Table| database.is_none_or(|database| database.eq_ignore_ascii_case(of));
        for ((_, table), answers) in self.keeps.lists.iter().filter(|((of, _), _)| of == instance) {
            if is_there(table) {
                for start in answers {
                    plan.stale.group(start);
                }
            }
        }
        // (These name no database.)
        let start = format!("{}|{}|", self.account, instance.to_lowercase());
        plan.tokens.extend(self.keeps.tokens.iter().filter(|key| key.starts_with(&start)).cloned());
    }

    /// The tables of an instance something is kept of.
    fn known(&self, instance: &str) -> impl Iterator<Item = Table> {
        let of_instance = move |(of, _): &&(String, Table)| of == instance;
        self.keeps.tables.keys().chain(self.keeps.lists.keys()).filter(of_instance).map(|(_, table)| table.clone())
    }
}

#[cfg(test)]
#[path = "written_tests.rs"]
mod tests;
