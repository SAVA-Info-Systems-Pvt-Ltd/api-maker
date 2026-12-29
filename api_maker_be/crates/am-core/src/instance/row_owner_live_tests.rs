//! Every API of a table whose settings say whose its rows are (`rowAccess: 'owner'`), on every kind of database : a person
//! reads, changes and removes their own rows only, and a row which names another owner becomes theirs or is refused. The
//! persons are rows of a table, with tokens as the login gives them.
//!
//! The tests need a MongoDB and a Redis (`AM_TEST_MONGODB`, `AM_TEST_REDIS`) and the servers they are about
//! (`AM_TEST_MYSQL`, `AM_TEST_MARIADB`, `AM_TEST_PERCONA`, `AM_TEST_TIDB`, `AM_TEST_POSTGRESQL`) : one which is not named
//! is not tested.

use std::collections::HashMap;
use std::sync::Arc;

use am_value::js::value::to_text;
use bson::oid::ObjectId;
use bson::{Bson, Document, bson, doc};

use crate::app::{App, collection};
use crate::consts::{InstanceApi, InstanceApiKind as K, header, path, text};
use crate::error::Outcome;
use crate::request::ApiRequest;
use crate::system::SystemApi;

/// What a column of a table of the tests holds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Of {
    Key,
    Id,
    Text,
    Number,
}

/// The tables : the persons, orders each of one person, tickets each of one person, the messages of the tickets, with who
/// wrote them.
const TABLES: [(&str, &[(&str, Of)]); 4] = [
    ("people", &[("id", Of::Key), ("email", Of::Text), ("password", Of::Text), ("user_type", Of::Text)]),
    ("orders", &[("id", Of::Key), ("customer_id", Of::Id), ("total", Of::Number), ("status", Of::Text)]),
    ("tickets", &[("id", Of::Key), ("user_id", Of::Id), ("title", Of::Text)]),
    ("ticket_messages", &[("id", Of::Key), ("ticket_id", Of::Id), ("user_id", Of::Id), ("words", Of::Text)]),
];
/// Who refers to whom.
const REFERS: [(&str, &str, &str); 4] = [
    ("orders", "customer_id", "people"),
    ("tickets", "user_id", "people"),
    ("ticket_messages", "ticket_id", "tickets"),
    ("ticket_messages", "user_id", "people"),
];

pub(crate) struct Site {
    pub(crate) app: Arc<App>,
    _root: tempfile::TempDir,
    pub(crate) account: ObjectId,
    pub(crate) kind: &'static str,
    pub(crate) database: String,
    /// The instance which works in the database, and the one for the whole server.
    pub(super) instance: Arc<Document>,
    pub(super) whole: Arc<Document>,
    removes: Vec<String>,
    pub(crate) app_token: String,
    tokens: HashMap<&'static str, String>,
    /// What went wrong.
    pub(super) wrong: Vec<String>,
}

/// An answer : its status, its data, what it says.
pub(super) struct Said {
    pub(super) status: i64,
    pub(super) data: Bson,
    pub(super) message: String,
}

impl Said {
    /// What the envelope of an API says.
    pub(super) fn of(envelope: &Document) -> Self {
        let status = envelope.get("statusCode").and_then(am_value::js::value::as_number).unwrap_or(0.0);
        let errors = envelope.get("errors").map(am_value::json::to_string).unwrap_or_default();
        #[expect(clippy::cast_possible_truncation, reason = "a status")]
        Self { status: status as i64, data: envelope.get("data").cloned().unwrap_or(Bson::Null), message: errors }
    }
}

/// Rows as they arrive.
#[derive(Default)]
struct Taken(parking_lot::Mutex<Vec<Bson>>);

impl crate::instance::stream::Rows for Taken {
    fn take<'a>(&'a self, rows: Vec<Bson>) -> futures_util::future::BoxFuture<'a, Outcome<()>> {
        Box::pin(async move {
            self.0.lock().extend(rows);
            Ok(())
        })
    }
}

impl Site {
    pub(super) fn is_mongo(&self) -> bool {
        self.kind == "MONGO_DB"
    }

