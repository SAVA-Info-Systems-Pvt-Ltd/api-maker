//! The MongoDB servers of the instances.
//!
//! A client is made once per connection string and shared by every request : it holds a pool of connections of
//! its own.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use am_value::js::value::is_truthy;
use bson::{Bson, Document, doc};
use futures_util::TryStreamExt as _;
use mongodb::options::ClientOptions;
use mongodb::{Client, Collection};
use parking_lot::RwLock;

use futures_util::future::BoxFuture;

use super::catalog::{self, Catalog};
use super::indexes::{Column, Index, Wanted};
use super::script;
use super::{DocumentDriver, Engine, Family, Kind, Store, connection_string};
use crate::app::App;
use crate::error::{Exception, Outcome, Thrown};
use crate::request::AmData;
use crate::response::Rendered;
use crate::rows::{self, Bunch, Bunches};

/// The documents the server sends per answer of a query which is read as it arrives : one bunch.
#[expect(clippy::cast_possible_truncation, reason = "a bunch is a thousand rows")]
const BATCH: u32 = rows::BUNCH as u32;

/// How many documents of a collection are read to see what its documents hold.
const SAMPLE: i64 = 100;

/// What is known of MongoDB without its driver.
pub const KIND: Kind = Kind {
    name: "MONGO_DB",
    family: Family::Documents,
    default_schema: None,
    longest_index_name: 100,
    tells_table_changes: false,
};

/// MongoDB.
#[derive(Debug, Default)]
pub struct MongoDb {
    clients: Clients,
}

impl Engine for MongoDb {
    fn name(&self) -> &'static str {
        KIND.name
    }

    fn store(&self) -> Store<'_> {
        Store::Documents(self)
    }

    fn catalog(&self) -> &dyn Catalog {
        self
    }

    fn run_plain<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
        query: &'a Bson,
    ) -> BoxFuture<'a, Outcome<Bson>> {
        Box::pin(async move {
            // A command, as the server takes it : its answer is the answer. A text is an object of its letters
            // for the driver of Node.js, and anything else an object of nothing : the server knows no such
            // command, and says which name it met first.
            let command = match query {
                Bson::Document(command) => command.clone(),
                Bson::String(text) if !text.is_empty() => text
                    .encode_utf16()
                    .enumerate()
                    .map(|(place, unit)| (place.to_string(), Bson::String(String::from_utf16_lossy(&[unit]))))
                    .collect(),
                _ => {
                    let mut unknown = Exception::new("no such command: 'lsid'");
                    unknown.fields.insert("code", 59);
                    unknown.fields.insert("errmsg", "no such command: 'lsid'");
                    return Err(Thrown::from(unknown));
                }
            };
            let client = self.clients.get(&connection_string(app, am).await?).await?;
            // Without a name : the database the connection string names, as the driver of Node.js picks it.
            let of = match database {
                "" => client.default_database().unwrap_or_else(|| client.database("test")),
                named => client.database(named),
            };
            let answer = of.run_command(command).await.map_err(exception)?;
            Ok(Bson::Document(answer))
        })
    }

    fn writes(&self, query: &Bson) -> bool {
        // The first key of a command is its name.
        const READS: [&str; 12] = [
            "find",
            "count",
            "distinct",
            "listCollections",
            "listIndexes",
            "collStats",
            "dbStats",
            "ping",
            "buildInfo",
            "hello",
            "isMaster",
            "explain",
        ];
        let name = query.as_document().and_then(|command| command.keys().next());
        !name.is_some_and(|name| READS.contains(&name.as_str()))
    }

    fn try_connection<'a>(&'a self, app: &'a App, am: &'a AmData) -> BoxFuture<'a, Outcome<()>> {
        Box::pin(async move {
            let text = connection_string(app, am).await?;
            let mut options =
                ClientOptions::parse(encode_password(&text)).await.map_err(|error| connect_exception(&error))?;
            if options.server_selection_timeout.is_none() {
                options.server_selection_timeout = Some(Duration::from_secs(30));
            }
            let client = Client::with_options(options).map_err(|error| connect_exception(&error))?;
            // `connect` of the driver of Node.js : a server is chosen, and the user is authenticated with it.
            let pinged = client.database("admin").run_command(doc! { "ping": 1 }).await;
            client.shutdown().immediate(true).await;
            pinged.map(|_| ()).map_err(|error| connect_exception(&error))
        })
    }

    fn retire(&self) {
        self.clients.retire();
    }

    fn sweep(&self, unused: Duration) {
        self.clients.sweep(unused);
    }
}

/// The errors of the server which say that there is no list of indexes : the name is the one of a view, or of
/// a collection which is not there.
const NO_INDEXES: [i32; 2] = [166, 26];

