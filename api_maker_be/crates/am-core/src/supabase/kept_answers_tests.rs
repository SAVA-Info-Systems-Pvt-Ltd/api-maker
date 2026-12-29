//! The answers API Maker keeps of the tables of a project, once an endpoint of the project wrote them. The live tests need
//! a database with Supabase's roles (`AM_TEST_SUPABASE_DB`) and a Redis (`AM_TEST_REDIS`).

use std::collections::BTreeSet;

use bson::oid::ObjectId;
use bson::{Bson, Document};
use bytes::Bytes;
use futures_util::future::BoxFuture;

use super::super::{Asked, Reply, rest, storage};
use super::*;
use crate::cache::{Kept as Answer, Looked};
use crate::consts::{InstanceApi, InstanceApiKind, text};
use crate::request::{ApiRequest, Internals};

fn row(values: &[&str]) -> Vec<Option<String>> {
    values.iter().map(|value| Some((*value).to_owned())).collect()
}

#[test]
fn a_table_was_written_when_its_rows_were_counted_or_nobody_counts_them() {
    let was = |rows: &[&[&str]]| Rows { rows: rows.iter().map(|values| row(values)).collect(), ..Rows::default() };
    let named = |names: &[&str]| -> BTreeSet<(String, String)> {
        names
            .iter()
            .filter_map(|name| name.split_once('.'))
            .map(|(of, name)| (of.to_owned(), name.to_owned()))
            .collect()
    };
    // The number, the schema, the name, how many rows, whether it is new, whether it is taken as written.
    // (The first table has rows an earlier transaction of the connection wrote.)
    let before = was(&[&["100", "public", "tasks", "7", "f", "f"], &["400", "public", "far", "0", "f", "t"]]);
    let after = was(&[
        &["100", "public", "tasks", "7", "f", "f"],
        &["200", "public", "notes", "2", "f", "f"],
        &["300", "crm", "emptied", "0", "t", "f"],
        &["400", "public", "far", "0", "f", "t"],
    ]);
    let found = counted(&before, &after);
    assert_eq!(found, Counted { written: named(&["public.far", "public.notes"]), made: named(&["crm.emptied"]) });
    let more = was(&[&["100", "public", "tasks", "8", "f", "f"]]);
    assert_eq!(counted(&before, &more), Counted { written: named(&["public.tasks"]), ..Counted::default() });
    assert_eq!(counted(&before, &was(&[])), Counted::default());
}

#[test]
fn what_was_found_for_statements_goes_with_its_state_and_its_time() {
    let state = State { kept: 7, links: 3, is_quiet: false, can_keep: true };
    let found = |at: Instant| Found { state, at, at_places: None };
    let (now, remembered) = (Instant::now(), Remembered::default());
    remembered.put(1, found(now));
    assert!(remembered.get(1, state).is_some_and(|at_places| at_places.is_none()));
    assert!(remembered.get(2, state).is_none(), "other statements");
    for other in [State { kept: 8, ..state }, State { links: 4, ..state }, State { can_keep: false, ..state }] {
        assert!(remembered.get(1, other).is_none(), "{other:?}");
    }
    remembered.put(1, found(now.checked_sub(SOON).expect("a machine which runs for a while")));
    assert!(remembered.get(1, state).is_none(), "it is due again");
    let last = MOST_TEXTS as u128 + 1;
    (1..=last).for_each(|number| remembered.put(number, found(now)));
    assert!(remembered.get(last, state).is_some());
    assert!(remembered.0.read().len() <= MOST_TEXTS);
}