    pub(crate) fn key(&self) -> &'static str {
        if self.is_mongo() { "_id" } else { "id" }
    }

    /// The id of a row, as a text.
    pub(crate) fn id(&self, number: u8) -> String {
        if self.is_mongo() { format!("65a0000000000000000000{number:02x}") } else { number.to_string() }
    }

    /// The name of a table in the settings.
    pub(crate) fn table(&self, name: &str) -> String {
        match self.kind {
            "POSTGRE_SQL_DB" => format!("public.{name}"),
            _ => name.to_owned(),
        }
    }

    /// (No database here writes its names in capitals.)
    #[expect(clippy::unused_self, reason = "the tests of both editions are the same")]
    pub(super) fn quoted(&self, name: &str) -> String {
        name.to_owned()
    }

    pub(super) async fn run(&self, instance: &Arc<Document>, statement: &str) {
        let ran = self.ran(instance, statement).await;
        ran.unwrap_or_else(|thrown| panic!("{} : {statement} : {thrown:?}", self.kind));
    }

    /// The rows a statement gives.
    pub(super) async fn told(&self, statement: &str) -> Vec<Document> {
        let told = self.answered(&self.instance, statement).await;
        let told = told.unwrap_or_else(|thrown| panic!("{} : {statement} : {thrown:?}", self.kind));
        told.as_array().into_iter().flatten().filter_map(Bson::as_document).cloned().collect()
    }

    /// Runs a statement, or says how the database refuses it.
    pub(super) async fn ran(&self, instance: &Arc<Document>, statement: &str) -> Outcome<()> {
        self.answered(instance, statement).await.map(drop)
    }

    /// What a statement gives, or how the database refuses it.
    async fn answered(&self, instance: &Arc<Document>, statement: &str) -> Outcome<Bson> {
        let user = self
            .app
            .find_one(collection::USERS, doc! { "_id": self.account })
            .await
            .expect("read")
            .expect("the account");
        let database = if Arc::ptr_eq(instance, &self.whole) { "" } else { self.database.as_str() };
        let reached = crate::sites::instances::reach(&self.app, &user, Arc::clone(instance), &self.database, "").await;
        let (am, engine) = reached.expect("the database of the test");
        engine.run_plain(&self.app, &am, database, &Bson::String(statement.to_owned())).await
    }

    pub(crate) async fn store(&self, collection: &str, documents: Vec<Document>) {
        self.app.meta.database().collection::<Document>(collection).insert_many(documents).await.expect("stored");
        self.app.meta.cache().invalidate(collection);
    }

    pub(crate) async fn open(name: &str, kind: &'static str, variable: &str) -> Option<Self> {
        let server = std::env::var(variable).ok()?;
        let redis = std::env::var("AM_TEST_REDIS").ok()?;
        let (host, port) = redis.split_once(':')?;
        let nodes = format!(r#"{{nodes: [{{port: {port}, host: "{host}", pass: ""}}]}}"#);
        let (app, root) = crate::testing::installation_with(name, &[("am__redisExternal", nodes.as_str())]).await?;
        let database = format!("am_{name}_{}", std::process::id());
        let at_database = |database: &str| {
            let (before, _) =
                server.rsplit_once('/').filter(|(before, _)| !before.ends_with('/')).unwrap_or((server.as_str(), ""));
            format!("{before}/{database}")
        };
        let scheme = |server: &str| {
            if kind == "MARIA_DB" { server.replacen("mysql://", "mariadb://", 1) } else { server.to_owned() }
        };
        let (whole, own, makes, removes) = match kind {
            "MONGO_DB" => (
                doc! { "connectionStringForTesting": &server },
                doc! { "connectionStringForTesting": &server },
                Vec::new(),
                Vec::new(),
            ),
            "MYSQL_DB" | "MARIA_DB" => (
                doc! { "connectionStringForTesting": scheme(&server) },
                doc! { "connectionStringForTesting": scheme(&at_database(&database)) },
                vec![format!("CREATE DATABASE `{database}`")],
                vec![format!("DROP DATABASE IF EXISTS `{database}`")],
            ),
            _ => (
                doc! { "connectionStringForTesting": &server },
                doc! { "connectionStringForTesting": at_database(&database) },
                vec![format!("CREATE DATABASE {database}")],
                vec![format!("DROP DATABASE IF EXISTS {database} WITH (FORCE)")],
            ),
        };
        let account = ObjectId::new();
        let instance = |named: &str, reached: Document| {
            let mut instance =
                doc! { "_id": ObjectId::new(), "user": account, "active": true, "name": named, "type": kind };
            instance.extend(reached);
            Arc::new(instance)
        };
        let mut site = Self {
            app,
            _root: root,
            account,
            kind,
            database,
            instance: instance("db", own),
            whole: instance("server", whole),
            removes,
            app_token: String::new(),
            tokens: HashMap::new(),
            wrong: Vec::new(),
        };
        let user = doc! {
            "_id": account, "name": name, "apiPath": "shop", "email": format!("{name}@owner.test"), "userType": "ADMIN", "active": true,
        };
        site.store(collection::USERS, vec![user]).await;
        // The tokens of the persons are signed with it.
        let keys = am_crypto::fixed_iv::encrypt("{}", crate::testing::DB_KEY).expect("a key of the right length");
        let secret = doc! { "_id": ObjectId::new(), "user": account, "name": "Default", "isDefault": true, "active": true, "keys": keys };
        site.store(collection::SECRETS, vec![secret]).await;
        site.store(collection::INSTANCES, vec![Document::clone(&site.whole), Document::clone(&site.instance)]).await;
        for statement in &makes {
            site.run(&site.whole, statement).await;
        }
        site.tables().await;
        site.permissions().await;
        Some(site)
    }

    /// The tables with their schemas, and the rows of the start.
    async fn tables(&self) {
        let mut schemas = Vec::new();
        for (table, columns) in TABLES {
            if !self.is_mongo() {
                let columns: Vec<String> = columns
                    .iter()
                    .map(|(name, of)| {
                        let kind = if *of == Of::Text { "VARCHAR(80)" } else { "INT" };
                        format!("{name} {kind}{}", if *of == Of::Key { " PRIMARY KEY" } else { "" })
                    })
                    .collect();
                self.run(&self.instance, &format!("CREATE TABLE {table} ({})", columns.join(", "))).await;
            }
            let mut properties = Document::new();
            for (name, of) in columns {
                let id = if self.is_mongo() { "objectId" } else { "number" };
                let mut property = match of {
                    Of::Key => doc! { "__type": id, "isPrimaryKey": true },
                    Of::Id => doc! { "__type": id },
                    Of::Text => doc! { "__type": "string" },
                    Of::Number => doc! { "__type": "number" },
                };
                if let Some((.., target)) = REFERS.iter().find(|(of, column, _)| of == &table && column == name) {
                    property.insert(if self.is_mongo() { "collection" } else { "table" }, self.table(target));
                }
                properties.insert(if *of == Of::Key { self.key() } else { name }, property);
            }
            schemas.push(doc! {
                "user": self.account, "active": true, "instanceName": "db", "databaseName": &self.database,
                "collectionName": self.table(table), "properties": properties, "calculated": { "primaryKey": self.key() },
            });
        }
        self.store(collection::SCHEMAS, schemas).await;
        self.fill().await;
    }

    /// The rows of the start, in the place of what is there. A number after `#` is the id of a row.
    async fn fill(&self) {
        let rows: [(&str, Vec<[&str; 4]>); 4] = [
            (
                "people",
                vec![["#1", "diya", "pw", "CUSTOMER"], ["#2", "kabir", "pw", "CUSTOMER"], ["#3", "root", "pw", "ROOT"]],
            ),
            ("orders", vec![["#1", "#1", "5", "open"], ["#2", "#1", "6", "open"], ["#3", "#2", "7", "open"]]),
            ("tickets", vec![["#1", "#1", "one", ""], ["#2", "#2", "two", ""]]),
            (
                "ticket_messages",
                vec![["#1", "#1", "#1", "hello"], ["#2", "#1", "#3", "yes"], ["#3", "#2", "#2", "secret"]],
            ),
        ];
        for (table, rows) in rows {
            let columns = TABLES.iter().find(|(name, _)| *name == table).expect("a table").1;
            if self.is_mongo() {
                let stored =
                    crate::testing::mongodb_of_instances().await.database(&self.database).collection::<Document>(table);
                stored.delete_many(doc! {}).await.expect("emptied");
                let rows = rows.iter().map(|row| {
                    let value = |given: &str, of: Of| match (given.strip_prefix('#'), of) {
                        (Some(number), _) => Bson::ObjectId(
                            ObjectId::parse_str(self.id(number.parse().expect("a number"))).expect("an id"),
                        ),
                        (None, Of::Number) => Bson::Int32(given.parse().expect("a number")),
                        _ => Bson::from(given),
                    };
                    columns
                        .iter()
                        .zip(row)
                        .map(|((name, of), given)| {
                            (if *of == Of::Key { "_id".to_owned() } else { (*name).to_owned() }, value(given, *of))
                        })
                        .collect::<Document>()
                });
                stored.insert_many(rows.collect::<Vec<_>>()).await.expect("the rows");
                continue;
            }
            self.run(&self.instance, &format!("DELETE FROM {table}")).await;
            for row in rows {
                let names: Vec<String> = columns.iter().map(|(name, _)| (*name).to_owned()).collect();
                let values: Vec<String> =
                    columns
                        .iter()
                        .zip(row)
                        .map(|((_, of), given)| {
                            if *of == Of::Text {
                                format!("'{given}'")
                            } else {
                                given.trim_start_matches('#').to_owned()
                            }
                        })
                        .collect();
                let statement = format!("INSERT INTO {table} ({}) VALUES ({})", names.join(", "), values.join(", "));
                self.run(&self.instance, &statement).await;
            }
        }
        self.app.answers.remove(&format!("AM:temp:user:{}:*", self.account.to_hex())).await;
    }

    /// An API user which may call everything, the provider of the persons, and the settings which say whose the rows are.
    async fn permissions(&mut self) {
        let group = doc! { "user": self.account, "active": true, "name": "all", "apisRegex": { "allInstances": true }, "queryParams": {} };
        self.store(collection::GROUPS, vec![group]).await;
        let api_user = doc! {
            "_id": ObjectId::new(), "guid": "app", "user": self.account, "active": true, "name": "app", "username": "app", "apiPath": "shop",
            "groupNames": ["all"], "apiUserPasswordChangedAt": bson::DateTime::now(),
        };
        self.store(collection::API_USERS, vec![api_user.clone()]).await;
        self.app_token =
            crate::system::token::for_api_user(&self.app, &api_user).await.expect("signed").expect("a token");
        let provider = doc! {
            "_id": ObjectId::new(), "user": self.account, "active": true, "name": "people_token", "generatorType": "DB_TOKEN_GENERATOR",
            "instance": "db", "database": &self.database, "collection": self.table("people"), "usernameColumn": "email",
            "passwordColumn": "password", "select": format!("{},user_type", self.key()), "expiresInSeconds": 3600,
        };
        self.store(collection::AUTH_PROVIDERS, vec![provider]).await;
        let identity = format!("authAMDB.{}", self.key());
        let everybody = doc! { "field": "authAMDB.user_type", "values": ["ROOT"] };
        let of = |table: &str, owner: Document| {
            let mut owner = owner;
            owner.insert("identity", &identity);
            owner.insert("everybody", everybody.clone());
            doc! {
                "user": self.account, "active": true, "name": table, "instanceName": "db", "databaseName": &self.database,
                "collectionName": self.table(table), "apiId": text::COLLECTION_SETTINGS, "authProviders": ["people_token"],
                "enableCaching": true, "rowAccess": "owner", "rowOwner": owner,
            }
        };
        let through = doc! { "column": "ticket_id", "table": self.table("tickets"), "ownerColumn": "user_id" };
        let settings = vec![
            of("orders", doc! { "column": "customer_id" }),
            of("tickets", doc! { "column": "user_id" }),
            of("ticket_messages", doc! { "through": through, "authorColumn": "user_id" }),
        ];
        self.store(collection::INSTANCE_API_SETTINGS, settings).await;
        for person in ["diya", "kabir", "root"] {
            let request = ApiRequest {
                method: "POST".to_owned(),
                url: format!("/api/system-api/shop{}", SystemApi::GetToken.path()),
                params: doc! { "apiPath": "shop" },
                body: bson!({ "name": "people_token", "u": person, "p": "pw" }),
                request_id: uuid::Uuid::new_v4().to_string(),
                remote_ip: "127.0.0.1".to_owned(),
                ..ApiRequest::default()
            };
            let given = crate::system::call(&self.app, request, SystemApi::GetToken).await.expect("an answer");
            let crate::instance::Given::Envelope(envelope) = given else { panic!("a token") };
            let token = envelope.get_document("data").ok().and_then(|data| data.get_str("token").ok());
            self.tokens.insert(person, token.unwrap_or_else(|| panic!("{} : {envelope}", self.kind)).to_owned());
        }
    }

    /// The token of a person, as the login gave it.
    pub(crate) fn token_of(&self, person: &str) -> &str {
        self.tokens.get(person).map_or("", String::as_str)
    }

    pub(crate) fn request(
        &self,
        person: &str,
        table: &str,
        api: InstanceApi,
        more: (Option<u8>, Document, Bson),
    ) -> ApiRequest {
        let (id, query, body) = more;
        let mut headers = doc! { header::AUTHORIZATION_AM: &self.app_token };
        if let Some(token) = self.tokens.get(person) {
            headers.insert(header::AUTHORIZATION_AM_USER, token);
        }
        let family = if api.schema { path::SCHEMA } else { path::GEN };
        let mut params = doc! {
            "apiPath": "shop", "instanceName": "db", "database": &self.database, "collection": self.table(table), "field": "customer_id",
        };
        if let Some(id) = id {
            params.extend(doc! { "id": self.id(id), "primaryKey": self.key() });
        }
        ApiRequest {
            method: "POST".to_owned(),
            url: format!("{family}/shop/db/{}/{table}/{:?}", self.database, api.kind),
            headers,
            params,
            query: Bson::Document(query),
            body,
            request_id: uuid::Uuid::new_v4().to_string(),
            remote_ip: "127.0.0.1".to_owned(),
            ..ApiRequest::default()
        }
    }

    pub(super) async fn ask(
        &self,
        person: &str,
        table: &str,
        api: InstanceApi,
        more: (Option<u8>, Document, Bson),
    ) -> Said {
        self.sent(self.request(person, table, api, more), api).await
    }

    /// What an API answers to a request.
    pub(super) async fn sent(&self, request: ApiRequest, api: InstanceApi) -> Said {
        if matches!(api.kind, K::GetAllStream | K::QueryStream) {
            let taken = Taken::default();
            let ran = Box::pin(crate::instance::stream_from_code(&self.app, request, api, &taken)).await;
            let rows = std::mem::take(&mut *taken.0.lock());
            return match ran {
                Ok(()) => Said { status: 200, data: Bson::Array(rows), message: String::new() },
                Err(thrown) => Said { status: 500, data: Bson::Null, message: format!("{thrown:?}") },
            };
        }
        let envelope = Box::pin(crate::instance::call(&self.app, request, api)).await;
        let envelope = envelope.unwrap_or_else(|thrown| panic!("{} {api:?} : {thrown:?}", self.kind));
        Said::of(&envelope)
    }

    /// The ids of the rows of an answer, as the numbers they are made of.
    pub(crate) fn ids(&self, data: &Bson) -> Vec<u8> {
        let of = |row: &Bson| {
            let id = to_text(row.as_document()?.get(self.key())?);
            (0..=60).find(|number| self.id(*number) == id)
        };
        let mut ids: Vec<u8> = match data {
            Bson::Array(rows) => rows.iter().filter_map(of).collect(),
            Bson::Document(_) => of(data).into_iter().collect(),
            _ => Vec::new(),
        };
        ids.sort_unstable();
        ids
    }

    pub(super) fn check(&mut self, what: &str, is_right: bool, said: &str) {
        if !is_right {
            self.wrong.push(format!("{} : {what} : {said}", self.kind));
        }
    }

    /// Asks for rows, which have to be these.
    async fn gives(
        &mut self,
        what: &str,
        person: &str,
        table: &str,
        api: InstanceApi,
        more: (Option<u8>, Document, Bson),
        wanted: &[u8],
    ) {
        // Twice : the second answer may be a kept one.
        for _ in 0..2 {
            let said = self.ask(person, table, api, more.clone()).await;
            let ids = self.ids(&said.data);
            let shown = format!("{ids:?}, not {wanted:?} : {} {} {}", said.status, said.data, said.message);
            self.check(what, ids == wanted && said.status < 300, &shown);
        }
    }

    /// Every row of a table, as the person who sees all of them is answered : its id and the text of a column.
    pub(super) async fn all(&self, table: &str, column: &str) -> Vec<(u8, String)> {
        let api = InstanceApi { kind: K::Query, schema: true };
        let mut said = self.ask("root", table, api, (None, doc! {}, bson!({ "find": {}, "limit": 100 }))).await;
        let mut rows: Vec<(u8, String)> = said
            .data
            .as_array_mut()
            .map(std::mem::take)
            .unwrap_or_default()
            .iter()
            .filter_map(|row| {
                Some((*self.ids(row).first()?, row.as_document()?.get(column).map(to_text).unwrap_or_default()))
            })
            .collect();
        rows.sort_unstable();
        rows
    }

    /// What a column of a row holds now.
    pub(super) async fn held(&self, table: &str, id: u8, column: &str) -> Option<String> {
        self.all(table, column).await.into_iter().find(|(known, _)| *known == id).map(|(_, held)| held)
    }

    /// The account as one which described none of its tables : no schemas and no settings. The database says by a foreign key
    /// whose the orders are, and the group reaches this database only.
    pub(crate) async fn without_schemas(&self) {
        let of = |name: &str| self.app.meta.database().collection::<Document>(name);
        for name in [collection::SCHEMAS, collection::INSTANCE_API_SETTINGS] {
            of(name).delete_many(doc! { "user": self.account }).await.expect("forgotten");
            self.app.meta.cache().invalidate(name);
        }
        of(collection::INSTANCES)
            .delete_one(doc! { "user": self.account, "name": "server" })
            .await
            .expect("one instance");
        let reaches = doc! {
            "apisRegex": { "allCollections": true, "allInstanceApis": true, "allFields": true },
            "queryParams": { "instanceNames": ["db"], "databaseNames": [format!("db:{}", self.database)] },
        };
        of(collection::GROUPS)
            .update_one(doc! { "user": self.account }, doc! { "$set": reaches })
            .await
            .expect("one database");
        for name in [collection::INSTANCES, collection::GROUPS] {
            self.app.meta.cache().invalidate(name);
        }
        // Everybody signs in, as the settings of the database ask for it.
        let settings = doc! {
            "user": self.account, "active": true, "name": "database", "instanceName": "db", "databaseName": &self.database,
            "collectionName": text::DATABASE_SETTINGS, "apiId": text::DATABASE_SETTINGS, "authProviders": ["people_token"],
            "apiAccessType": "TOKEN_ACCESS",
        };
        self.store(collection::INSTANCE_API_SETTINGS, vec![settings]).await;
        let statement =
            "ALTER TABLE orders ADD CONSTRAINT of_customer FOREIGN KEY (customer_id) REFERENCES people (id)";
        self.run(&self.instance, statement).await;
    }

    /// Lets the instance of the site sign in as somebody who may read its database and not open another one of the server, which
    /// comes first by its name. Gives the name of that one. (PostgreSQL : the others show nobody what is closed.)
    pub(crate) async fn reads_beside_a_closed_database(&mut self) -> String {
        let (login, password) = (format!("am_reader_{}", std::process::id()), "Reader_2026");
        let closed = format!("am_0_closed_{}", std::process::id());
        let of_server = [
            format!("CREATE DATABASE {closed}"),
            format!("REVOKE CONNECT ON DATABASE {closed} FROM PUBLIC"),
            format!("CREATE ROLE {login} LOGIN PASSWORD '{password}'"),
        ];
        let of_database = [format!("GRANT SELECT ON ALL TABLES IN SCHEMA public TO {login}")];
        let gone = [format!("DROP DATABASE {closed}"), format!("DROP ROLE {login}")];
        for statement in &of_server {
            self.run(&self.whole, statement).await;
        }
        for statement in &of_database {
            self.run(&self.instance, statement).await;
        }
        // (The database of the site goes before them, with what the login was given in it.)
        self.removes.extend(gone);
        let own = self.instance.get_str("connectionStringForTesting").expect("a connection string");
        let (scheme, address) = own.split_once("://").expect("an URL");
        let as_reader = format!("{scheme}://{login}:{password}@{}", address.split_once('@').expect("a login").1);
        let instances = self.app.meta.database().collection::<Document>(collection::INSTANCES);
        let changed = doc! { "$set": { "connectionStringForTesting": as_reader } };
        instances.update_one(doc! { "user": self.account, "name": "db" }, changed).await.expect("another login");
        self.app.meta.cache().invalidate(collection::INSTANCES);
        closed
    }

    /// More statements which run once the database of the site is gone.
    pub(super) fn removes_after(&mut self, statements: Vec<String>) {
        self.removes.extend(statements);
    }

    pub(crate) async fn close(self) {
        self.app.engines.retire();
        if self.is_mongo() {
            let _ = crate::testing::mongodb_of_instances().await.database(&self.database).drop().await;
        }
        for statement in &self.removes {
            self.run(&self.whole, statement).await;
        }
        crate::testing::drop_database(&self.app).await;
    }
}