impl Catalog for MongoDb {
    fn fields<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
        table: &'a str,
    ) -> BoxFuture<'a, Outcome<Vec<Document>>> {
        Box::pin(async move {
            // A collection has no catalog : its first documents say what its documents hold.
            let client = self.clients.get(&connection_string(app, am).await?).await?;
            let collection: Collection<Document> = client.database(database).collection(table);
            let found = collection.find(Document::new()).limit(SAMPLE).await.map_err(exception)?;
            let documents: Vec<Document> = found.try_collect().await.map_err(exception)?;
            Ok(catalog::of_documents(&documents))
        })
    }

    fn indexes<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
        table: &'a str,
    ) -> BoxFuture<'a, Outcome<Vec<Index>>> {
        Box::pin(async move {
            let client = self.clients.get(&connection_string(app, am).await?).await?;
            let answer = match client.database(database).run_command(doc! { "listIndexes": table }).await {
                Ok(answer) => answer,
                Err(error) => {
                    let code = match error.kind.as_ref() {
                        mongodb::error::ErrorKind::Command(command) => Some(command.code),
                        _ => None,
                    };
                    return if code.is_some_and(|code| NO_INDEXES.contains(&code)) {
                        Ok(Vec::new())
                    } else {
                        Err(exception(error))
                    };
                }
            };
            // What the server lists first : a collection has 64 indexes at most.
            let listed = answer.get_document("cursor").ok().and_then(|cursor| cursor.get_array("firstBatch").ok());
            let indexes = listed.into_iter().flatten().filter_map(Bson::as_document).map(|index| Index {
                name: index.get_str("name").unwrap_or_default().to_owned(),
                key: index.get_document("key").cloned().unwrap_or_default(),
                unique: index.get("unique").is_some_and(is_truthy),
                method: None,
                invalid: false,
                partial: index.contains_key("partialFilterExpression"),
            });
            Ok(indexes.collect())
        })
    }

    fn make_index<'a>(&'a self, app: &'a App, am: &'a AmData, request: &'a Document) -> BoxFuture<'a, Outcome<Bson>> {
        Box::pin(async move {
            let client = self.clients.get(&connection_string(app, am).await?).await?;
            let database = request.get_str("databaseNameEnv").unwrap_or_default();
            let answer = client.database(database).run_command(create_command(request)).await.map_err(exception)?;
            Ok(Bson::Document(answer))
        })
    }

    fn remove_index<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
        table: &'a str,
        name: &'a str,
    ) -> BoxFuture<'a, Outcome<Bson>> {
        Box::pin(async move {
            let client = self.clients.get(&connection_string(app, am).await?).await?;
            let command = doc! { "dropIndexes": table, "index": [name] };
            let answer = client.database(database).run_command(command).await.map_err(exception)?;
            Ok(Bson::Document(answer))
        })
    }

    fn remove_indexes<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
        table: &'a str,
        names: &'a [String],
    ) -> BoxFuture<'a, Outcome<Bson>> {
        Box::pin(async move {
            // One command for all of them, as the Node.js backend sends it.
            let client = self.clients.get(&connection_string(app, am).await?).await?;
            let command = doc! { "dropIndexes": table, "index": names };
            let answer = client.database(database).run_command(command).await.map_err(exception)?;
            Ok(Bson::Document(answer))
        })
    }

    fn longest_index_name(&self) -> usize {
        KIND.longest_index_name
    }

    fn indexes_words(&self) -> bool {
        true
    }

    fn index_field(&self, order: &str, _nulls_first: bool, field: &mut Document) {
        let order = match order {
            "DESC" => "descending",
            "HASHED" => "hashed",
            "TEXT" => "text",
            _ => "ascending",
        };
        field.insert("indexOrderMongo", order);
    }

    fn index_kind(&self, wanted: &Wanted, request: &mut Document) -> Result<(), String> {
        request.insert("isUniqueIndexMongo", wanted.unique);
        Ok(())
    }

    fn unindexable(&self, column: &Column) -> Option<String> {
        (column.name == "_id").then(|| "_id : MongoDB indexes it already".to_owned())
    }

    fn databases_with_stats<'a>(&'a self, app: &'a App, am: &'a AmData) -> BoxFuture<'a, Outcome<Vec<Document>>> {
        Box::pin(async move {
            let client = self.clients.get(&connection_string(app, am).await?).await?;
            let named = am.instance.get_str("dbName").ok().filter(|name| !name.is_empty()).map(str::to_owned);
            let admin = named.clone().unwrap_or_else(|| app.settings.am.db.mongo.admin_db_name.clone());
            let stats_of = |name: String| {
                let client = client.clone();
                async move { client.database(&name).run_command(doc! { "dbStats": 1, "scale": 1 }).await }
            };
            match client.database(&admin).run_command(doc! { "listDatabases": 1 }).await {
                Ok(listed) => {
                    let mut found = Vec::new();
                    for database in listed.get_array("databases").map(Vec::as_slice).unwrap_or_default() {
                        let Some(name) = database.as_document().and_then(|database| database.get_str("name").ok())
                        else {
                            continue;
                        };
                        // A database whose numbers can not be read is left out.
                        match stats_of(name.to_owned()).await {
                            Ok(stats) => found.push(stats),
                            Err(error) => {
                                tracing::debug!(%error, database = name, "the numbers of a database can not be read");
                            }
                        }
                    }
                    Ok(found)
                }
                // Without the right to list them, the database of the instance is the one there is.
                Err(_) => match named {
                    Some(name) => Ok(vec![stats_of(name).await.map_err(exception)?]),
                    None => Ok(Vec::new()),
                },
            }
        })
    }

    fn collections<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
    ) -> BoxFuture<'a, Outcome<Vec<Document>>> {
        Box::pin(async move {
            let client = self.clients.get(&connection_string(app, am).await?).await?;
            let listed = client
                .database(database)
                .run_command(doc! { "listCollections": 1, "authorizedCollections": true })
                .await
                .map_err(exception)?;
            let first = listed
                .get_document("cursor")
                .ok()
                .and_then(|cursor| cursor.get_array("firstBatch").ok())
                .map(Vec::as_slice)
                .unwrap_or_default();
            Ok(first.iter().filter_map(Bson::as_document).cloned().collect())
        })
    }

    fn remove_database<'a>(&'a self, app: &'a App, am: &'a AmData, database: &'a str) -> BoxFuture<'a, Outcome<Bson>> {
        Box::pin(async move {
            let client = self.clients.get(&connection_string(app, am).await?).await?;
            Ok(match client.database(database).drop().await {
                Ok(()) => Bson::Boolean(true),
                Err(error) => error_as_data(&error),
            })
        })
    }

    fn run_statements<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
        statements: &'a [script::Statement],
        options: script::RunOptions,
        listener: &'a dyn script::Listener,
    ) -> BoxFuture<'a, Outcome<script::Report>> {
        Box::pin(async move {
            let client = self.clients.get(&connection_string(app, am).await?).await?;
            // Without a name : the database the connection string names, as the driver of Node.js picks it.
            let database = match database {
                "" => client.default_database().unwrap_or_else(|| client.database("test")),
                named => client.database(named),
            };
            let mut session = Script { database, admin: client.database("admin") };
            script::run_statements(&mut session, statements, options, listener).await
        })
    }

    fn stats<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
        table: &'a str,
    ) -> BoxFuture<'a, Outcome<catalog::Stats>> {
        Box::pin(async move {
            // `$collStats` : the count the storage engine keeps and the sizes, no scan.
            let client = self.clients.get(&connection_string(app, am).await?).await?;
            let collection: Collection<Document> = client.database(database).collection(table);
            let pipeline = vec![doc! { "$collStats": { "storageStats": {}, "count": {} } }];
            let found: Result<Vec<Document>, mongodb::error::Error> = async {
                let cursor = collection.aggregate(pipeline).await?;
                cursor.try_collect().await
            }
            .await;
            let found = match found {
                Ok(found) => found,
                // A collection which is not there (26), a view (166) : nothing is known.
                Err(error) if matches!(code_of(&error), Some(26 | 166)) => return Ok(catalog::Stats::default()),
                Err(error) => return Err(exception(error)),
            };
            let stats = found.into_iter().next().unwrap_or_default();
            let storage = stats.get_document("storageStats").cloned().unwrap_or_default();
            let count = stats.get("count").filter(|count| !matches!(count, Bson::Null | Bson::Undefined));
            Ok(catalog::Stats {
                row_count_estimate: catalog::stat_number(count.or_else(|| storage.get("count"))),
                data_bytes: catalog::stat_number(storage.get("size")),
                index_bytes: catalog::stat_number(storage.get("totalIndexSize")),
                index_count: catalog::stat_number(storage.get("nindexes")),
            })
        })
    }

    fn rows_up_to<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
        table: &'a str,
        limit: u64,
    ) -> BoxFuture<'a, Outcome<f64>> {
        Box::pin(async move {
            let client = self.clients.get(&connection_string(app, am).await?).await?;
            let collection: Collection<Document> = client.database(database).collection(table);
            let count = collection
                .count_documents(Document::new())
                .limit(catalog::bounded_limit(limit))
                .await
                .map_err(exception)?;
            #[expect(clippy::cast_precision_loss, reason = "a number of documents")]
            Ok(count as f64)
        })
    }
}

/// The code of an error the server answered.
fn code_of(error: &mongodb::error::Error) -> Option<i32> {
    match error.kind.as_ref() {
        mongodb::error::ErrorKind::Command(command) => Some(command.code),
        _ => None,
    }
}

/// The command which makes the index of a request (`buildCreateIndexCommand`).
fn create_command(request: &Document) -> Document {
    let mut key = Document::new();
    for field in request.get_array("fields").into_iter().flatten().filter_map(Bson::as_document) {
        let direction = match field.get_str("indexOrderMongo").unwrap_or_default() {
            "ascending" => Bson::Int32(1),
            "descending" => Bson::Int32(-1),
            "text" => Bson::String("text".to_owned()),
            "hashed" => Bson::String("hashed".to_owned()),
            _ => Bson::Null,
        };
        key.insert(field.get_str("fieldName").unwrap_or_default(), direction);
    }
    let mut index = doc! {
        "key": am_value::js::object::in_js_order(key),
        "name": request.get_str("name").unwrap_or_default(),
        "unique": request.get("isUniqueIndexMongo").is_some_and(is_truthy),
    };
    if let Some(condition) = super::indexes::condition_of(request) {
        index.insert("partialFilterExpression", condition);
    }
    doc! { "createIndexes": request.get_str("collectionName").unwrap_or_default(), "indexes": [index] }
}

impl DocumentDriver for MongoDb {
    fn client<'a>(&'a self, app: &'a App, am: &'a AmData) -> BoxFuture<'a, Outcome<Client>> {
        Box::pin(async move { self.clients.get(&connection_string(app, am).await?).await })
    }
}

/// The clients, by connection string.
///
/// A client is made once for its connection string, also when many requests ask for it at the same moment : making
/// one parses its options, looks a connection string of `mongodb+srv` up in the DNS, and starts the tasks which watch
/// its servers. Each request which missed the map made a client of its own before, and all but one were dropped again :
/// a burst of requests after a start, or after a secret was saved (the pools are retired then), did that work once per
/// request.
///
/// A client nothing used for a while goes with the sweep of every minute ([`Clients::sweep`]), as the clients of the
/// Node.js backend go after `cleanPoolInMinutes` : its pool closes idle connections by itself, but the connections
/// which watch its servers stay as long as the client does.
#[derive(Debug, Default)]
pub struct Clients {
    /// Looked at by every request, written once per connection string : the requests never wait for each other.
    clients: Arc<RwLock<crate::FastMap<String, Kept>>>,
    /// The clients being made, by connection string : who asks meanwhile waits for that one.
    making: am_meta::single_flight::SingleFlight<Outcome<Client>>,
    /// How often every client was retired : a client made before is not kept after.
    retired: Arc<AtomicU64>,
}