#[test]
fn only_a_query_of_graphql_is_known_to_write_nothing() {
    let asked = |query: &str| serde_json::json!({ "query": query }).to_string();
    for (schema, function, arguments, can) in [
        ("graphql_public", "graphql", asked("{ notesCollection { edges { node { id } } } }"), false),
        ("graphql_public", "graphql", asked("mutation { deleteFromnotesCollection { affectedCount } }"), true),
        ("graphql_public", "graphql", r#"{"query":"\u006dutation { x }"}"#.to_owned(), true),
        ("public", "graphql", asked("{ notesCollection { edges { node { id } } } }"), true),
        ("graphql_public", "other", "{}".to_owned(), true),
    ] {
        assert_eq!(can_write(schema, function, &arguments), can, "{schema}.{function}({arguments})");
    }
}

/// How many transactions of each project were looked at, and how many of them asked for the counts.
static TRANSACTIONS: parking_lot::Mutex<BTreeMap<usize, (usize, usize)>> = parking_lot::Mutex::new(BTreeMap::new());

pub(super) fn note_transaction(context: &Context, is_counting: bool) {
    let mut transactions = TRANSACTIONS.lock();
    let (looked_at, counted) = transactions.entry(std::ptr::from_ref(context).addr()).or_default();
    *looked_at += 1;
    *counted += usize::from(is_counting);
}

/// How often it was worked out for each project what statements make old.
static WORKED_OUT: parking_lot::Mutex<BTreeMap<usize, usize>> = parking_lot::Mutex::new(BTreeMap::new());

pub(super) fn note_work(context: &Context) {
    *WORKED_OUT.lock().entry(std::ptr::from_ref(context).addr()).or_default() += 1;
}

/// The projects whose settings can not be read.
static UNREADABLE: parking_lot::Mutex<BTreeSet<usize>> = parking_lot::Mutex::new(BTreeSet::new());

/// What happens once the places of a project were read, before anybody goes by them.
static MEANWHILE: parking_lot::Mutex<BTreeMap<usize, BoxFuture<'static, ()>>> =
    parking_lot::Mutex::new(BTreeMap::new());

pub(super) async fn were_read(context: &Context, places: Outcome<Watched>) -> Outcome<Watched> {
    let at = std::ptr::from_ref(context).addr();
    let meanwhile = MEANWHILE.lock().remove(&at);
    if let Some(meanwhile) = meanwhile {
        meanwhile.await;
    }
    if UNREADABLE.lock().contains(&at) {
        return Err(crate::error::Thrown::exception("The store is not there."));
    }
    places
}

/// The tables, the views and the custom API of [`Shop`] whose answers are kept.
const KEPT: [&str; 6] = ["contacts", "log", "notes", "report", "summary", "tasks"];

/// A server which runs a project on the database of the tests, and keeps the answers of the APIs of its tables. It has
/// one connection to the database : nothing may ask for a second one while it holds one. The APIs name the database of the
/// project, `postgres`, as the address of the tests does : a request works on the one it names.
pub(super) struct Shop {
    pub(super) app: Arc<App>,
    pub(super) context: Arc<Context>,
    pub(super) account: ObjectId,
    /// The custom API whose answers depend on the contacts.
    report: ObjectId,
    /// The schema the tables are in.
    pub(super) schema: String,
    _folders: (tempfile::TempDir, tempfile::TempDir),
}

pub(super) const ASHA: &str = "11111111-1111-4111-8111-111111111111";
const RAVI: &str = "22222222-2222-4222-8222-222222222222";

impl Shop {
    pub(super) async fn open(name: &str) -> Option<Self> {
        Self::open_with(name, &[]).await
    }

    /// [`Shop::open`] with more variables of the environment.
    pub(super) async fn open_with(name: &str, more: &[(&str, &str)]) -> Option<Self> {
        Self::open_at(&crate::supabase::test_services::supabase_database()?, name, more).await
    }

    /// [`Shop::open_with`] on the database a connection string leads to.
    async fn open_at(url: &str, name: &str, more: &[(&str, &str)]) -> Option<Self> {
        let redis = crate::supabase::test_services::redis()?;
        let (host, port) = redis.split_once(':')?;
        let nodes = format!(r#"{{nodes: [{{port: {port}, host: "{host}", pass: ""}}]}}"#);
        let settings: Vec<_> =
            std::iter::once(("am__redisExternal", nodes.as_str())).chain(more.iter().copied()).collect();
        let (app, root) = crate::testing::installation_with(name, &settings).await?;
        // (An answer is kept the first time it is asked for, whatever tables it holds rows of.)
        app.answers.every_write_tells();
        let schema = format!("{name}_{}", std::process::id());
        let folder = tempfile::tempdir().expect("a folder");
        let own = folder.path().join("api_maker");
        std::fs::create_dir_all(&own).expect("the folder of the project");
        let config = format!(
            "[project]\nname = \"p\"\nadmin_path = \"shop\"\n\n[api]\nport = 1\nschemas = [\"{schema}\", \"graphql_public\"]\n\n[db]\nurl = \"{url}\"\nmax_connections = 1\n"
        );
        std::fs::write(own.join("config.toml"), config).expect("written");
        let context = Arc::new(Context::of_folder(&own, &|_| None).expect("a project"));
        let script = format!(
            "DROP SCHEMA IF EXISTS {schema} CASCADE;
             CREATE SCHEMA {schema};
             CREATE TABLE {schema}.contacts (id int PRIMARY KEY, owner uuid, name text NOT NULL);
             CREATE TABLE {schema}.tasks (id int PRIMARY KEY, contact_id int REFERENCES {schema}.contacts ON DELETE CASCADE);
             CREATE TABLE {schema}.log (id int GENERATED ALWAYS AS IDENTITY PRIMARY KEY, what text);
             CREATE TABLE {schema}.notes (id int PRIMARY KEY, body text);
             CREATE VIEW {schema}.summary AS
               SELECT c.id, c.name, (SELECT count(*) FROM {schema}.tasks t WHERE t.contact_id = c.id) AS tasks FROM {schema}.contacts c;
             CREATE FUNCTION {schema}.logged() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER AS
               $$ BEGIN INSERT INTO {schema}.log (what) VALUES (tg_op); RETURN NULL; END $$;
             CREATE TRIGGER logged AFTER INSERT ON {schema}.contacts FOR EACH ROW EXECUTE FUNCTION {schema}.logged();
             CREATE FUNCTION {schema}.empty_log() RETURNS void LANGUAGE sql SECURITY DEFINER AS 'TRUNCATE {schema}.log';
             CREATE FUNCTION {schema}.count_notes() RETURNS bigint LANGUAGE sql AS 'SELECT count(*) FROM {schema}.notes';
             INSERT INTO {schema}.contacts VALUES (1, '{ASHA}', 'of Asha'), (2, '{RAVI}', 'of Ravi');
             INSERT INTO {schema}.tasks VALUES (1, 1), (2, 2);
             INSERT INTO {schema}.notes VALUES (1, 'one'), (2, 'two');
             ALTER TABLE {schema}.contacts ENABLE ROW LEVEL SECURITY;
             CREATE POLICY own ON {schema}.contacts TO authenticated USING (owner = auth.uid());
             GRANT USAGE ON SCHEMA {schema} TO authenticated, service_role;
             GRANT ALL ON ALL TABLES IN SCHEMA {schema} TO authenticated, service_role"
        );
        context.sql_script(&script).await.expect("the tables");
        context.reload_schema_cache().await.expect("read");

        let shop = Self {
            account: ObjectId::new(),
            report: ObjectId::new(),
            schema,
            context: Arc::clone(&context),
            app: Arc::clone(&app),
            _folders: (folder, root),
        };
        let account = shop.account;
        let user = doc! {
            "_id": account, "name": name, "apiPath": "shop", "email": format!("{name}@kept.test"), "userType": "ADMIN",
            "active": true,
        };
        shop.store(collection::USERS, vec![user]).await;
        let keys = am_crypto::fixed_iv::encrypt("{}", crate::testing::DB_KEY).expect("a key");
        shop.store(
            collection::SECRETS,
            vec![doc! { "user": account, "name": "Default", "isDefault": true, "active": true, "keys": keys }],
        )
        .await;
        // The instance the import of a project makes.
        let instance = doc! {
            "user": account, "name": "supabase", "active": true, "type": "POSTGRE_SQL_DB",
            "connectionString": "SUPABASE_DB_URL", "rowLevelSecurity": { "enabled": true, "claimsFrom": "authSupabase" },
        };
        shop.store(collection::INSTANCES, vec![instance]).await;
        let tables = KEPT.iter().filter(|name| **name != "report");
        shop.store(collection::INSTANCE_API_SETTINGS, tables.map(|table| shop.settings(&shop.table(table))).collect())
            .await;
        let of_tasks = doc! {
            "user": account, "instanceName": "supabase", "databaseName": "postgres", "collectionName": shop.table("tasks"),
            "properties": {
                "id": { "__type": "number" }, "contact_id": { "__type": "number", "table": shop.table("contacts") },
            },
        };
        shop.store(collection::SCHEMAS, vec![of_tasks]).await;
        let report = doc! {
            "_id": shop.report, "user": account, "active": true, "name": "report", "enableCaching": true,
            "resetCacheOnModificationOf": [format!("DB:supabase:postgres:{}", shop.table("contacts"))],
        };
        shop.store(collection::CUSTOM_APIS, vec![report]).await;
        context.set_account(account);
        app.supabase.set(Arc::clone(&context));
        context.realtime.attach(&app, &context);
        Some(shop)
    }

    /// How many transactions of the endpoints were looked at, and how many of them asked for the counts, while this ran.
    pub(super) async fn counted_by(&self, write: impl Future<Output = ()>) -> (usize, usize) {
        let of = || TRANSACTIONS.lock().get(&Arc::as_ptr(&self.context).addr()).copied().unwrap_or_default();
        let before = of();
        write.await;
        let after = of();
        (after.0 - before.0, after.1 - before.1)
    }

    /// The name of a table, with its schema.
    pub(super) fn table(&self, name: &str) -> String {
        format!("{}.{name}", self.schema)
    }

    /// The settings which keep the answers of a table, which everybody may ask : the policies decide the rows.
    pub(super) fn settings(&self, table: &str) -> Document {
        let api = if table == text::DATABASE_SETTINGS { table } else { text::COLLECTION_SETTINGS };
        doc! {
            "user": self.account, "instanceName": "supabase", "databaseName": "postgres", "collectionName": table,
            "apiId": api, "enableCaching": true, "apiAccessType": "IS_PUBLIC",
        }
    }

    pub(super) async fn store(&self, collection: &str, documents: Vec<Document>) {
        let stored = self.app.meta.database().collection::<Document>(collection);
        stored.insert_many(documents).await.expect("stored");
        self.app.meta.cache().invalidate(collection);
    }

    /// The rows the API of API Maker of a table gives, asked with a key of the project and the token of a user.
    async fn rows(&self, table: &str, user: Option<&str>) -> Vec<Document> {
        let keys = &self.context.keys;
        let mut headers = doc! { "apikey": if user.is_some() { &keys.anon_key } else { &keys.service_role_key } };
        if let Some(user) = user {
            let expires = chrono::Utc::now().timestamp() + 600;
            let claims = serde_json::json!({ "sub": user, "role": "authenticated", "exp": expires });
            let jwt = am_crypto::jws::sign_hs256(claims.as_object().expect("claims"), keys.jwt_secret.as_bytes());
            headers.insert("x-supabase-authorization", format!("Bearer {jwt}"));
        }
        let table = self.table(table);
        let request = ApiRequest {
            method: "GET".to_owned(),
            url: format!("{}/shop/supabase/postgres/{table}?sort=id", crate::consts::path::GEN),
            headers,
            params: doc! {
                "apiPath": "shop", "instanceName": "supabase", "database": "postgres", "collection": &table,
            },
            query: Bson::Document(doc! { "sort": "id" }),
            internals: Internals::default(),
            request_id: uuid::Uuid::new_v4().to_string(),
            ..ApiRequest::default()
        };
        let kind = InstanceApi { kind: InstanceApiKind::GetAll, schema: false };
        let envelope = Box::pin(crate::instance::call(&self.app, request, kind))
            .await
            .unwrap_or_else(|thrown| panic!("{table} : {thrown:?}"));
        let rows = envelope.get_array("data").unwrap_or_else(|_| panic!("{table} : {envelope}"));
        rows.iter().filter_map(|row| row.as_document().cloned()).collect()
    }

    /// Keeps an answer of each table, of the view and of the custom API.
    async fn fill(&self) {
        for table in KEPT.iter().filter(|name| **name != "report") {
            self.rows(table, None).await;
        }
        let of_report = format!("{}:a", self.key_of("report"));
        if let Looked::Nothing(making) = self.app.answers.look_up(of_report, false).await {
            let kept = Answer { body: "{}".to_owned(), status: Some(200), ..Answer::default() };
            self.app.answers.put(&making, &kept).await;
        }
        assert_eq!(self.kept().await, KEPT.into(), "every answer is kept");
    }

    /// Keeps the answers of every table of the database, and none of a custom API.
    pub(super) async fn keep_everything(&self) {
        let of_account = doc! { "user": self.account };
        for name in [collection::INSTANCE_API_SETTINGS, collection::CUSTOM_APIS] {
            let stored = self.app.meta.database().collection::<Document>(name);
            stored.delete_many(of_account.clone()).await.expect("removed");
        }
        self.app.meta.cache().invalidate(collection::CUSTOM_APIS);
        self.store(collection::INSTANCE_API_SETTINGS, vec![self.settings(text::DATABASE_SETTINGS)]).await;
    }

    /// Keeps nothing.
    pub(super) async fn keep_nothing(&self) {
        for name in [collection::INSTANCE_API_SETTINGS, collection::CUSTOM_APIS] {
            let stored = self.app.meta.database().collection::<Document>(name);
            stored.delete_many(doc! { "user": self.account }).await.expect("removed");
            self.app.meta.cache().invalidate(name);
        }
    }

    /// Something which happens once the places of the project are read the next time, before anybody goes by them.
    pub(super) fn once_the_places_were_read(&self, meanwhile: impl Future<Output = ()> + Send + 'static) {
        MEANWHILE.lock().insert(Arc::as_ptr(&self.context).addr(), Box::pin(meanwhile));
    }

    /// Whether it is worked out what a statement of an endpoint makes old, when it is sent now.
    pub(super) async fn is_worked_out(&self, statement: &str) -> bool {
        let times = || WORKED_OUT.lock().get(&Arc::as_ptr(&self.context).addr()).copied().unwrap_or_default();
        let before = times();
        watch(&self.context, vec![statement]).await.expect("a server");
        times() > before
    }

    /// Whether it is for a statement which never came before, and then for another one.
    pub(super) async fn are_worked_out(&self) -> (bool, bool) {
        let next = || format!("UPDATE {} SET body = '{}'", self.table("notes"), uuid::Uuid::new_v4());
        (self.is_worked_out(&next()).await, self.is_worked_out(&next()).await)
    }

    /// Whether a statement of an endpoint makes something old, as far as somebody knows before it runs.
    async fn makes_old(&self, statement: &str) -> bool {
        let watch = watch(&self.context, vec![statement]).await.expect("a server");
        watch.at_places.is_some()
    }

    /// Waits until it is known how the tables hang together : what a statement makes old is said once it ran, until then.
    pub(super) async fn is_known(&self) {
        while self.makes_old("SELECT 1").await {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    }

    /// Waits until what was answered is kept : that goes on behind an answer.
    pub(super) async fn settles(&self) {
        self.app.background.wait_for_all().await;
    }

    fn key_of(&self, name: &str) -> String {
        let account = self.account.to_hex();
        if name == "report" {
            return format!("AM:temp:user:{account}:custom-api:{}", self.report.to_hex());
        }
        format!("AM:temp:user:{account}:instance-api:supabase:postgres:{}", self.table(name))
    }

    /// Whose answers are kept now.
    async fn kept(&self) -> BTreeSet<&'static str> {
        let keys = self.app.answers.listed(&format!("AM:temp:user:{}:*", self.account.to_hex())).await.expect("Redis");
        KEPT.into_iter()
            .filter(|name| keys.iter().any(|key| key.starts_with(&format!("{}:", self.key_of(name)))))
            .collect()
    }

    /// Runs a write once every answer is kept : the ones it left out are stale.
    async fn stale_after(&self, write: impl Future<Output = ()>) -> Vec<&'static str> {
        self.fill().await;
        write.await;
        let kept = self.kept().await;
        KEPT.into_iter().filter(|name| !kept.contains(name)).collect()
    }

    /// A request of `/rest/v1` with the secret key.
    pub(super) async fn rest(&self, method: &str, target: &str, header: Option<(&str, &str)>, body: &str) -> Reply {
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let mut headers = vec![
            ("apikey".to_owned(), self.context.keys.service_role_key.clone()),
            ("content-type".to_owned(), "application/json".to_owned()),
        ];
        headers.extend(header.map(|(name, value)| (name.to_owned(), value.to_owned())));
        let asked = Asked {
            method: method.to_owned(),
            path: format!("/rest/v1/{path}"),
            query: query.to_owned(),
            headers,
            body: Bytes::from(body.to_owned()),
            remote: std::net::IpAddr::from([127, 0, 0, 1]),
        };
        rest::handle(&self.context, &asked, chrono::Utc::now().timestamp()).await
    }

    pub(super) async fn close(self) {
        self.context.sql(&format!("DROP SCHEMA {} CASCADE", self.schema), &[]).await.expect("the schema goes");
        self.app.answers.remove(&format!("AM:temp:user:{}:*", self.account.to_hex())).await;
        crate::testing::drop_database(&self.app).await;
    }
}

/// A way to the database a connection string leads to, and what has it cut : the connection which sends the next `COMMIT` ends
/// once the database did it, and nobody hears its answer.
async fn cut_after_a_commit(url: &str) -> (String, Arc<std::sync::atomic::AtomicBool>) {
    use std::sync::atomic::{AtomicBool, Ordering};

    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    let (before, rest) = url.rsplit_once('@').expect("user:password@host:port/database");
    let (address, database) = rest.split_once('/').expect("host:port/database");
    let address = address.to_owned();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a free port binds");
    let port = listener.local_addr().expect("bound address").port();
    let cuts = Arc::new(AtomicBool::new(false));
    let to_cut = Arc::clone(&cuts);
    tokio::spawn(async move {
        while let Ok((mut client, _)) = listener.accept().await {
            let mut server = tokio::net::TcpStream::connect(&address).await.expect("the database");
            let cuts = Arc::clone(&to_cut);
            tokio::spawn(async move {
                let (mut asked, mut said) = (vec![0; 65536], vec![0; 65536]);
                let mut is_cut = false;
                loop {
                    let passed = tokio::select! {
                        read = client.read(&mut asked) => {
                            let Ok(bytes @ 1..) = read else { return };
                            let commits = asked[..bytes].windows(6).any(|part| part == b"COMMIT");
                            is_cut |= commits && cuts.swap(false, Ordering::AcqRel);
                            server.write_all(&asked[..bytes]).await
                        }
                        read = server.read(&mut said) => {
                            let Ok(bytes @ 1..) = read else { return };
                            // (What it says before that is about the text of the statement.)
                            if is_cut && said[..bytes].windows(7).any(|part| part == b"COMMIT\0") {
                                return;
                            }
                            client.write_all(&said[..bytes]).await
                        }
                    };
                    if passed.is_err() {
                        return;
                    }
                }
            });
        }
    });
    (format!("{before}@127.0.0.1:{port}/{database}"), cuts)
}

/// The connection is lost while a transaction is committed : it was, and nobody says so.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_a_transaction_wrote_goes_though_nobody_heard_that_it_was_committed() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let (url, cuts) = cut_after_a_commit(&url).await;
    let Some(shop) = Shop::open_at(&url, "kept_cut", &[]).await else { return };
    shop.is_known().await;
    let mut said = 0;
    let write = async {
        cuts.store(true, std::sync::atomic::Ordering::Release);
        said = shop.rest("PATCH", "notes?id=eq.1", None, r#"{"body":"written all the same"}"#).await.status;
    };
    let stale = Box::pin(shop.stale_after(write)).await;
    assert!(!cuts.load(std::sync::atomic::Ordering::Acquire), "a transaction was committed");
    let text = format!("SELECT body FROM {} WHERE id = 1", shop.table("notes"));
    let written = shop.context.sql(&text, &[]).await.expect("read");
    assert_eq!(written.rows, [row(&["written all the same"])], "{said}");
    assert_eq!(stale, ["notes"], "{said}");
    assert!(said >= 500, "{said}");
    shop.close().await;
}

/// The settings of the account can not be read while an endpoint writes : nobody knows where its tables are, so everything the
/// account keeps goes, once the write is done. So it is while the server starts, before the project is told whose it is : the
/// account is found by its path.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_an_account_keeps_goes_when_nobody_knows_where_its_tables_are() {
    let Some(shop) = Shop::open("kept_unreadable").await else { return };
    shop.is_known().await;
    let write = async |id: i32| {
        let body = format!(r#"{{"id":{id},"body":"new"}}"#);
        assert_eq!(shop.rest("POST", "notes", None, &body).await.status, 201);
    };
    assert_eq!(Box::pin(shop.stale_after(write(10))).await, ["notes"]);

    // An answer which is made while the write is sent, and read what was there before it.
    shop.fill().await;
    let making = {
        let key = format!("{}:early", shop.key_of("notes"));
        let Looked::Nothing(making) = shop.app.answers.look_up(key, false).await else { panic!("none is kept") };
        making
    };
    let place = Arc::as_ptr(&shop.context).addr();
    UNREADABLE.lock().insert(place);
    shop.context.kept_answers.clear();
    write(11).await;
    UNREADABLE.lock().remove(&place);
    assert_eq!(shop.kept().await, BTreeSet::new());
    let early = Answer { body: "old".to_owned(), status: Some(200), ..Answer::default() };
    shop.app.answers.put(&making, &early).await;
    assert_eq!(shop.kept().await, BTreeSet::new(), "what was being made");

    // Its APIs answer nobody until its account is known : what they answered before the server stopped is still there.
    shop.fill().await;
    shop.context.account.send_replace(None);
    shop.context.kept_answers.clear();
    write(12).await;
    assert_eq!(shop.kept().await, BTreeSet::new());
    shop.context.set_account(shop.account);
    assert_eq!(Box::pin(shop.stale_after(write(13))).await, ["notes"], "it is known again");
    shop.close().await;
}

/// A request : its method, its target, a header, its body. Then its status, and the answers which are stale after it.
type Write = (&'static str, &'static str, Option<Header>, &'static str, u16, &'static [&'static str]);
type Header = (&'static str, &'static str);

/// Each write of `/rest/v1` drops the answers which show a row it wrote, whoever wrote it : the statement, a trigger, a
/// cascade, a function. The others stay.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_write_of_rest_v1_drops_the_answers_which_show_what_it_wrote() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_rest").await else { return };
    let object = Some(("accept", "application/vnd.pgrst.object+json"));
    let rolled_back = Some(("prefer", "tx=rollback"));
    let shown = Some(("prefer", "return=representation"));
    // (Its task is written and is not in the answer : nobody of that name.)
    let of_nobody = "tasks?id=eq.3&select=id,contacts!inner(name)&contacts.name=eq.nobody";
    #[rustfmt::skip]
    let writes: [Write; 12] = [
        ("POST", "contacts", None, r#"{"id":3,"name":"new"}"#, 201, &["contacts", "log", "report", "summary"]),
        ("PATCH", "notes?id=eq.1", None, r#"{"body":"changed"}"#, 204, &["notes"]),
        ("PATCH", "notes?id=eq.99", None, r#"{"body":"nobody"}"#, 204, &[]),
        ("PATCH", "contacts?id=eq.1", None, r#"{"name":null}"#, 400, &[]),
        ("PATCH", "notes?id=eq.1", rolled_back, r#"{"body":"undone"}"#, 204, &[]),
        ("PATCH", "notes?id=gt.0", object, r#"{"body":"too many"}"#, 406, &[]),
        ("POST", "tasks", None, r#"{"id":3,"contact_id":3}"#, 201, &["summary", "tasks"]),
        ("PATCH", of_nobody, shown, r#"{"contact_id":2}"#, 200, &["summary", "tasks"]),
        ("DELETE", "contacts?id=eq.1", None, "", 204, &["contacts", "report", "summary", "tasks"]),
        ("POST", "rpc/empty_log", None, "{}", 204, &["log"]),
        ("POST", "rpc/count_notes", None, "{}", 200, &[]),
        ("GET", "contacts", None, "", 200, &[]),
    ];
    for (method, target, header, body, status, stale) in writes {
        let write = async {
            let reply = shop.rest(method, target, header, body).await;
            assert_eq!(reply.status, status, "{method} {target} : {}", String::from_utf8_lossy(&reply.body));
            assert!(target != of_nobody || &*reply.body == b"[]", "no row is answered");
        };
        let found = Box::pin(shop.stale_after(write)).await;
        assert_eq!(found, stale, "{method} {target} {body}");
    }
    // What is answered next is what the database holds.
    let notes: Vec<Document> = shop.rows("notes", None).await;
    assert_eq!(notes[0].get_str("body").ok(), Some("changed"));
    shop.close().await;
}

/// Auth and Storage write with statements of their own : a sign-up whose trigger makes a profile, a file.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_write_of_auth_and_of_storage_drops_the_answers_too() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_auth").await else { return };
    let insert = |id: u8| format!("INSERT INTO {} VALUES ({id}, 'x')", shop.table("notes"));
    let of_auth = shop.stale_after(async { drop(shop.context.sql(&insert(10), &[]).await.expect("written")) }).await;
    assert_eq!(of_auth, ["notes"]);
    let refused = shop.stale_after(async { assert!(shop.context.sql(&insert(10), &[]).await.is_err()) }).await;
    assert!(refused.is_empty(), "{refused:?}");
    let read = shop.stale_after(async { drop(shop.context.sql("SELECT 1", &[]).await.expect("read")) }).await;
    assert!(read.is_empty(), "{read:?}");

    let keys = &shop.context.keys;
    let caller = keys.caller(Some(&keys.service_role_key), None, chrono::Utc::now().timestamp()).expect("a caller");
    let of_storage = shop
        .stale_after(async {
            // Nothing may be asked of the database while the transaction holds the one connection.
            shop.context.kept_answers.clear();
            shop.app.links.start_anew();
            let found =
                storage::as_caller(&shop.context, &caller, &[(&insert(11), vec![]), ("SELECT 7", vec![])]).await;
            let found = found.expect("written");
            assert_eq!(found.len(), 2, "the answers of its own statements");
            assert_eq!(found[1].rows, [row(&["7"])]);
        })
        .await;
    assert_eq!(of_storage, ["notes"]);
    shop.close().await;
}

/// A person signs up, and a trigger makes a contact of them, as many projects do it. Then everything else Auth and Storage do :
/// what each statement writes is known by its text, so PostgreSQL is never asked for its counts.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sign_up_drops_what_its_trigger_wrote() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_sign_up").await else { return };
    let schema = shop.schema.clone();
    let script = format!(
        "CREATE FUNCTION {schema}.new_contact() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path = '' AS
           $$ BEGIN INSERT INTO {schema}.contacts (id, owner, name) VALUES (abs(hashtext(NEW.email)), NEW.id, NEW.email); RETURN NEW; END $$;
         CREATE TRIGGER {schema} AFTER INSERT ON auth.users FOR EACH ROW
           WHEN (NEW.email LIKE '{schema}%') EXECUTE FUNCTION {schema}.new_contact()"
    );
    shop.context.sql_script(&script).await.expect("the trigger");
    let keys = &shop.context.keys;
    let ask = async |method: &str, target: &str, token: Option<&str>, body: serde_json::Value| {
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let key = if token.is_none() { &keys.service_role_key } else { &keys.anon_key };
        let headers = [("apikey", key.as_str()), ("content-type", "application/json")]
            .map(|(name, value)| (name.to_owned(), value.to_owned()));
        let bearer = format!("Bearer {}", token.unwrap_or(key));
        let asked = Asked {
            method: method.to_owned(),
            path: path.to_owned(),
            query: query.to_owned(),
            headers: headers.into_iter().chain([("authorization".to_owned(), bearer)]).collect(),
            body: Bytes::from(if body.is_null() { String::new() } else { body.to_string() }),
            remote: std::net::IpAddr::from([127, 0, 0, 1]),
        };
        let now = chrono::Utc::now().timestamp();
        let reply = if path.starts_with("/auth/v1") {
            super::super::auth::handle(&shop.context, &asked, now).await
        } else {
            storage::handle(&shop.context, &asked, now).await
        };
        let said = String::from_utf8_lossy(&reply.body).into_owned();
        assert!(reply.status < 300, "{method} {target} : {} {said}", reply.status);
        serde_json::from_str::<serde_json::Value>(&said).unwrap_or_default()
    };
    let text = |value: &serde_json::Value| value.as_str().unwrap_or_default().to_owned();

    // (Everything goes when anybody makes a table in the database meanwhile, and the tests beside this one do.)
    let of_a_contact = ["contacts", "log", "report", "summary"];
    let (mut stale, mut counted, mut session) = (Vec::new(), (0, 0), serde_json::Value::Null);
    let mut email = String::new();
    for person in 0..20 {
        shop.is_known().await;
        email = format!("{schema}-{person}@kept.test");
        let person = serde_json::json!({ "email": email, "password": "secret-of-a-test" });
        let signs_up = async { session = ask("POST", "/auth/v1/signup", Some(&keys.anon_key), person).await };
        stale = shop.stale_after(async { counted = shop.counted_by(signs_up).await }).await;
        if stale == of_a_contact {
            break;
        }
    }
    assert_eq!(stale, of_a_contact);
    assert!(counted.0 > 0 && counted.1 == 0, "{counted:?}");

    let everything_else = async {
        let person = serde_json::json!({ "email": email, "password": "secret-of-a-test" });
        let signed_in = ask("POST", "/auth/v1/token?grant_type=password", Some(&keys.anon_key), person).await;
        let token = text(&signed_in["access_token"]);
        ask("GET", "/auth/v1/user", Some(&token), serde_json::Value::Null).await;
        ask("PUT", "/auth/v1/user", Some(&token), serde_json::json!({ "data": { "nick": "new" } })).await;
        let again = serde_json::json!({ "refresh_token": signed_in["refresh_token"] });
        let again = ask("POST", "/auth/v1/token?grant_type=refresh_token", Some(&keys.anon_key), again).await;
        ask("POST", "/auth/v1/logout", Some(&text(&again["access_token"])), serde_json::Value::Null).await;
        let id = text(&session["user"]["id"]);
        ask("GET", "/auth/v1/admin/users", None, serde_json::Value::Null).await;
        ask("PUT", &format!("/auth/v1/admin/users/{id}"), None, serde_json::json!({ "phone": "" })).await;
        ask("DELETE", &format!("/auth/v1/admin/users/{id}"), None, serde_json::Value::Null).await;

        let bucket = schema.replace('_', "-");
        let of_bucket = serde_json::json!({ "id": bucket, "name": bucket, "public": false });
        ask("POST", "/storage/v1/bucket", None, of_bucket).await;
        ask("POST", &format!("/storage/v1/object/{bucket}/one.json"), None, serde_json::json!({ "a": 1 })).await;
        ask("POST", &format!("/storage/v1/object/list/{bucket}"), None, serde_json::json!({ "prefix": "" })).await;
        ask("DELETE", &format!("/storage/v1/object/{bucket}"), None, serde_json::json!({ "prefixes": ["one.json"] }))
            .await;
        ask("DELETE", &format!("/storage/v1/bucket/{bucket}"), None, serde_json::Value::Null).await;
    };
    let counted = shop.counted_by(everything_else).await;
    assert!(counted.0 > 10 && counted.1 == 0, "{counted:?}");
    shop.close().await;
}

/// What is watched follows the settings of the account and the tables of the database. When nothing is kept, a
/// transaction is not looked at.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_is_watched_follows_the_settings_and_the_tables() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_settings").await else { return };
    let patch = async || {
        let reply = shop.rest("PATCH", "notes?id=eq.1", None, r#"{"body":"changed"}"#).await;
        assert_eq!(reply.status, 204, "{}", String::from_utf8_lossy(&reply.body));
    };
    let update = format!("UPDATE {} SET id = 1", shop.table("notes"));
    assert!(shop.makes_old(&update).await);
    shop.is_known().await;
    assert!(shop.makes_old(&update).await);

    // The table is made anew : it is another one for PostgreSQL.
    let (notes, schema) = (shop.table("notes"), &shop.schema);
    let anew = format!(
        "DROP TABLE {notes}; CREATE TABLE {notes} (id int PRIMARY KEY, body text); INSERT INTO {notes} VALUES (1, 'one');
         GRANT ALL ON ALL TABLES IN SCHEMA {schema} TO service_role"
    );
    shop.context.sql_script(&anew).await.expect("made anew");
    shop.context.reload_schema_cache().await.expect("read");
    assert_eq!(Box::pin(shop.stale_after(patch())).await, ["notes"]);

    // Nothing is kept any more.
    let of_account = doc! { "user": shop.account };
    for name in [collection::INSTANCE_API_SETTINGS, collection::CUSTOM_APIS] {
        let stored = shop.app.meta.database().collection::<Document>(name);
        stored.update_many(of_account.clone(), doc! { "$set": { "enableCaching": false } }).await.expect("off");
        shop.app.meta.cache().invalidate(name);
    }
    assert!(!shop.makes_old(&update).await);
    patch().await;

    // The answers of every table of the database.
    let stored = shop.app.meta.database().collection::<Document>(collection::INSTANCE_API_SETTINGS);
    stored.delete_many(of_account).await.expect("removed");
    shop.store(collection::INSTANCE_API_SETTINGS, vec![shop.settings(text::DATABASE_SETTINGS)]).await;
    assert_eq!(Box::pin(shop.stale_after(patch())).await, ["notes"]);
    shop.close().await;
}

/// The users of a project ask the same with a token each : the answer kept for one is none for another.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_answer_kept_for_a_user_of_the_project_is_never_the_one_of_another() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_people").await else { return };
    let names = async |user: Option<&str>| -> Vec<String> {
        let rows = shop.rows("contacts", user).await;
        rows.iter().map(|row| row.get_str("name").expect("a name").to_owned()).collect()
    };
    for round in ["read", "kept"] {
        assert_eq!(names(Some(ASHA)).await, ["of Asha"], "{round}");
        assert_eq!(names(Some(RAVI)).await, ["of Ravi"], "{round}");
        assert_eq!(names(None).await, ["of Asha", "of Ravi"], "{round}");
    }
    shop.close().await;
}