pub(super) const fn api(kind: K) -> InstanceApi {
    InstanceApi { kind, schema: true }
}

/// Every API which reads : the rows of the person, whatever filter it sends.
async fn reads(site: &mut Site) {
    let none = || (None, Document::new(), Bson::Undefined);
    let kabir = site.id(2);
    for kind in [K::GetAll, K::GetAllStream] {
        site.gives("get all", "diya", "orders", api(kind), none(), &[1, 2]).await;
        let find = |find: Bson| (None, doc! { "find": am_value::json::to_string(&find) }, Bson::Undefined);
        site.gives("get all, filtered", "diya", "orders", api(kind), find(bson!({ "total": 6 })), &[2]).await;
        site.gives("get all of another", "diya", "orders", api(kind), find(bson!({ "customer_id": &kabir })), &[])
            .await;
        site.gives("get all, kabir", "kabir", "orders", api(kind), none(), &[3]).await;
        site.gives("get all, everybody", "root", "orders", api(kind), none(), &[1, 2, 3]).await;
        site.gives("get all through", "diya", "ticket_messages", api(kind), none(), &[1, 2]).await;
        site.gives("get all through, kabir", "kabir", "ticket_messages", api(kind), none(), &[3]).await;
    }
    for (id, wanted) in [(1_u8, &[1_u8][..]), (3, &[])] {
        site.gives("get by id", "diya", "orders", api(K::GetById), (Some(id), doc! {}, Bson::Undefined), wanted).await;
        site.gives(
            "get by id through",
            "diya",
            "ticket_messages",
            api(K::GetById),
            (Some(id), doc! {}, Bson::Undefined),
            wanted,
        )
        .await;
    }
    for kind in [K::Query, K::QueryStream] {
        let body = |body: Bson| (None, Document::new(), body);
        site.gives("query", "diya", "orders", api(kind), body(bson!({})), &[1, 2]).await;
        site.gives(
            "query of another",
            "diya",
            "orders",
            api(kind),
            body(bson!({ "find": { "customer_id": &kabir } })),
            &[],
        )
        .await;
        let either = bson!({ "find": { "$or": [{ "customer_id": &kabir }, { "total": { "$gt": 0 } }] } });
        site.gives("query with $or", "diya", "orders", api(kind), body(either), &[1, 2]).await;
        site.gives("query through", "diya", "ticket_messages", api(kind), body(bson!({ "find": {} })), &[1, 2]).await;
        // A condition on another table is asked of that table as the person.
        let join = |title: &str| bson!({ "find": { "ticket_id": { "title": title } } });
        site.gives("join", "diya", "ticket_messages", api(kind), body(join("one")), &[1, 2]).await;
        site.gives("join to a row of another", "diya", "ticket_messages", api(kind), body(join("two")), &[]).await;
    }
    for (table, find, wanted) in [
        ("orders", bson!({}), "2"),
        ("orders", bson!({ "customer_id": &kabir }), "0"),
        ("ticket_messages", bson!({ "words": "yes" }), "1"),
        ("ticket_messages", bson!({ "words": "secret" }), "0"),
    ] {
        for body in [bson!({ "find": find.clone() })] {
            let said = site.ask("diya", table, api(K::Count), (None, doc! {}, body)).await;
            site.check(
                "count",
                to_text(&said.data) == wanted,
                &format!("{} {} {}", said.status, said.data, said.message),
            );
        }
    }
    let said = site.ask("diya", "orders", api(K::Count), (None, doc! {}, Bson::Undefined)).await;
    site.check("count without a filter", to_text(&said.data) == "2", &format!("{} {}", said.data, said.message));
    for kind in [K::Distinct, K::DistinctQuery] {
        let said = site.ask("diya", "orders", api(kind), (None, doc! {}, bson!({ "find": {} }))).await;
        let whose: Vec<String> = said
            .data
            .as_array()
            .map(|rows| {
                rows.iter()
                    .map(|row| {
                        row.as_document().and_then(|row| row.get("customer_id")).map_or_else(|| to_text(row), to_text)
                    })
                    .collect()
            })
            .unwrap_or_default();
        site.check(
            "distinct",
            whose == [site.id(1)],
            &format!("{whose:?} : {} {} {}", said.status, said.data, said.message),
        );
    }
    // The rows a `deep` brings are the ones the person may read : the author of a message is a row of `people`, which says
    // nothing of an owner ; the ticket is one of theirs.
    let deep =
        bson!({ "find": {}, "deep": [{ "s_key": "ticket_id", "t_col": site.table("tickets"), "t_key": site.key() }] });
    let said = site.ask("diya", "ticket_messages", api(K::Query), (None, doc! {}, deep)).await;
    let text = am_value::json::to_string(&said.data);
    site.check("deep", text.contains("\"one\"") && !text.contains("\"two\""), &text);
    // Without the token of a person nothing is answered.
    let said = site.ask("nobody", "orders", api(K::GetAll), none()).await;
    site.check("without a person", said.status == 401, &format!("{} {}", said.status, said.message));
}