/// A client, and when it was last asked for.
#[derive(Debug)]
struct Kept {
    client: Client,
    used: crate::engine::Used,
}

/// How many clients the clients of this process made : for the tests, which count them.
#[cfg(test)]
pub(crate) static CLIENTS_MADE: AtomicU64 = AtomicU64::new(0);

impl Clients {
    /// The client for a connection string. The connection itself is made on first use.
    ///
    /// # Errors
    ///
    /// When the connection string is not one.
    pub async fn get(&self, connection_string: &str) -> Outcome<Client> {
        if let Some(kept) = self.clients.read().get(connection_string) {
            kept.used.now();
            return Ok(kept.client.clone());
        }
        let (clients, retired) = (Arc::clone(&self.clients), Arc::clone(&self.retired));
        let wanted = connection_string.to_owned();
        let made = self
            .making
            .run(connection_string, move || async move {
                let generation = retired.load(Ordering::Acquire);
                // Made meanwhile by a flight which just ended.
                if let Some(kept) = clients.read().get(&wanted) {
                    return Ok(kept.client.clone());
                }
                let client = Self::made(&wanted).await?;
                let mut kept = clients.write();
                // The pools were retired while the client was made : it serves the requests which asked for it, and
                // is not kept for the next ones.
                if retired.load(Ordering::Acquire) == generation {
                    let entry =
                        kept.entry(wanted).or_insert_with(|| Kept { client, used: crate::engine::Used::now_used() });
                    return Ok(entry.client.clone());
                }
                Ok(client)
            })
            .await;
        made.unwrap_or_else(|| Err(Thrown::exception("The client of MongoDB could not be made.")))
    }

    /// A new client for a connection string.
    async fn made(connection_string: &str) -> Outcome<Client> {
        let mut options = ClientOptions::parse(encode_password(connection_string)).await.map_err(exception)?;
        // A query may run for a long time (a big aggregation, a stream) : only connecting has a limit.
        options.connect_timeout = Some(Duration::from_secs(30));
        options.server_selection_timeout = Some(Duration::from_secs(30));
        options.max_idle_time = Some(Duration::from_secs(60));
        options.max_pool_size = Some(80);
        let client = Client::with_options(options).map_err(exception)?;
        #[cfg(test)]
        CLIENTS_MADE.fetch_add(1, Ordering::SeqCst);
        Ok(client)
    }

    /// Forgets the client of a connection string : the next request makes a new one.
    pub fn forget(&self, connection_string: &str) {
        self.clients.write().remove(connection_string);
    }

    /// Forgets every client. The connections of a forgotten client are closed when the requests which still
    /// use it are done.
    pub fn retire(&self) {
        let mut clients = self.clients.write();
        self.retired.fetch_add(1, Ordering::AcqRel);
        clients.clear();
    }

    /// Forgets the clients nothing asked for since `unused` : their connections, those which watch the servers too,
    /// are closed once the requests which still use them are done.
    pub fn sweep(&self, unused: Duration) {
        self.clients.write().retain(|_, kept| !kept.used.unused_for(unused));
    }

    /// Number of clients kept.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.clients.read().len()
    }
}

/// The query of [`Find::all`] : every document it finds is asked for in the first answer of the server.
fn whole(
    collection: &Collection<Document>,
    filter: Document,
    sort: Document,
    skip: Option<u64>,
    limit: Option<i64>,
    projection: Option<Document>,
) -> mongodb::action::Find<'_, Document> {
    let mut find = collection.find(filter).sort(sort);
    if let Some(skip) = skip {
        find = find.skip(skip);
    }
    if let Some(limit) = limit {
        find = find.limit(limit);
        let most = i64::try_from(crate::consts::DEEP_ROWS_AT_ONCE).unwrap_or(i64::MAX);
        if let Ok(batch) = u32::try_from(limit.clamp(1, most)) {
            find = find.batch_size(batch);
        }
    }
    if let Some(projection) = projection {
        find = find.projection(projection);
    }
    find
}

/// A query of a collection whose rows are read as they arrive.
#[derive(Debug)]
pub struct Find {
    /// The collection.
    pub collection: Collection<Document>,
    /// Which documents.
    pub filter: Document,
    /// In which order.
    pub sort: Document,
    /// How many of the first ones are left out.
    pub skip: Option<u64>,
    /// How many at most : all of them without a limit.
    pub limit: Option<i64>,
    /// Which fields.
    pub projection: Option<Document>,
}

impl Find {
    /// Sends the query and gives all its documents. They are asked for in the first answer of the server, as
    /// far as they fit (it holds 16 MB at most) : a find answers with 101 documents unless told otherwise, and
    /// the rest takes a round trip more. Everything is kept anyway, so it costs no memory.
    ///
    /// # Errors
    ///
    /// What the server answers, or what went wrong on the way to it.
    pub async fn all(self) -> Outcome<Vec<Bson>> {
        let Self { collection, filter, sort, skip, limit, projection } = self;
        let cursor = whole(&collection, filter, sort, skip, limit, projection).await.map_err(exception)?;
        let documents: Vec<Document> = cursor.try_collect().await.map_err(exception)?;
        Ok(documents.into_iter().map(Bson::Document).collect())
    }

    /// [`Find::all`], written as a JSON list as the documents arrive : straight from their bytes
    /// ([`am_value::json::raw`]), or from the document the driver reads them into when they hold what that does
    /// not write. The text is the same either way.
    ///
    /// # Errors
    ///
    /// See [`Find::all`].
    pub async fn all_rendered(self, form: am_value::json::raw::Form) -> Outcome<Rendered> {
        let Self { collection, filter, sort, skip, limit, projection } = self;
        let mut cursor = whole(&collection, filter, sort, skip, limit, projection).await.map_err(exception)?;
        let mut json = Vec::with_capacity(4096);
        json.push(b'[');
        let mut rows = 0;
        while cursor.advance().await.map_err(exception)? {
            if rows > 0 {
                json.push(b',');
            }
            if !am_value::json::raw::write_document_as(&mut json, cursor.current(), form) {
                let document: Document = cursor.deserialize_current().map_err(exception)?;
                match form {
                    am_value::json::raw::Form::Json => am_value::json::write_document(&mut json, &document),
                    am_value::json::raw::Form::Tagged => am_sandbox::value::write_document(&mut json, &document),
                }
            }
            rows += 1;
        }
        json.push(b']');
        Ok(Rendered { json, rows, tagged: None })
    }