/// Every API which writes : a row of another person is not changed, and none is made for one.
async fn writes(site: &mut Site) {
    let (diya, kabir) = (site.id(1), site.id(2));
    let body = |id: u8, body: Bson| (Some(id), Document::new(), body);
    let update = api(K::UpdateById);
    let said = site.ask("diya", "orders", update, body(1, bson!({ "status": "paid", "customer_id": &kabir }))).await;
    let held = (site.held("orders", 1, "status").await, site.held("orders", 1, "customer_id").await);
    site.check(
        "update by id",
        held == (Some("paid".to_owned()), Some(diya.clone())),
        &format!("{held:?} {} {}", said.status, said.message),
    );
    let said = site.ask("diya", "orders", update, body(3, bson!({ "status": "hers" }))).await;
    let held = site.held("orders", 3, "status").await;
    site.check(
        "update by id of another",
        held.as_deref() == Some("open"),
        &format!("{held:?} {} {}", said.status, said.data),
    );

    let many = |find: Bson, data: Bson| (None, Document::new(), bson!({ "find": find, "updateData": data }));
    let said = site
        .ask(
            "diya",
            "orders",
            api(K::UpdateMany),
            many(bson!({ "total": { "$gt": 0 } }), bson!({ "status": "many", "customer_id": &kabir })),
        )
        .await;
    let all = (site.all("orders", "status").await, site.all("orders", "customer_id").await);
    let wanted = (
        vec![(1, "many".to_owned()), (2, "many".to_owned()), (3, "open".to_owned())],
        vec![(1, diya.clone()), (2, diya.clone()), (3, kabir.clone())],
    );
    site.check("update many", all == wanted, &format!("{all:?} {} {}", said.status, said.message));

    let row = |id: u8, more: Document, site: &Site| {
        let mut row = doc! { site.key(): site.id(id) };
        row.extend(more);
        Bson::Document(row)
    };
    let save = |body: Bson| (None, Document::new(), body);
    let one = row(10, doc! { "customer_id": &kabir, "total": 1, "status": "new" }, site);
    let said = site.ask("diya", "orders", api(K::BulkInsert), save(one)).await;
    let held = site.held("orders", 10, "customer_id").await;
    site.check(
        "save of a row for another",
        held.as_deref() == Some(&diya),
        &format!("{held:?} {} {}", said.status, said.message),
    );
    let two = bson!([row(11, doc! { "total": 1 }, site), row(12, doc! { "customer_id": &kabir, "total": 2 }, site)]);
    let said = site.ask("diya", "orders", api(K::BulkInsert), save(two)).await;
    let held = (site.held("orders", 11, "customer_id").await, site.held("orders", 12, "customer_id").await);
    site.check(
        "save of rows",
        held == (Some(diya.clone()), Some(diya.clone())),
        &format!("{held:?} {} {}", said.status, said.message),
    );
    let one = row(13, doc! { "customer_id": &kabir, "total": 3 }, site);
    let said = site.ask("diya", "orders", api(K::MasterSave), save(one)).await;
    let held = site.held("orders", 13, "customer_id").await;
    site.check(
        "master save of a new row",
        held.as_deref() == Some(&diya),
        &format!("{held:?} {} {}", said.status, said.message),
    );
    let one = row(3, doc! { "status": "hers", "total": 3 }, site);
    let said = site.ask("diya", "orders", api(K::MasterSave), save(one)).await;
    let held = (site.held("orders", 3, "status").await, site.held("orders", 3, "customer_id").await);
    site.check(
        "master save of a row of another",
        held == (Some("open".to_owned()), Some(kabir.clone())),
        &format!("{held:?} {} {}", said.status, said.message),
    );

    let said = site.ask("diya", "orders", api(K::DeleteById), body(3, Bson::Undefined)).await;
    let is_there = site.held("orders", 3, "status").await.is_some();
    site.check("removal by id of a row of another", is_there, &format!("{} {}", said.status, said.message));
    let said = site.ask("diya", "orders", api(K::DeleteById), body(13, Bson::Undefined)).await;
    let is_there = site.held("orders", 13, "status").await.is_some();
    site.check("removal by id", !is_there, &format!("{} {}", said.status, said.message));
    let said = site.ask("diya", "orders", api(K::QueryDelete), save(bson!({ "find": {} }))).await;
    let left = site.all("orders", "status").await.len();
    site.check(
        "removal without a filter",
        left == 6 && said.status >= 400,
        &format!("{left} left, {} {}", said.status, said.message),
    );
    let said =
        site.ask("diya", "orders", api(K::QueryDelete), save(bson!({ "find": { "total": { "$gt": 0 } } }))).await;
    let left = site.all("orders", "customer_id").await;
    site.check(
        "removal by a query",
        left == [(3, kabir.clone())],
        &format!("{left:?} {} {}", said.status, said.message),
    );

    // The messages of the tickets of a person : written into their own tickets, in their own name.
    let message = |id: u8, ticket: Option<u8>, by: &str, site: &Site| {
        let mut more = doc! { "user_id": by, "words": "hi" };
        if let Some(ticket) = ticket {
            more.insert("ticket_id", site.id(ticket));
        }
        save(row(id, more, site))
    };
    let said = site.ask("diya", "ticket_messages", api(K::BulkInsert), message(10, Some(1), &kabir, site)).await;
    let held = site.held("ticket_messages", 10, "user_id").await;
    site.check(
        "a message in the name of another",
        held.as_deref() == Some(&diya),
        &format!("{held:?} {} {}", said.status, said.message),
    );
    for (id, ticket, what) in
        [(11, Some(2), "a message to the ticket of another"), (12, None, "a message to no ticket")]
    {
        for kind in [K::BulkInsert, K::MasterSave] {
            let said = site.ask("diya", "ticket_messages", api(kind), message(id, ticket, &diya, site)).await;
            let is_there = site.held("ticket_messages", id, "words").await.is_some();
            site.check(what, !is_there && said.status == 403, &format!("{is_there} {} {}", said.status, said.message));
        }
    }
    let said = site.ask("diya", "ticket_messages", update, body(1, bson!({ "ticket_id": site.id(2) }))).await;
    let held = site.held("ticket_messages", 1, "ticket_id").await;
    site.check(
        "a message moved to the ticket of another",
        held.as_deref() == Some(&diya) && said.status == 403,
        &format!("{held:?} {} {}", said.status, said.message),
    );
    let said =
        site.ask("diya", "ticket_messages", update, body(2, bson!({ "words": "read", "ticket_id": site.id(1) }))).await;
    let held = site.held("ticket_messages", 2, "words").await;
    site.check(
        "a message of a ticket of theirs",
        held.as_deref() == Some("read"),
        &format!("{held:?} {} {}", said.status, said.message),
    );
    let said = site
        .ask(
            "diya",
            "ticket_messages",
            api(K::UpdateMany),
            many(bson!({ "words": { "$ne": "" } }), bson!({ "ticket_id": site.id(2) })),
        )
        .await;
    site.check(
        "messages moved to the ticket of another",
        said.status == 403,
        &format!("{} {}", said.status, said.message),
    );
    let said = site.ask("diya", "ticket_messages", api(K::DeleteById), body(3, Bson::Undefined)).await;
    let is_there = site.held("ticket_messages", 3, "words").await.is_some();
    site.check("removal of a message of another", is_there, &format!("{} {}", said.status, said.message));
    // The ticket which was given to another person takes its messages with it, also out of what was kept.
    site.gives(
        "the messages before",
        "diya",
        "ticket_messages",
        api(K::GetAll),
        (None, doc! {}, Bson::Undefined),
        &[1, 2, 10],
    )
    .await;
    let said = site.ask("root", "tickets", update, body(1, bson!({ "user_id": &kabir }))).await;
    site.check(
        "a ticket given to another by the one who may",
        said.status == 200,
        &format!("{} {}", said.status, said.message),
    );
    site.gives("the messages after", "diya", "ticket_messages", api(K::GetAll), (None, doc! {}, Bson::Undefined), &[])
        .await;
}

/// The column which says whose a row is, in every spelling a database takes for it : a row stays the person's, and nobody gets
/// one put into theirs. The APIs without a schema send the names as they came.
async fn spellings(site: &mut Site) {
    site.fill().await;
    let (diya, kabir) = (site.id(1), site.id(2));
    let gen_api = |kind: K| InstanceApi { kind, schema: false };
    let names =
        ["CUSTOMER_ID", "Customer_Id", "cu\u{17f}tomer_id", "\u{ff43}ustomer_id", "customer_id ", "customer\u{ad}_id"];
    for (at, name) in names.into_iter().enumerate() {
        for of in [api, gen_api as fn(K) -> InstanceApi] {
            let given = (Some(1), Document::new(), bson!({ name: &kabir, "total": 5 }));
            let said = site.ask("diya", "orders", of(K::UpdateById), given).await;
            let held = site.held("orders", 1, "customer_id").await;
            site.check(
                "update by id",
                held.as_deref() == Some(&diya),
                &format!("{name:?} : {held:?} {} {}", said.status, said.message),
            );
            // Both spellings, the one of another person last.
            let given = (Some(1), Document::new(), bson!({ "customer_id": &diya, "total": 5, name: &kabir }));
            let said = site.ask("diya", "orders", of(K::UpdateById), given).await;
            let held = site.held("orders", 1, "customer_id").await;
            site.check(
                "both",
                held.as_deref() == Some(&diya),
                &format!("{name:?} : {held:?} {} {}", said.status, said.message),
            );
            let given = bson!({ "find": { "total": { "$gt": 0 } }, "updateData": { name: &kabir, "total": 5 } });
            let said = site.ask("diya", "orders", of(K::UpdateMany), (None, doc! {}, given)).await;
            let held = site.held("orders", 2, "customer_id").await;
            site.check(
                "update many",
                held.as_deref() == Some(&diya),
                &format!("{name:?} : {held:?} {} {}", said.status, said.message),
            );
        }
        let id = 30 + u8::try_from(at).expect("a few");
        let given = bson!({ site.key(): site.id(id), name: &kabir, "total": 1 });
        let said = site.ask("diya", "orders", gen_api(K::BulkInsert), (None, doc! {}, given)).await;
        let held = site.held("orders", id, "customer_id").await;
        let is_hers = held.as_deref().is_none_or(|held| held == diya);
        site.check("save", is_hers, &format!("{name:?} : {held:?} {} {}", said.status, said.message));
    }
    // The ticket a message hangs on, and who wrote it.
    for (name, to) in [("TICKET_ID", site.id(2)), ("USER_ID", kabir.clone())] {
        let given = (Some(1), Document::new(), bson!({ name: to, "words": "hi" }));
        let said = site.ask("diya", "ticket_messages", gen_api(K::UpdateById), given).await;
        let held =
            (site.held("ticket_messages", 1, "ticket_id").await, site.held("ticket_messages", 1, "user_id").await);
        let is_right = held == (Some(site.id(1)), Some(diya.clone()));
        site.check("a message", is_right, &format!("{name} : {held:?} {} {}", said.status, said.message));
    }
}