    /// The query of [`Find::rows`] : the server is asked for one bunch per answer (`getStreamBatchSize`) : what it
    /// sends by default, up to 16 MB, would be kept in memory for as long as the caller takes to read it.
    fn streamed(&self) -> mongodb::action::Find<'_, Document> {
        let mut find = self.collection.find(self.filter.clone()).sort(self.sort.clone()).batch_size(BATCH);
        if let Some(skip) = self.skip {
            find = find.skip(skip);
        }
        if let Some(limit) = self.limit {
            find = find.limit(limit);
        }
        if let Some(projection) = self.projection.clone() {
            find = find.projection(projection);
        }
        find
    }

    /// [`Find::rows`], each row written as JSON as it arrives, in a form : as JSON for a caller, or in the form of the
    /// runner of code ([`am_value::json::raw::Form`]). Straight from its bytes ([`am_value::json::raw`]), or from the
    /// document the driver reads it into when it holds what that does not write : the text is the one of the rows
    /// read as values. For rows nothing looks at on their way : reading a row into a document costs five times what
    /// writing it from its bytes does.
    #[must_use]
    pub fn written_rows_as(self, form: am_value::json::raw::Form) -> Bunches<rows::Written> {
        let (feed, bunches) = rows::channel();
        tokio::spawn(async move {
            let Some(mut turn) = feed.turn().await else { return };
            let mut cursor = match self.streamed().await {
                Ok(cursor) => cursor,
                Err(error) => return turn.fail(exception(error)),
            };
            let mut bunch = rows::Written::new();
            loop {
                match cursor.advance().await {
                    Ok(true) => {
                        if !am_value::json::raw::write_document_as(&mut bunch.json, cursor.current(), form) {
                            match cursor.deserialize_current() {
                                Ok(document) => match form {
                                    am_value::json::raw::Form::Json => {
                                        am_value::json::write_document(&mut bunch.json, &document);
                                    }
                                    am_value::json::raw::Form::Tagged => {
                                        am_sandbox::value::write_document(&mut bunch.json, &document);
                                    }
                                },
                                Err(error) => return turn.fail(exception(error)),
                            }
                        }
                        if bunch.ended_row() {
                            turn.give(std::mem::replace(&mut bunch, rows::Written::new()));
                            // Nobody reads any more : the cursor is closed when it is dropped.
                            let Some(next) = feed.turn().await else { return };
                            turn = next;
                        }
                    }
                    Ok(false) => return turn.give(bunch),
                    Err(error) => return turn.fail(exception(error)),
                }
            }
        });
        bunches
    }

    /// Sends the query and hands its documents over a bunch at a time ([`Find::streamed`]).
    #[must_use]
    pub fn rows(self) -> Bunches {
        let (feed, bunches) = rows::channel();
        tokio::spawn(async move {
            let Some(mut turn) = feed.turn().await else { return };
            let mut cursor = match self.streamed().await {
                Ok(cursor) => cursor,
                Err(error) => return turn.fail(exception(error)),
            };
            let mut bunch = Bunch::new();
            loop {
                match cursor.try_next().await {
                    Ok(Some(document)) => {
                        if bunch.add(Bson::Document(document)) {
                            turn.give(bunch.take());
                            // Nobody reads any more : the cursor is closed when it is dropped.
                            let Some(next) = feed.turn().await else { return };
                            turn = next;
                        }
                    }
                    Ok(None) => return turn.give(bunch.into_rows()),
                    Err(error) => return turn.fail(exception(error)),
                }
            }
        });
        bunches
    }
}

/// The message of an error of the driver as the Node.js driver words it : the one of the server when the server
/// made it.
#[must_use]
pub fn message_of<E: MongoFailure + Clone>(error: &E) -> String {
    match exception(error.clone()) {
        Thrown::Exception(exception) => exception.message,
        other => crate::system::indexes::said(&other),
    }
}

/// What the driver of Node.js throws when it can not connect : no server could be reached
/// (`MongoServerSelectionError`, with what the server it tried said : `connect ECONNREFUSED 127.0.0.1:27017`,
/// `getaddrinfo ENOTFOUND db.example`), the user was refused, or the connection string is no connection string
/// (`MongoParseError`).
fn connect_exception(error: &mongodb::error::Error) -> Thrown {
    use mongodb::error::ErrorKind;
    let (kind, message) = match error.kind.as_ref() {
        ErrorKind::Authentication { .. } => ("MongoServerError", "Authentication failed.".to_owned()),
        ErrorKind::ServerSelection { message, .. } => {
            ("MongoServerSelectionError", selection_message(message).unwrap_or_else(|| message.clone()))
        }
        ErrorKind::InvalidArgument { message, .. } => ("MongoParseError", parse_message(message)),
        _ => return exception(error.clone()),
    };
    let mut exception = Exception::new(message.clone());
    exception.stack = Some(format!("{kind}: {message}"));
    Thrown::from(exception)
}

/// The error of the server a selection tried (`Address: 127.0.0.1:1, ... Error: Kind: I/O error: Connection
/// refused`), as Node.js says it.
fn selection_message(message: &str) -> Option<String> {
    let address = message.split("Address: ").nth(1)?.split(',').next()?.trim().to_owned();
    let error = message.split("Error: ").nth(1)?;
    let host = address.rsplit_once(':').map_or(address.as_str(), |(host, _)| host);
    if error.contains("Connection refused") {
        return Some(format!("connect ECONNREFUSED {address}"));
    }
    if error.contains("failed to lookup address") || error.contains("nodename nor servname") {
        return Some(format!("getaddrinfo ENOTFOUND {host}"));
    }
    None
}

/// A connection string the driver of Node.js does not take, in its words.
fn parse_message(message: &str) -> String {
    if message.contains("hostname cannot be empty") {
        return "Protocol and host list are required in the uri".to_owned();
    }
    if message.contains("scheme") {
        return "Invalid scheme, expected connection string to start with \"mongodb://\" or \"mongodb+srv://\""
            .to_owned();
    }
    message.to_owned()
}

/// The database a script runs its commands in. A command is no statement of a session : the client of MongoDB
/// sends each one on a connection of its pool.
struct Script {
    database: mongodb::Database,
    /// The database `admin`, where a collection is renamed (`renameCollection` names the database of each side).
    admin: mongodb::Database,
}

/// The commands the server runs in the database `admin` only.
const ADMIN_COMMANDS: [&str; 1] = ["renameCollection"];

impl script::Session for Script {
    fn run<'a>(&'a mut self, statement: &'a script::Statement) -> BoxFuture<'a, Outcome<script::Answer>> {
        Box::pin(async move {
            let script::Statement::Command(command) = statement else {
                return Err(Thrown::bad_request("A script of MongoDB holds commands."));
            };
            let admin = command.keys().next().is_some_and(|name| ADMIN_COMMANDS.contains(&name.as_str()));
            let database = if admin { &self.admin } else { &self.database };
            let answer = database.run_command(command.clone()).await.map_err(exception)?;
            command_answer(answer)
        })
    }
}

/// What a command answered, as the answer of a statement of a script. A command which wrote documents answers
/// `ok: 1` with the documents it refused (`writeErrors`) : the first one is its error.
fn command_answer(answer: Document) -> Outcome<script::Answer> {
    let refused = answer.get_array("writeErrors").ok().and_then(|errors| errors.first()).and_then(Bson::as_document);
    let concern = answer.get_document("writeConcernError").ok();
    if let Some(error) = refused.or(concern) {
        let message = error.get_str("errmsg").unwrap_or("The command was refused.").to_owned();
        let mut exception = Exception::new(message);
        for (name, value) in error {
            if name != "errmsg" {
                exception.fields.insert(name.clone(), value.clone());
            }
        }
        return Err(Thrown::from(exception));
    }
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a count of documents")]
    let affected = ["n", "nModified", "nIndexesWas"]
        .iter()
        .find_map(|name| answer.get(*name).and_then(am_value::js::value::as_number))
        .map(|count| count.max(0.0) as u64);
    Ok(script::Answer { rows: vec![Bson::Document(answer)], row_count: 1, affected, notices: Vec::new() })
}

/// An error of MongoDB : the driver's own (a database of an instance), or one of API Maker's store, which holds the
/// driver's on MongoDB and says MongoDB's code and text on the embedded store.
pub trait MongoFailure {
    /// The error of the driver, when it is one.
    fn driver(&self) -> Option<&mongodb::error::Error>;
    /// The error of API Maker's store, when it is one which is not the driver's.
    fn store(&self) -> Option<&am_internal_db::Error>;
}

impl MongoFailure for mongodb::error::Error {
    fn driver(&self) -> Option<&mongodb::error::Error> {
        Some(self)
    }

    fn store(&self) -> Option<&am_internal_db::Error> {
        None
    }
}

impl MongoFailure for am_internal_db::Error {
    fn driver(&self) -> Option<&mongodb::error::Error> {
        self.as_mongo()
    }

    fn store(&self) -> Option<&am_internal_db::Error> {
        Some(self)
    }
}

/// An error as what the Node.js driver throws : an exception whose message is the one of the server, with its code.
/// An error the server did not make (no connection, a timeout) keeps the words of this driver. An error of the
/// embedded store is thrown as MongoDB's for the same operation.
#[expect(clippy::needless_pass_by_value, reason = "used as the function of map_err")]
pub fn exception<E: MongoFailure>(error: E) -> Thrown {
    match (error.driver(), error.store()) {
        (Some(driver), _) => driver_exception(driver),
        (None, Some(store)) => store_exception(store),
        (None, None) => Thrown::exception("The store of API Maker failed."),
    }
}