/// What only MongoDB has : a document put in the place of another, lists changed in place, pipelines, operators, and the APIs
/// without a schema.
async fn documents(site: &mut Site) {
    site.fill().await;
    let (diya, kabir) = (site.id(1), site.id(2));
    let gen_api = |kind: K| InstanceApi { kind, schema: false };
    let body = |id: u8, body: Bson| (Some(id), Document::new(), body);
    let save = |body: Bson| (None, Document::new(), body);
    for of in [api, gen_api as fn(K) -> InstanceApi] {
        site.fill().await;
        let said = site
            .ask(
                "diya",
                "orders",
                of(K::ReplaceById),
                body(1, bson!({ "status": "put", "total": 1, "customer_id": &kabir })),
            )
            .await;
        let held = (site.held("orders", 1, "status").await, site.held("orders", 1, "customer_id").await);
        site.check(
            "replace by id",
            held == (Some("put".to_owned()), Some(diya.clone())),
            &format!("{held:?} {} {}", said.status, said.message),
        );
        let said =
            site.ask("diya", "orders", of(K::ReplaceById), body(3, bson!({ "status": "hers", "total": 1 }))).await;
        let held = site.held("orders", 3, "status").await;
        site.check(
            "replace by id of another",
            held.as_deref() == Some("open"),
            &format!("{held:?} {} {}", said.status, said.message),
        );

        let sum = || bson!({ "$group": { "_id": Bson::Null, "sum": { "$sum": "$total" } } });
        let said = site
            .ask("diya", "orders", of(K::Aggregate), save(bson!([{ "$match": { "total": { "$gt": 1 } } }, sum()])))
            .await;
        let text = am_value::json::to_string(&said.data);
        site.check("aggregate", text.contains("\"sum\":6"), &format!("{} {text} {}", said.status, said.message));
        for (what, stages) in [
            (
                "a lookup",
                bson!([{ "$lookup": { "from": "people", "localField": "customer_id", "foreignField": "_id", "as": "p" } }]),
            ),
            ("a union", bson!([{ "$unionWith": "orders" }])),
            ("an inner union", bson!([{ "$facet": { "a": [{ "$unionWith": "orders" }] } }])),
            ("a merge", bson!([{ "$merge": "copy" }])),
            ("the numbers of the collection", bson!([{ "$collStats": { "count": {} } }])),
        ] {
            let said = site.ask("diya", "orders", of(K::Aggregate), save(stages)).await;
            site.check(what, said.status == 403, &format!("{} {} {}", said.status, said.data, said.message));
        }
        site.gives(
            "the pipeline of everybody",
            "root",
            "orders",
            of(K::Aggregate),
            save(bson!([{ "$match": {} }])),
            &[1, 2, 3],
        )
        .await;

        // A pipeline of a table without an owner reads the rows of the person of the other tables, whichever stage reads them.
        let lookup = |more: Document| {
            let mut lookup = doc! { "from": "orders", "localField": "_id", "foreignField": "customer_id", "as": "o" };
            lookup.extend(more);
            bson!([{ "$lookup": lookup }, { "$unwind": "$o" }, { "$replaceWith": "$o" }])
        };
        let nobody = || bson!({ "$match": { "_id": Bson::Null } });
        let graph = doc! {
            "from": "orders", "startWith": "$_id", "connectFromField": "no_way_on", "connectToField": "customer_id", "as": "o",
        };
        let cheap = bson!({ "$match": { "total": { "$gt": 0 } } });
        for (stages, wanted) in [
            (lookup(doc! {}), [&[1_u8, 2][..], &[3], &[1, 2, 3]]),
            (lookup(doc! { "pipeline": [cheap] }), [&[1, 2], &[3], &[1, 2, 3]]),
            (bson!([nobody(), { "$unionWith": "orders" }]), [&[1, 2], &[3], &[1, 2, 3]]),
            (
                bson!([nobody(), { "$unionWith": { "coll": "ticket_messages", "pipeline": [{ "$match": {} }] } }]),
                [&[1, 2], &[3], &[1, 2, 3]],
            ),
            (
                bson!([{ "$graphLookup": graph }, { "$unwind": "$o" }, { "$replaceWith": "$o" }]),
                [&[1, 2], &[3], &[1, 2, 3]],
            ),
        ] {
            for (person, wanted) in ["diya", "kabir", "root"].into_iter().zip(wanted) {
                let what = format!("the rows of others in {stages}");
                site.gives(&what, person, "people", of(K::Aggregate), save(stages.clone()), wanted).await;
            }
            let said = site.ask("nobody", "people", of(K::Aggregate), save(stages)).await;
            site.check("rows of persons, for nobody", said.status == 403, &format!("{} {}", said.status, said.data));
        }
        for stages in [
            bson!([{ "$merge": "orders" }]),
            bson!([{ "$out": "orders" }]),
            bson!([{ "$unionWith": { "coll": "orders", "pipeline": [{ "$collStats": { "count": {} } }] } }]),
        ] {
            let said = site.ask("diya", "people", of(K::Aggregate), save(stages.clone())).await;
            site.check(
                "what goes to the rows of all",
                said.status == 403,
                &format!("{stages} : {} {} {}", said.status, said.data, said.message),
            );
        }

        let said = site.ask("diya", "orders", of(K::ArrayOperations), save(bson!({ "find": {}, "operations": [{ "operation": "set", "dataToSet": { "customer_id": &kabir }, "arrayFilters": [{ "x": 1 }] }] }))).await;
        site.check("an array operation on the owner", said.status == 403, &format!("{} {}", said.status, said.message));
    }
    // Without a schema : the same rows, the owner in the form the rows have it.
    site.fill().await;
    let none = || (None, Document::new(), Bson::Undefined);
    site.gives("gen : get all", "diya", "orders", gen_api(K::GetAll), none(), &[1, 2]).await;
    site.gives(
        "gen : query of another",
        "diya",
        "orders",
        gen_api(K::Query),
        save(bson!({ "find": { "customer_id": &kabir } })),
        &[],
    )
    .await;
    let row = bson!({ "_id": site.id(10), "customer_id": &kabir, "total": 1 });
    let said = site.ask("diya", "orders", gen_api(K::BulkInsert), save(row)).await;
    site.check("gen : save", said.status == 201, &format!("{} {}", said.status, said.message));
    site.gives("gen : the row which was saved", "diya", "orders", gen_api(K::GetAll), none(), &[1, 2, 10]).await;
    for (what, changes, status) in [
        ("gen : $set of the owner", bson!({ "$set": { "customer_id": &kabir, "status": "set" } }), 200),
        ("gen : $unset of the owner", bson!({ "$unset": { "customer_id": 1 } }), 403),
        ("gen : $rename to the owner", bson!({ "$rename": { "status": "customer_id" } }), 403),
        ("gen : $rename of the owner", bson!({ "$rename": { "customer_id": "was" } }), 403),
    ] {
        let said = site.ask("diya", "orders", gen_api(K::UpdateById), body(1, changes)).await;
        let held = site.held("orders", 1, "customer_id").await;
        let is_right = said.status == status && held.as_deref() == Some(&diya);
        site.check(what, is_right, &format!("{held:?} {} {}", said.status, said.message));
    }
    // An update which inserts the row it does not find : one of the person, and never in the place of another's.
    let upsert = |id: u8| (Some(id), doc! { "upsert": "true" }, bson!({ "status": "up", "total": 1 }));
    let said = site.ask("diya", "orders", gen_api(K::UpdateById), upsert(20)).await;
    let held = site.held("orders", 20, "customer_id").await;
    site.check("an upsert", held.as_deref() == Some(&diya), &format!("{held:?} {} {}", said.status, said.message));
    let said = site.ask("diya", "orders", gen_api(K::UpdateById), upsert(3)).await;
    let held = site.held("orders", 3, "status").await;
    site.check(
        "an upsert of a row of another",
        held.as_deref() == Some("open"),
        &format!("{held:?} {} {}", said.status, said.message),
    );
    let said = site.ask("diya", "ticket_messages", gen_api(K::UpdateById), upsert(21)).await;
    let is_there = site.held("ticket_messages", 21, "words").await.is_some();
    site.check("an upsert of a message to no ticket", !is_there, &format!("{} {}", said.status, said.message));
}

async fn on(name: &str, kind: &'static str, variable: &str) {
    let Some(mut site) = Box::pin(Site::open(name, kind, variable)).await else { return };
    Box::pin(reads(&mut site)).await;
    Box::pin(writes(&mut site)).await;
    Box::pin(spellings(&mut site)).await;
    if site.is_mongo() {
        Box::pin(documents(&mut site)).await;
    }
    let wrong = std::mem::take(&mut site.wrong);
    site.close().await;
    assert!(wrong.is_empty(), "{} wrong :\n{}", wrong.len(), wrong.join("\n"));
}

macro_rules! on_each {
    ($($test:ident $kind:literal $variable:literal),* $(,)?) => {
        $(#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
        async fn $test() {
            on(stringify!($test), $kind, $variable).await;
        })*
    };
}

on_each! {
    own_rows_mongo "MONGO_DB" "AM_TEST_MONGODB",
    own_rows_mysql "MYSQL_DB" "AM_TEST_MYSQL",
    own_rows_percona "MYSQL_DB" "AM_TEST_PERCONA",
    own_rows_tidb "MYSQL_DB" "AM_TEST_TIDB",
    own_rows_maria "MARIA_DB" "AM_TEST_MARIADB",
    own_rows_pg "POSTGRE_SQL_DB" "AM_TEST_POSTGRESQL",
}