/// [`exception`] of an error of the embedded store : what the driver throws for the same answer of MongoDB (a command
/// refused : a `MongoServerError` with what the server answered ; a write refused : its code and text).
fn store_exception(error: &am_internal_db::Error) -> Thrown {
    use am_internal_db::ErrorKind;
    let message = error.message();
    let mut exception = Exception::new(message.clone());
    match (error.kind(), error.code()) {
        (ErrorKind::Command { code, code_name, .. }, _) => {
            let response = doc! { "ok": 0, "errmsg": &message, "code": code, "codeName": code_name };
            exception.fields =
                doc! { "errorLabelSet": {}, "errorResponse": response, "ok": 0, "code": code, "codeName": code_name };
        }
        (_, Some(code)) => {
            exception.fields.insert("code", code);
            exception.fields.insert("errmsg", message);
        }
        (_, None) => {}
    }
    Thrown::from(exception)
}

/// [`exception`] of an error of the driver.
fn driver_exception(error: &mongodb::error::Error) -> Thrown {
    use mongodb::error::{ErrorKind, WriteFailure};
    let (message, code) = match error.kind.as_ref() {
        ErrorKind::Command(command) => (command.message.clone(), Some(command.code)),
        ErrorKind::Write(WriteFailure::WriteError(write)) => (write.message.clone(), Some(write.code)),
        ErrorKind::Write(WriteFailure::WriteConcernError(concern)) => (concern.message.clone(), Some(concern.code)),
        // Many documents : the first one which was refused says why.
        ErrorKind::InsertMany(many) => {
            let first = many.write_errors.as_ref().and_then(|errors| errors.first());
            match (first, &many.write_concern_error) {
                (Some(first), _) => (first.message.clone(), Some(first.code)),
                (None, Some(concern)) => (concern.message.clone(), Some(concern.code)),
                (None, None) => (error.to_string(), None),
            }
        }
        _ => (error.to_string(), None),
    };
    let mut exception = Exception::new(message.clone());
    // An answer of the server to a command is thrown as a `MongoServerError`, with what the server answered.
    let answered = match error.kind.as_ref() {
        ErrorKind::Command(_) => error.server_response().and_then(server_error_fields),
        _ => None,
    };
    match (code, answered) {
        (Some(_), Some(fields)) => exception.fields = fields,
        (Some(code), None) => {
            exception.fields.insert("code", code);
            exception.fields.insert("errmsg", message);
        }
        (None, _) => {}
    }
    Thrown::from(exception)
}

/// The own properties of the `MongoServerError` of the Node.js driver for an answer of the server, in their
/// order : its labels (a `Set`, `{}` as JSON), the answer itself (`errorResponse`), then every field of the answer
/// but `errmsg` (`ok`, `code`, `codeName`, `$clusterTime`, `operationTime`…).
fn server_error_fields(response: &bson::RawDocumentBuf) -> Option<Document> {
    let response = Document::try_from(response.as_ref()).ok()?;
    let mut fields = doc! { "errorLabelSet": {}, "errorResponse": response.clone() };
    for (name, value) in response {
        if !matches!(name.as_str(), "errmsg" | "errorLabels" | "message" | "errorResponse") {
            fields.insert(name, value);
        }
    }
    Some(fields)
}

/// An error of the server as `JSON.stringify` writes the `MongoServerError` of the Node.js driver when a page answers
/// it as its data : its stack (one line here), its message, its labels, what the server answered
/// (`errorResponse`), and its fields once more.
#[must_use]
pub fn error_as_data<E: MongoFailure>(error: &E) -> Bson {
    let Some(error) = error.driver() else {
        let Some(am_internal_db::ErrorKind::Command { code, code_name, message }) =
            error.store().map(am_internal_db::Error::kind)
        else {
            return Bson::Document(Document::new());
        };
        let response = doc! { "ok": 0, "errmsg": message, "code": code, "codeName": code_name };
        return Bson::Document(doc! {
            "stack": format!("MongoServerError: {message}"),
            "message": message,
            "errorLabelSet": {},
            "errorResponse": response,
            "ok": 0,
            "code": code,
            "codeName": code_name,
        });
    };
    match error.kind.as_ref() {
        mongodb::error::ErrorKind::Command(command) if error.server_response().is_some() => {
            let mut data =
                doc! { "stack": format!("MongoServerError: {}", command.message), "message": &command.message };
            data.extend(error.server_response().and_then(server_error_fields).unwrap_or_default());
            Bson::Document(data)
        }
        mongodb::error::ErrorKind::Command(command) => {
            let response =
                doc! { "ok": 0, "errmsg": &command.message, "code": command.code, "codeName": &command.code_name };
            Bson::Document(doc! {
                "stack": format!("MongoServerError: {}", command.message),
                "message": &command.message,
                "errorLabelSet": {},
                "errorResponse": response,
                "ok": 0,
                "code": command.code,
                "codeName": &command.code_name,
            })
        }
        // An error which is no answer of the server has nothing JSON writes.
        _ => Bson::Document(Document::new()),
    }
}

/// A query as the driver of Node.js sends it : what is `undefined` there is sent as `null`.
pub fn as_the_driver_sends(document: &mut bson::Document) {
    for (_, value) in document.iter_mut() {
        undefined_as_null(value);
    }
}

fn undefined_as_null(value: &mut bson::Bson) {
    match value {
        bson::Bson::Undefined => *value = bson::Bson::Null,
        bson::Bson::Document(object) => as_the_driver_sends(object),
        bson::Bson::Array(items) => items.iter_mut().for_each(undefined_as_null),
        _ => {}
    }
}

/// The database a connection string names : a command which names none is sent there.
pub(crate) async fn database_named_by(connection_string: &str) -> Option<String> {
    let options = ClientOptions::parse(encode_password(connection_string)).await.ok()?;
    Some(options.default_database.unwrap_or_else(|| "test".to_owned()))
}

/// The connection string with its password written the way a URL takes it (`EncodePassInConnectionString`) : the
/// text between the second colon and the last `@`.
#[must_use]
pub fn encode_password(connection_string: &str) -> String {
    let Some(first_colon) = connection_string.find(':') else { return connection_string.to_owned() };
    let Some(second_colon) = connection_string[first_colon + 1..].find(':').map(|at| at + first_colon + 1) else {
        return connection_string.to_owned();
    };
    let Some(at_sign) = connection_string.rfind('@') else { return connection_string.to_owned() };
    if at_sign < second_colon {
        return connection_string.to_owned(); // no password.
    }
    let password = &connection_string[second_colon + 1..at_sign];
    let encoded = encode_uri_component(password);
    connection_string.replacen(&format!(":{password}@"), &format!(":{encoded}@"), 1)
}

/// JavaScript's `encodeURIComponent`.
#[must_use]
pub fn encode_uri_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')' => {
                out.push(char::from(byte));
            }
            other => {
                out.push('%');
                out.push(char::from(b"0123456789ABCDEF"[usize::from(other >> 4)]));
                out.push(char::from(b"0123456789ABCDEF"[usize::from(other & 15)]));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_password_of_a_connection_string_is_encoded() {
        assert_eq!(
            encode_password("mongodb://user:p@ss/w#rd@127.0.0.1:27017/?authSource=admin"),
            "mongodb://user:p%40ss%2Fw%23rd@127.0.0.1:27017/?authSource=admin"
        );
        assert_eq!(
            encode_password("mongodb://app_user:Secret_123@127.0.0.1:27017/inventory"),
            "mongodb://app_user:Secret_123@127.0.0.1:27017/inventory"
        );
        assert_eq!(encode_password("mongodb://127.0.0.1:27017/db"), "mongodb://127.0.0.1:27017/db");
        assert_eq!(encode_password("mongodb://host/db"), "mongodb://host/db");
        assert_eq!(encode_password("nonsense"), "nonsense");
    }

    #[test]
    fn an_index_is_made_by_a_command_which_names_its_fields_and_directions() {
        let request = doc! {
            "name": "ix_people", "databaseNameEnv": "inventory", "collectionName": "people",
            "fields": [
                { "fieldName": "name", "indexOrderMongo": "ascending" },
                { "fieldName": "at", "indexOrderMongo": "descending" },
                { "fieldName": "about", "indexOrderMongo": "text" },
                { "fieldName": "key", "indexOrderMongo": "hashed" },
            ],
            "isUniqueIndexMongo": true,
        };
        assert_eq!(
            create_command(&request),
            doc! {
                "createIndexes": "people",
                "indexes": [{ "key": { "name": 1, "at": -1, "about": "text", "key": "hashed" }, "name": "ix_people", "unique": true }],
            }
        );
        // An index of some rows, in the words of MongoDB itself.
        let mut of_some = request;
        of_some.insert("where", doc! { "status": "OPEN" });
        let made = create_command(&of_some);
        let index =
            made.get_array("indexes").ok().and_then(|indexes| indexes.first()?.as_document()).expect("an index");
        assert_eq!(index.get_document("partialFilterExpression").ok(), Some(&doc! { "status": "OPEN" }));
        let engine = MongoDb::default();
        let mut field = Document::new();
        engine.index_field("DESC", true, &mut field);
        engine.index_field("ASC", false, &mut field);
        assert_eq!(field, doc! { "indexOrderMongo": "ascending" });
        assert_eq!(
            engine.unindexable(&Column { name: "_id".to_owned(), ..Column::default() }).as_deref(),
            Some("_id : MongoDB indexes it already")
        );
        assert_eq!(engine.unindexable(&Column { name: "id".to_owned(), ..Column::default() }), None);
    }

    #[test]
    fn what_is_undefined_is_sent_as_null() {
        let mut query = bson::doc! { "a": bson::Bson::Undefined, "b": { "$in": [1, bson::Bson::Undefined] }, "c": 1 };
        as_the_driver_sends(&mut query);
        assert_eq!(query, bson::doc! { "a": null, "b": { "$in": [1, null] }, "c": 1 });
    }

    #[test]
    fn uri_components_are_encoded_like_javascript_does() {
        assert_eq!(encode_uri_component("a b&c=d/é~'()*!"), "a%20b%26c%3Dd%2F%C3%A9~'()*!");
    }
    /// Scripts on a server (`AM_TEST_MONGODB`, a scratch one) : a collection made from a design checks its documents,
    /// keeps its unique field, and a script of the shell runs command by command. The database is removed.
    #[tokio::test]
    async fn on_a_server_scripts_make_collections_which_check_their_documents() {
        use crate::engine::script::{Ran, RunOptions, Statement, run_all};

        let Ok(server) = std::env::var("AM_TEST_MONGODB") else { return };
        let client = Client::with_uri_str(&server).await.expect("a client");
        let name = format!("am_script_{}", std::process::id());
        let mut session = Script { database: client.database(&name), admin: client.database("admin") };
        let design = doc! {
            "name": "users",
            "columns": [
                { "name": "email", "type": "string", "nullable": false, "unique": true, "pattern": "^.+@.+$" },
                { "name": "age", "type": "int", "minimum": 0, "maximum": 150 },
                { "name": "role", "type": "string", "nullable": false, "values": ["admin", "user"] },
            ],
            "options": { "strict": true },
        };
        let made = am_ddl::table(am_ddl::Kind::MongoDb, &design);
        assert!(made.issues.is_empty(), "{:?}", made.issues);
        let script = format!(
            "{}\ndb.users.insertOne({{ email: 'ann@shop.test', age: 30, role: 'admin' }});\n\
             db.users.insertOne({{ email: 'nobody', role: 'admin' }});\n\
             db.users.insertOne({{ email: 'ann@shop.test', role: 'user' }});\n\
             db.users.insertOne({{ email: 'bob@shop.test', role: 'user', extra: 1 }});\n\
             db.runCommand({{ count: 'users' }});",
            made.script
        );
        let statements: Vec<Statement> = am_ddl::mongo::parse(&script)
            .expect("a script")
            .into_iter()
            .map(|statement| Statement::Command(statement.command))
            .collect();
        let report = run_all(&mut session, &statements, RunOptions::default()).await.expect("a report");
        let statuses: Vec<bool> = report.ran.iter().map(|ran| matches!(ran, Ran::Done { .. })).collect();
        // The collection, its unique index, one document; a wrong email, a second ann, a field of no design refused.
        assert_eq!(statuses, [true, true, true, false, false, false, true], "{:?}", report.ran);
        let Ran::Done { answer, .. } = &report.ran[2] else { panic!("inserted") };
        assert_eq!(answer.affected, Some(1));
        let Ran::Failed { error, .. } = &report.ran[4] else { panic!("refused") };
        assert_eq!(error.get_i32("code").ok(), Some(11000), "a duplicate key : {error}");
        let Ran::Done { answer, .. } = &report.ran[6] else { panic!("counted") };
        assert_eq!(answer.rows[0].as_document().and_then(|said| said.get_i32("n").ok()), Some(1));
        // The example the editor of scripts offers runs as it is.
        let example: Vec<Statement> = am_ddl::mongo::parse(am_ddl::examples::of(am_ddl::Kind::MongoDb))
            .expect("the example")
            .into_iter()
            .map(|statement| Statement::Command(statement.command))
            .collect();
        let report = run_all(&mut session, &example, RunOptions::default()).await.expect("a report");
        assert!(report.ran.iter().all(|ran| matches!(ran, Ran::Done { .. })), "{:?}", report.ran);
        client.database(&name).drop().await.expect("the database is removed");
    }

    /// A collection there is (`AM_TEST_MONGODB`) is read back from its validator and its indexes, and becomes what a
    /// new design says : renamed, a field renamed in every document, a field removed from every document, a field
    /// added, a field which every document must have added, an index made on the field renamed. The documents there
    /// are have no value of the field they must have : they are renamed all the same.
    #[tokio::test]
    async fn on_a_server_a_collection_is_read_back_and_changed() {
        use crate::engine::script::{Ran, RunOptions, Statement, run_all};

        let Ok(server) = std::env::var("AM_TEST_MONGODB") else { return };
        let client = Client::with_uri_str(&server).await.expect("a client");
        let name = format!("am_alter_{}", std::process::id());
        let db = client.database(&name);
        let mut session = Script { database: db.clone(), admin: client.database("admin") };
        let design = doc! {
            "name": "users",
            "columns": [
                { "name": "email", "type": "string", "nullable": false, "unique": true },
                { "name": "age", "type": "int", "minimum": 0 },
                { "name": "nick", "type": "string" },
            ],
            "indexes": [{ "name": "ix_age", "columns": [{ "name": "age", "order": "DESC" }] }],
            "options": { "strict": true },
        };
        let made = am_ddl::table(am_ddl::Kind::MongoDb, &design);
        let mut script = made.script.clone();
        script.push_str("db.users.insertOne({ email: 'ann@shop.test', age: 30, nick: 'a' });\n");
        let statements: Vec<Statement> = am_ddl::mongo::parse(&script)
            .expect("a script")
            .into_iter()
            .map(|statement| Statement::Command(statement.command))
            .collect();
        let report = run_all(&mut session, &statements, RunOptions::default()).await.expect("a report");
        assert_eq!(report.first_error(), None);

        let read = async |collection: &str| {
            let listed =
                db.run_command(doc! { "listCollections": 1, "filter": { "name": collection } }).await.expect("listed");
            let batch = |answer: &Document| -> Vec<Document> {
                answer
                    .get_document("cursor")
                    .and_then(|cursor| cursor.get_array("firstBatch"))
                    .map(|batch| batch.iter().filter_map(Bson::as_document).cloned().collect())
                    .unwrap_or_default()
            };
            let info = batch(&listed).into_iter().next().expect("the collection");
            let indexes = batch(&db.run_command(doc! { "listIndexes": collection }).await.expect("indexes"));
            am_ddl::existing::collection(collection, &info, &indexes)
        };
        let old = read("users").await.design;
        assert!(!old.contains_key("validatorKept"), "{old}");
        // The collection opens without an error, and changes nothing while nothing is changed.
        let same = am_ddl::alter::table(am_ddl::Kind::MongoDb, &old, &old, &name);
        assert!(!am_ddl::has_errors(&same.generated.issues), "{:?}\n{old}", same.generated.issues);
        assert!(same.generated.statements.is_empty(), "{:?}\n{old}", same.generated.statements);

        let mut new = old.clone();
        new.insert("name", "people");
        let columns = new.get_array_mut("columns").expect("columns");
        columns.retain(|column| column.as_document().and_then(|column| column.get_str("name").ok()) != Some("nick"));
        for column in columns.iter_mut().filter_map(Bson::as_document_mut) {
            if column.get_str("name").ok() == Some("age") {
                column.insert("name", "years");
            }
        }
        columns.push(Bson::Document(doc! { "name": "city", "type": "string" }));
        columns.push(Bson::Document(doc! { "name": "country", "type": "string", "nullable": false }));
        new.insert(
            "indexes",
            vec![
                doc! { "name": "ix_age", "columns": [{ "name": "years", "order": "DESC" }], "originalName": "ix_age" },
            ],
        );
        let altered = am_ddl::alter::table(am_ddl::Kind::MongoDb, &old, &new, &name);
        assert!(!am_ddl::has_errors(&altered.generated.issues), "{:?}", altered.generated.issues);
        assert!(
            altered.generated.issues.iter().any(|issue| issue.path == "columns[3].nullable"),
            "{:?}",
            altered.generated.issues
        );
        let statements: Vec<Statement> = am_ddl::mongo::parse(&altered.generated.script)
            .expect("the script")
            .into_iter()
            .map(|statement| Statement::Command(statement.command))
            .collect();
        let report = run_all(&mut session, &statements, RunOptions::default()).await.expect("a report");
        assert_eq!(report.first_error(), None, "{}", altered.generated.script);
        assert!(report.ran.iter().all(|ran| matches!(ran, Ran::Done { .. })));

        let now = read("people").await.design;
        let names: Vec<&str> = now
            .get_array("columns")
            .expect("columns")
            .iter()
            .filter_map(|column| column.as_document()?.get_str("name").ok())
            .collect();
        assert_eq!(names, ["email", "years", "city", "country"], "{now}");
        let again = am_ddl::alter::table(am_ddl::Kind::MongoDb, &now, &now, &name);
        assert!(again.generated.statements.is_empty(), "{:?}", again.generated.statements);
        let people = db.collection::<Document>("people");
        let document = people.find_one(doc! {}).await.expect("found").expect("a document");
        assert_eq!(document.get_i32("years").ok(), Some(30), "{document}");
        assert!(!document.contains_key("age") && !document.contains_key("nick"), "{document}");
        assert!(!document.contains_key("country"), "{document}");
        // The new check holds for what comes : a document without a country is refused, one with it is taken.
        assert!(people.insert_one(doc! { "email": "bob@shop.test", "years": 40 }).await.is_err());
        people.insert_one(doc! { "email": "bob@shop.test", "years": 40, "country": "NL" }).await.expect("inserted");
        let index = db.run_command(doc! { "listIndexes": "people" }).await.expect("indexes").to_string();
        assert!(index.contains("\"years\": -1"), "{index}");
        db.drop().await.expect("the database is removed");
    }

    /// A collection there is (`AM_TEST_MONGODB`) walked through what a person changes in the designer, one change after
    /// the other, each made the way the panel makes it and read back : fields added, renamed (their index follows),
    /// retyped and checked anew, made required and optional, given values to take; indexes renamed, added, changed and
    /// removed; a field made unique and one no more; a field removed from every document; the options of the checks;
    /// the description; the collection renamed. After each change the collection is its design : what is read back
    /// holds no error, makes no command any more, and says what was asked; the documents stay, with their values.
    #[tokio::test]
    #[expect(clippy::too_many_lines, reason = "the steps are read one after the other, as a person makes them")]
    async fn on_a_server_a_collection_is_walked_through_what_the_designer_changes() {
        use crate::engine::script::{RunOptions, Statement, run_all};
        use crate::engine::table_edits::{
            Wrong, column, column_mut, flag, index_columns, item, item_mut, names, push, remove_column, remove_item,
            rename_column, want,
        };

        type Step = (&'static str, Box<dyn Fn(&mut Document)>, Box<dyn Fn(&Document) -> Wrong>);
        let Ok(server) = std::env::var("AM_TEST_MONGODB") else { return };
        let kind = am_ddl::Kind::MongoDb;
        let client = Client::with_uri_str(&server).await.expect("a client");
        let name = format!("am_walk_{}", std::process::id());
        let db = client.database(&name);
        let mut session = Script { database: db.clone(), admin: client.database("admin") };
        let design = doc! {
            "name": "items",
            "columns": [
                { "name": "code", "type": "string", "nullable": false, "unique": true },
                { "name": "title", "type": "string" },
                { "name": "qty", "type": "int", "minimum": 0 },
                { "name": "price", "type": "decimal" },
                { "name": "tags", "type": "array", "items": "string" },
                { "name": "created", "type": "date", "nullable": false },
            ],
            "indexes": [{ "name": "ix_title", "columns": [{ "name": "title", "order": "ASC" }] }],
            "options": { "strict": true },
        };
        let made = am_ddl::table(kind, &design);
        assert!(made.issues.is_empty(), "{:?}", made.issues);
        let mut script = made.script.clone();
        script.push_str(
            "db.items.insertOne({ code: 'c1', title: 'one', qty: 1, price: NumberDecimal('1.5'), tags: ['a'], created: new Date() });\n\
             db.items.insertOne({ code: 'c2', qty: 2, price: NumberDecimal('2.25'), created: new Date() });\n\
             db.items.insertOne({ code: 'c3', title: 'three', qty: 3, tags: ['b', 'c'], created: new Date() });\n",
        );
        let commands = |script: &str| -> Vec<Statement> {
            am_ddl::mongo::parse(script)
                .expect("a script")
                .into_iter()
                .map(|statement| Statement::Command(statement.command))
                .collect()
        };
        let report = run_all(&mut session, &commands(&script), RunOptions::default()).await.expect("a report");
        assert_eq!(report.first_error(), None, "{script}");

        let read = async |collection: &str| {
            let listed =
                db.run_command(doc! { "listCollections": 1, "filter": { "name": collection } }).await.expect("listed");
            let batch = |answer: &Document| -> Vec<Document> {
                answer
                    .get_document("cursor")
                    .and_then(|cursor| cursor.get_array("firstBatch"))
                    .map(|batch| batch.iter().filter_map(Bson::as_document).cloned().collect())
                    .unwrap_or_default()
            };
            let Some(info) = batch(&listed).into_iter().next() else {
                return am_ddl::existing::Read::default();
            };
            let indexes = batch(&db.run_command(doc! { "listIndexes": collection }).await.expect("indexes"));
            am_ddl::existing::collection(collection, &info, &indexes)
        };
        fn option(now: &Document, key: &str) -> Option<Bson> {
            now.get_document("options").ok().and_then(|options| options.get(key)).cloned()
        }
        let steps: Vec<Step> = vec![
            (
                "fields are added : one a document may lack, one every document must have",
                Box::new(|design| {
                    push(design, "columns", doc! { "name": "note", "type": "string", "nullable": true });
                    push(design, "columns", doc! { "name": "stage", "type": "int", "nullable": false });
                }),
                Box::new(|now| {
                    let mut wrong = Wrong::new();
                    want(&mut wrong, flag(now, "note", "nullable"), "a document may lack note");
                    want(
                        &mut wrong,
                        column(now, "stage").is_some() && !flag(now, "stage", "nullable"),
                        "every document must have stage",
                    );
                    wrong
                }),
            ),
            (
                "a field is renamed, and its index follows",
                Box::new(|design| rename_column(design, "title", "heading")),
                Box::new(|now| {
                    let mut wrong = Wrong::new();
                    want(
                        &mut wrong,
                        column(now, "heading").is_some() && column(now, "title").is_none(),
                        "title is heading",
                    );
                    want(
                        &mut wrong,
                        index_columns(now, "ix_title") == ["heading"],
                        format!("the index is on heading : {:?}", names(now, "indexes")),
                    );
                    wrong
                }),
            ),
            (
                "a field changes its type, others their checks",
                Box::new(|design| {
                    if let Some(qty) = column_mut(design, "qty") {
                        qty.insert("type", "long");
                        qty.insert("minimum", 1);
                    }
                    if let Some(code) = column_mut(design, "code") {
                        code.insert("length", 20);
                        code.insert("pattern", "^c");
                    }
                }),
                Box::new(|now| {
                    let mut wrong = Wrong::new();
                    let qty = column(now, "qty");
                    want(
                        &mut wrong,
                        qty.and_then(|qty| qty.get_str("type").ok()) == Some("long"),
                        format!("qty is long : {qty:?}"),
                    );
                    let code = column(now, "code");
                    want(
                        &mut wrong,
                        code.and_then(|code| code.get_i64("length").ok()) == Some(20),
                        format!("code is 20 long : {code:?}"),
                    );
                    want(
                        &mut wrong,
                        code.and_then(|code| code.get_str("pattern").ok()) == Some("^c"),
                        "code starts with c",
                    );
                    wrong
                }),
            ),
            (
                "a field becomes required, another optional",
                Box::new(|design| {
                    if let Some(price) = column_mut(design, "price") {
                        price.insert("nullable", false);
                    }
                    if let Some(stage) = column_mut(design, "stage") {
                        stage.insert("nullable", true);
                    }
                }),
                Box::new(|now| {
                    let mut wrong = Wrong::new();
                    want(&mut wrong, !flag(now, "price", "nullable"), "price is required");
                    want(&mut wrong, flag(now, "stage", "nullable"), "stage is optional");
                    wrong
                }),
            ),
            (
                "a field takes only some values",
                Box::new(|design| {
                    push(design, "columns", doc! { "name": "status", "type": "string", "values": ["new", "paid"] });
                }),
                Box::new(|now| {
                    let mut wrong = Wrong::new();
                    let values = column(now, "status").and_then(|status| status.get_array("values").ok()).map(Vec::len);
                    want(
                        &mut wrong,
                        values == Some(2),
                        format!("status takes two values : {:?}", column(now, "status")),
                    );
                    wrong
                }),
            ),
            (
                "the field takes one value more",
                Box::new(|design| {
                    if let Some(status) = column_mut(design, "status") {
                        status.insert("values", ["new", "paid", "sent"]);
                    }
                }),
                Box::new(|now| {
                    let mut wrong = Wrong::new();
                    let values = column(now, "status").and_then(|status| status.get_array("values").ok()).map(Vec::len);
                    want(
                        &mut wrong,
                        values == Some(3),
                        format!("status takes three values : {:?}", column(now, "status")),
                    );
                    wrong
                }),
            ),
            (
                "indexes : one renamed, one added on two fields",
                Box::new(|design| {
                    if let Some(index) = item_mut(design, "indexes", "ix_title") {
                        index.insert("name", "ix_heading");
                    }
                    push(
                        design,
                        "indexes",
                        doc! { "name": "ix_code_stage", "columns": [{ "name": "code", "order": "ASC" }, { "name": "stage", "order": "DESC" }] },
                    );
                }),
                Box::new(|now| {
                    let mut wrong = Wrong::new();
                    let found = names(now, "indexes");
                    want(
                        &mut wrong,
                        item(now, "indexes", "ix_heading").is_some() && item(now, "indexes", "ix_title").is_none(),
                        format!("ix_title is ix_heading : {found:?}"),
                    );
                    want(
                        &mut wrong,
                        index_columns(now, "ix_code_stage") == ["code", "stage"],
                        format!("ix_code_stage : {found:?}"),
                    );
                    wrong
                }),
            ),
            (
                "an index changes its fields, another is removed",
                Box::new(|design| {
                    if let Some(index) = item_mut(design, "indexes", "ix_heading") {
                        index.insert(
                            "columns",
                            vec![doc! { "name": "heading", "order": "ASC" }, doc! { "name": "qty", "order": "DESC" }],
                        );
                    }
                    remove_item(design, "indexes", "ix_code_stage");
                }),
                Box::new(|now| {
                    let mut wrong = Wrong::new();
                    let found = names(now, "indexes");
                    want(
                        &mut wrong,
                        index_columns(now, "ix_heading") == ["heading", "qty"],
                        format!("ix_heading is (heading, qty) : {found:?}"),
                    );
                    want(
                        &mut wrong,
                        item(now, "indexes", "ix_code_stage").is_none(),
                        format!("ix_code_stage is gone : {found:?}"),
                    );
                    wrong
                }),
            ),
            (
                "a field becomes unique, another is no more",
                Box::new(|design| {
                    if let Some(qty) = column_mut(design, "qty") {
                        qty.insert("unique", true);
                    }
                    if let Some(code) = column_mut(design, "code") {
                        code.insert("unique", false);
                    }
                }),
                Box::new(|now| {
                    let mut wrong = Wrong::new();
                    want(&mut wrong, flag(now, "qty", "unique"), "qty is unique");
                    want(&mut wrong, !flag(now, "code", "unique"), "code is no more unique");
                    wrong
                }),
            ),
            (
                "a field is removed from the checks and from every document",
                Box::new(|design| remove_column(design, "tags")),
                Box::new(|now| {
                    let mut wrong = Wrong::new();
                    want(&mut wrong, column(now, "tags").is_none(), "tags is gone");
                    wrong
                }),
            ),
            (
                "the checks warn only, on the documents which met them, and fields of no design are taken",
                Box::new(|design| {
                    let mut options = design.get_document("options").cloned().unwrap_or_default();
                    options.insert("validationLevel", "moderate");
                    options.insert("validationAction", "warn");
                    options.insert("strict", false);
                    design.insert("options", options);
                }),
                Box::new(|now| {
                    let mut wrong = Wrong::new();
                    want(
                        &mut wrong,
                        option(now, "validationLevel") == Some(Bson::from("moderate")),
                        format!("moderate : {:?}", now.get("options")),
                    );
                    want(&mut wrong, option(now, "validationAction") == Some(Bson::from("warn")), "warn");
                    want(
                        &mut wrong,
                        option(now, "strict").is_none_or(|strict| strict == Bson::Boolean(false)),
                        "fields of no design are taken",
                    );
                    wrong
                }),
            ),
            (
                "the collection is described",
                Box::new(|design| {
                    design.insert("comment", "Stock items");
                }),
                Box::new(|now| {
                    let mut wrong = Wrong::new();
                    want(&mut wrong, now.get_str("comment").ok() == Some("Stock items"), "the description");
                    wrong
                }),
            ),
            (
                "the collection is renamed",
                Box::new(|design| {
                    design.insert("name", "stock");
                }),
                Box::new(|now| {
                    let mut wrong = Wrong::new();
                    want(&mut wrong, now.get_str("name").ok() == Some("stock"), "the collection is stock");
                    wrong
                }),
            ),
        ];

        let mut problems: Vec<String> = Vec::new();
        let mut now = read("items").await.design;
        for (what, change, check) in &steps {
            let collection = now.get_str("name").unwrap_or_default().to_owned();
            let mut new = now.clone();
            change(&mut new);
            let altered = am_ddl::alter::table(kind, &now, &new, &name);
            if am_ddl::has_errors(&altered.generated.issues) || altered.generated.statements.is_empty() {
                problems.push(format!("{what} : {:?} {:?}", altered.generated.issues, altered.generated.statements));
                continue;
            }
            let report = run_all(
                &mut session,
                &commands(&altered.generated.script),
                RunOptions { stop_on_error: true, atomic: false },
            )
            .await
            .expect("a report");
            if let Some(error) = report.first_error() {
                problems.push(format!("{what} : {error}\n{}", altered.generated.script));
                now = read(&collection).await.design;
                continue;
            }
            let renamed = new.get_str("name").unwrap_or_default().to_owned();
            let found = read(&renamed).await;
            if !found.found {
                problems.push(format!("{what} : the collection {renamed} is not there"));
                continue;
            }
            now = found.design;
            let again = am_ddl::alter::table(kind, &now, &now, &name);
            if !again.generated.statements.is_empty() || am_ddl::has_errors(&again.generated.issues) {
                problems.push(format!(
                    "{what} : the collection read back is not its own design : {:?} {:?}\n{now}",
                    again.generated.statements, again.generated.issues
                ));
            }
            for wrong in check(&now) {
                problems.push(format!("{what} : {wrong}\n{}", altered.generated.script));
            }
            let count = db.collection::<Document>(&renamed).count_documents(doc! {}).await.unwrap_or_default();
            if count != 3 {
                problems.push(format!("{what} : the documents stay : {count}"));
            }
        }
        let stock = db.collection::<Document>("stock");
        let first = stock.find_one(doc! { "code": "c1" }).await.ok().flatten().unwrap_or_default();
        if first.get_str("heading").ok() != Some("one") || first.contains_key("title") || first.contains_key("tags") {
            problems.push(format!("the documents keep their values under the new names : {first}"));
        }
        db.drop().await.expect("the database is removed");
        assert!(problems.is_empty(), "{} problems :\n\n{}", problems.len(), problems.join("\n\n"));
    }
}
