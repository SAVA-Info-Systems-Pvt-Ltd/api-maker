//! What is kept is never older than the last change ([`crate::cache`]) : a read which began before a change is not kept
//! after it, and a table is found by every name a setting can give it. The tests need what the ones of
//! `kept_answers_tests.rs` need : else they do nothing.

use std::sync::Arc;

use am_sandbox::{Calls as _, There, Wrong};
use bson::{Bson, Document, doc};
use futures_util::future::BoxFuture;
use serde_json::json;

use super::tests::{ASHA, Shop};
use crate::agent::{Asked, RUN_ELSEWHERE, SYS_ELSEWHERE};
use crate::app::collection;
use crate::cache::{Kept, Looked};
use crate::consts::{InstanceApi, InstanceApiKind, path};
use crate::instance::Given;
use crate::request::{ApiRequest, Internals};
use crate::sites::definitions::{self, Defined};
use crate::system::SystemApi;

/// The rows of an answer, as a caller sees them.
fn rows_of(given: Given) -> Vec<Document> {
    let data = match given {
        Given::Envelope(envelope) => envelope.get("data").cloned().unwrap_or(Bson::Null),
        Given::Rendered { rows, .. } => am_value::json::parse(&String::from_utf8_lossy(&rows)).expect("rows"),
        other => panic!("no rows : {other:?}"),
    };
    match data {
        Bson::Array(rows) => rows.into_iter().filter_map(|row| row.as_document().cloned()).collect(),
        other => panic!("no rows : {other:?}"),
    }
}

/// Calls of the APIs of the account of a [`Shop`], with the same headers each time : the same question.
pub(super) struct Caller<'a> {
    shop: &'a Shop,
    headers: Document,
}

impl<'a> Caller<'a> {
    /// A user of the project, by a token which stays the same.
    pub(super) fn user(shop: &'a Shop, user: &str) -> Self {
        let keys = &shop.context.keys;
        let claims = json!({ "sub": user, "role": "authenticated", "exp": chrono::Utc::now().timestamp() + 600 });
        let jwt = am_crypto::jws::sign_hs256(claims.as_object().expect("claims"), keys.jwt_secret.as_bytes());
        Self { shop, headers: doc! { "apikey": &keys.anon_key, "x-supabase-authorization": format!("Bearer {jwt}") } }
    }

    /// The secret key of the project.
    pub(super) fn secret(shop: &'a Shop) -> Self {
        Self { shop, headers: doc! { "apikey": &shop.context.keys.service_role_key } }
    }

    fn request(&self, method: &str, url: String, params: Document) -> ApiRequest {
        let mut of_account = doc! { "apiPath": "shop" };
        of_account.extend(params);
        ApiRequest {
            method: method.to_owned(),
            url,
            headers: self.headers.clone(),
            params: of_account,
            internals: Internals::default(),
            request_id: uuid::Uuid::new_v4().to_string(),
            ..ApiRequest::default()
        }
    }

    /// The API of a table. `query` : what the address asks for.
    pub(super) async fn of_table(
        &self,
        table: &str,
        schema: bool,
        kind: InstanceApiKind,
        query: Document,
        body: Bson,
    ) -> Document {
        self.of_table_of(("supabase", "main", table), schema, kind, query, body).await
    }

    /// [`Caller::of_table`] for a table of any instance, by the names of its instance, its database and itself.
    pub(super) async fn of_table_of(
        &self,
        (instance, database, table): (&str, &str, &str),
        schema: bool,
        kind: InstanceApiKind,
        query: Document,
        body: Bson,
    ) -> Document {
        let (method, tail) = match kind {
            InstanceApiKind::GetAll => ("GET", ""),
            InstanceApiKind::Query => ("POST", "/query"),
            InstanceApiKind::UpdateById => ("PUT", "/update-by-id/1/id"),
            InstanceApiKind::DeleteById => ("DELETE", "/1/id"),
            InstanceApiKind::QueryDelete => ("POST", "/query-delete"),
            other => panic!("no test calls {other:?}"),
        };
        let family = if schema { path::SCHEMA } else { path::GEN };
        let params = doc! {
            "instanceName": instance, "database": database, "collection": table, "id": "1", "primaryKey": "id",
        };
        let mut request = self.request(method, format!("{family}/shop/{instance}/{database}/{table}{tail}"), params);
        request.query = Bson::Document(query);
        request.body = body;
        let called = Box::pin(crate::instance::call(&self.shop.app, request, InstanceApi { kind, schema })).await;
        let envelope = called.unwrap_or_else(|thrown| panic!("{table} : {thrown:?}"));
        assert_eq!(envelope.get("success"), Some(&Bson::Boolean(true)), "{table} : {envelope}");
        envelope
    }

    /// The rows of a table.
    pub(super) async fn rows(&self, table: &str) -> Vec<Document> {
        let envelope = self.of_table(table, false, InstanceApiKind::GetAll, Document::new(), Bson::Undefined).await;
        rows_of(Given::Envelope(envelope))
    }

    /// The rows a custom API gives.
    async fn custom_api(&self, name: &str) -> Vec<Document> {
        let request =
            self.request("GET", format!("{}/shop/{name}", path::CUSTOM_API), doc! { "tail": format!("/{name}") });
        rows_of(Box::pin(crate::custom::call(&self.shop.app, request)).await.expect("the custom API answers"))
    }

    /// `g.sys.cache.resetCacheDB` : how many keys went.
    pub(super) async fn reset_cache_of(&self, table: &str) -> i32 {
        let mut request =
            self.request("POST", format!("{}/shop/reset-redis-cache-db", path::SYSTEM_API), Document::new());
        request.internals = Internals {
            skip_api_access_check: true,
            is_api_request_from_user: Some(false),
            skip_hook_execution: true,
            ..Internals::default()
        };
        request.body = Bson::Document(doc! { "instance": "supabase", "database": "main", "collection": table });
        let given = Box::pin(crate::system::call(&self.shop.app, request, SystemApi::ResetRedisCacheDb)).await;
        match given.expect("the system API answers") {
            Given::Envelope(envelope) => envelope.get_i32("data").unwrap_or_else(|_| panic!("a count : {envelope}")),
            other => panic!("a count : {other:?}"),
        }
    }
}

/// A custom API which gives the rows of a table, and keeps its answers until something it names changes. Its code only
/// reads : it runs in the server itself.
fn report(shop: &Shop, name: &str, reads: &str, depends_on: &[String]) -> Document {
    doc! {
        "user": shop.account, "active": true, "name": name, "path": format!("/{name}"), "requestMethod": "GET",
        "apiAccessType": "IS_PUBLIC", "enableCaching": true, "resetCacheOnModificationOf": depends_on.to_vec(),
        "functionCodeJS": format!(
            "async function main(g) {{ return await g.sys.db.gen.getAllGen({{ instance: 'supabase', database: 'main', collection: '{reads}' }}); }}\nmodule.exports = main;\n"
        ),
    }
}

/// Runs statements as somebody does with a tool of his own : nobody tells API Maker what they write.
pub(super) async fn unseen(shop: &Shop, script: &str) {
    let statements = am_supabase::import::sql::split(script);
    let steps: Vec<(&str, &[Option<String>])> =
        statements.iter().map(|statement| (statement.text.as_str(), &[] as &[Option<String>])).collect();
    let pool = shop.context.pool().expect("the pool of the project");
    let mut transaction =
        crate::engine::postgres::Transaction::open(pool, "BEGIN").await.unwrap_or_else(|error| panic!("{error:?}"));
    transaction.run(&steps, true).await.unwrap_or_else(|error| panic!("{script} : {error:?}"));
}

/// Makes tables, before anything is kept of them : a server which starts finds them.
pub(super) async fn made(shop: &Shop, script: &str) {
    unseen(shop, script).await;
    shop.context.reload_schema_cache().await.expect("read");
    shop.app.links.start_anew();
}

/// The settings of a table which keep its answers no more, saved as the admin panel saves them.
async fn off(shop: &Shop, table: &str) {
    let of_table = doc! { "user": shop.account, "collectionName": table };
    let settings = shop.app.meta.database().collection::<Document>(collection::INSTANCE_API_SETTINGS);
    settings.update_one(of_table, doc! { "$set": { "enableCaching": false } }).await.expect("off");
    shop.app.meta.cache().invalidate(collection::INSTANCE_API_SETTINGS);
    let of_table = Defined::of_table("supabase", "main", table);
    definitions::tell(&shop.app, shop.account, of_table).await;
}

fn text(rows: &[Document], column: &str) -> String {
    rows.first()
        .and_then(|row| row.get_str(column).ok())
        .unwrap_or_else(|| panic!("no '{column}' in {rows:?}"))
        .to_owned()
}

/// A table with one row, whose first read by a user waits inside the database : it saw the row as it was, and answers
/// once it is let go.
pub(super) struct Held<'a> {
    shop: &'a Shop,
    user: Caller<'a>,
    pub(super) secret: Caller<'a>,
    pub(super) table: String,
}

impl<'a> Held<'a> {
    pub(super) async fn open(shop: &'a Shop) -> Self {
        let schema = &shop.schema;
        let made = format!(
            "CREATE TABLE {schema}.held (id int PRIMARY KEY, body text);
             INSERT INTO {schema}.held VALUES (1, 'old');
             CREATE TABLE {schema}.gate (is_open boolean);
             INSERT INTO {schema}.gate VALUES (false);
             CREATE SEQUENCE {schema}.arrived;
             CREATE FUNCTION {schema}.passes() RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER AS $$
             BEGIN
               IF nextval('{schema}.arrived') = 1 THEN
                 WHILE NOT (SELECT is_open FROM {schema}.gate) LOOP PERFORM pg_sleep(0.005); END LOOP;
               END IF;
               RETURN true;
             END $$;
             ALTER TABLE {schema}.held ENABLE ROW LEVEL SECURITY;
             CREATE POLICY waits ON {schema}.held TO authenticated USING ({schema}.passes());
             -- The same rows under a name whose answers are not kept.
             CREATE VIEW {schema}.seen WITH (security_invoker = true) AS SELECT * FROM {schema}.held;
             GRANT ALL ON ALL TABLES IN SCHEMA {schema} TO authenticated, service_role"
        );
        self::made(shop, &made).await;
        let (table, seen) = (shop.table("held"), shop.table("seen"));
        shop.store(collection::INSTANCE_API_SETTINGS, vec![shop.settings(&table)]).await;
        let of_table = report(shop, "of_table", &seen, &[format!("DB:supabase:main:{table}")]);
        let of_api = report(shop, "of_api", &seen, &["CA:tells".to_owned()]);
        let mut tells = report(shop, "tells", &shop.table("notes"), &[]);
        tells.insert("enableCaching", false);
        shop.store(collection::CUSTOM_APIS, vec![of_table, of_api, tells]).await;
        Self { shop, user: Caller::user(shop, ASHA), secret: Caller::secret(shop), table }
    }

    /// Another table, whose row refers to the one of this table : its answers are kept, and show it (`refers`).
    pub(super) async fn with_a_table_which_refers_to_it(&self) {
        let (shop, schema) = (self.shop, &self.shop.schema);
        let made = format!(
            "CREATE TABLE {schema}.refers (id int PRIMARY KEY, held_id int);
             INSERT INTO {schema}.refers VALUES (1, 1);
             GRANT ALL ON {schema}.refers TO authenticated, service_role"
        );
        self::made(shop, &made).await;
        let refers = shop.table("refers");
        shop.store(collection::INSTANCE_API_SETTINGS, vec![shop.settings(&refers)]).await;
        let of = |table: &str, column: &str, is: Document| {
            doc! {
                "user": shop.account, "instanceName": "supabase", "databaseName": "main", "collectionName": table,
                "properties": { "id": { "__type": "number", "isPrimaryKey": true }, column: is },
            }
        };
        let schemas = vec![
            of(&refers, "held_id", doc! { "__type": "number", "table": &self.table }),
            of(&self.table, "body", doc! { "__type": "string" }),
        ];
        shop.store(collection::SCHEMAS, schemas).await;
    }

    /// Everything as it was at first : the row is the old one, nothing is kept, the next read waits.
    async fn again(&self) {
        let schema = &self.shop.schema;
        let first = format!(
            "UPDATE {schema}.held SET body = 'old';
             UPDATE {schema}.gate SET is_open = false;
             ALTER SEQUENCE {schema}.arrived RESTART"
        );
        unseen(self.shop, &first).await;
        self.shop.app.answers.remove(&format!("AM:temp:user:{}:*", self.shop.account.to_hex())).await;
    }

    /// Changes the row, and nobody tells API Maker.
    pub(super) async fn change_elsewhere(&self) {
        unseen(self.shop, &format!("UPDATE {} SET body = 'new'", self.table)).await;
    }

    pub(super) async fn ask(&self, asked: &str) -> String {
        let rows = match asked {
            "held" => self.user.rows(&self.table).await,
            "refers" => {
                let (table, deep) = (self.shop.table("refers"), doc! { "deep": "held_id" });
                let answer = self.user.of_table(&table, true, InstanceApiKind::GetAll, deep, Bson::Undefined).await;
                let rows = rows_of(Given::Envelope(answer));
                rows.iter().filter_map(|row| row.get_document("held_id").ok().cloned()).collect()
            }
            custom_api => self.user.custom_api(custom_api).await,
        };
        text(&rows, "body")
    }

    /// Asks while the row changes, and once more after both : what each is answered. `change` runs once the first read
    /// saw the row.
    pub(super) async fn overtaken(&self, asked: &str, change: impl Future<Output = ()>) -> (String, String) {
        self.again().await;
        let schema = &self.shop.schema;
        let changes = async {
            let arrived = format!("SELECT is_called FROM {schema}.arrived");
            while self.shop.context.sql(&arrived, &[]).await.expect("read").rows[0][0].as_deref() != Some("t") {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
            change.await;
            unseen(self.shop, &format!("UPDATE {schema}.gate SET is_open = true")).await;
        };
        let (first, ()) = tokio::join!(self.ask(asked), changes);
        (first, self.ask(asked).await)
    }
}

/// A read which began before a change and ends after it says what was there before. It is answered so, and never kept :
/// whatever told that the kept answers are stale.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_read_which_a_change_overtook_is_not_kept() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_races").await else { return };
    let held = Held::open(&shop).await;
    let new = || Bson::Document(doc! { "body": "new" });

    // Nothing changes meanwhile : the answer is kept, a change nobody tells of is not seen.
    let quiet = held.overtaken("held", async {}).await;
    assert_eq!(quiet, ("old".to_owned(), "old".to_owned()));
    held.change_elsewhere().await;
    assert_eq!(held.ask("held").await, "old", "kept");

    let mut kept = Vec::new();
    let mut check = |what: &str, (first, next): (String, String)| {
        assert_eq!(first, "old", "{what} : the read began before");
        if next != "new" {
            kept.push(what.to_owned());
        }
    };
    let by_own_api = || async {
        held.secret.of_table(&held.table, false, InstanceApiKind::UpdateById, Document::new(), new()).await;
    };
    check("a write of the API of the table", held.overtaken("held", by_own_api()).await);
    check("a write of the API of a table a custom API depends on", held.overtaken("of_table", by_own_api()).await);
    let by_rest = held.overtaken("held", async {
        let reply = shop.rest("PATCH", "held?id=eq.1", None, r#"{"body":"new"}"#).await;
        assert_eq!(reply.status, 204, "{}", String::from_utf8_lossy(&reply.body));
    });
    check("a write of /rest/v1", Box::pin(by_rest).await);
    let by_reset = held.overtaken("held", async {
        held.change_elsewhere().await;
        held.secret.reset_cache_of(&held.table).await;
    });
    check("resetCacheDB", by_reset.await);
    let by_header = held.overtaken("held", async {
        held.change_elsewhere().await;
        let mut anew = Caller::user(&shop, ASHA);
        anew.headers = held.user.headers.clone();
        anew.headers.insert(crate::consts::header::CACHE_CONTROL, "reset_cache");
        assert_eq!(text(&anew.rows(&held.table).await, "body"), "new");
    });
    check("reset_cache", by_header.await);
    assert!(kept.is_empty(), "the old answer was kept after : {kept:#?}");

    // The call of a custom API another one names says nothing of whose code made it, the one of that answer may have : the
    // answer is kept, and goes with the next call.
    let by_custom_api = held.overtaken("of_api", async {
        held.change_elsewhere().await;
        held.secret.custom_api("tells").await;
    });
    assert_eq!(by_custom_api.await, ("old".to_owned(), "old".to_owned()));
    held.secret.custom_api("tells").await;
    assert_eq!(held.ask("of_api").await, "new");
    shop.close().await;
}

/// The place of code which is asked nothing.
#[derive(Debug)]
struct Nowhere;

impl There for Nowhere {
    fn runtime(&self) -> &str {
        "node"
    }

    fn ask<'a>(&'a self, what: &'a str, _of: Bson) -> BoxFuture<'a, Result<Bson, Wrong>> {
        Box::pin(async move { Err(Wrong::said(&format!("nothing is asked here : {what}"))) })
    }
}

/// Code which writes what its own answer depends on : the answer is kept as it always was, until somebody else writes.
/// For the code of a custom API, of a listener of an event it emits, and of a hook of the API of a table, which writes that
/// table or another one the answer holds rows of ; and for a call and a piece of code the agent of a runner hands its
/// server. The code runs in Node.js of this machine.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_whose_own_code_writes_what_it_depends_on_is_kept() {
    if !crate::testing::has_node() {
        return;
    }
    const PORT: &str = "47964";
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let settings = [("AM_SANDBOX_HOST", "local"), ("am__port", PORT)];
    let Some(shop) = Shop::open_with("kept_own", &settings).await else { return };
    let schema = &shop.schema;
    let visits = format!(
        "CREATE TABLE {schema}.visits (id int PRIMARY KEY, body text);
         INSERT INTO {schema}.visits VALUES (1, 'nobody');
         CREATE TABLE {schema}.guests (id int PRIMARY KEY, body text, visit_id int);
         INSERT INTO {schema}.guests VALUES (1, 'nobody', 1);
         GRANT ALL ON ALL TABLES IN SCHEMA {schema} TO authenticated, service_role"
    );
    made(&shop, &visits).await;
    let (notes, visits, guests) = (shop.table("notes"), shop.table("visits"), shop.table("guests"));
    shop.store(collection::INSTANCE_API_SETTINGS, vec![shop.settings(&visits), shop.settings(&guests)]).await;
    let of = |table: &str, more: Document| {
        let mut properties =
            doc! { "id": { "__type": "number", "isPrimaryKey": true }, "body": { "__type": "string" } };
        properties.extend(more);
        doc! {
            "user": shop.account, "instanceName": "supabase", "databaseName": "main", "collectionName": table,
            "properties": properties,
        }
    };
    let of_guests = of(&guests, doc! { "visit_id": { "__type": "number", "table": &visits } });
    shop.store(collection::SCHEMAS, vec![of(&visits, Document::new()), of_guests]).await;

    // Each run of the code writes another text, and answers with it : what is said twice was kept.
    let writes = |table: &str| {
        format!(
            "const body = String(process.hrtime.bigint()); await g.sys.db.gen.updateByIdGen({{ instance: 'supabase', database: 'main', collection: '{table}', id: 1, primaryKey: 'id', updateData: {{ body }}, skipHookRunning: true }});"
        )
    };
    let custom_api = |name: &str, code: String| {
        let mut custom_api = report(&shop, name, "", &[format!("DB:supabase:main:{notes}")]);
        custom_api.insert("functionCodeJS", format!("module.exports = async (g) => {{ {code} }};\n"));
        custom_api
    };
    let custom_apis = vec![
        custom_api("writes", format!("{} return [{{ body }}];", writes(&notes))),
        custom_api(
            "emits",
            "const { outputArr } = await g.sys.system.emitEvent('noted', {}); return [{ body: outputArr[0].output }];"
                .to_owned(),
        ),
        // It says that it wrote, and goes on for a while.
        custom_api(
            "lasts",
            format!("{} await new Promise(done => setTimeout(done, 700)); return [{{ body }}];", writes(&notes)),
        ),
    ];
    shop.store(collection::CUSTOM_APIS, custom_apis).await;
    let listener = format!("module.exports = async (g) => {{ {} return body; }};\n", writes(&notes));
    let event = doc! {
        "user": shop.account, "active": true, "name": "noted",
        "eventListeners": [{ "name": "writes", "apiCodeStrJS": listener }],
    };
    shop.store(collection::EVENTS, vec![event]).await;
    // The hook of the visits writes the visits. The one of the guests, whose answers hold a visit each, does too, after the
    // other one did for that visit.
    let hook = format!(
        "module.exports = async (g) => {{ {} if (Array.isArray(g.res.output)) g.res.output[0].body = body; }};\n",
        writes(&visits)
    );
    let hooks = [&visits, &guests].map(|table| {
        doc! {
            "user": shop.account, "active": true, "instanceName": "supabase", "databaseName": "main",
            "collectionName": table, "preHooks": [],
            "postHooks": [{ "name": "writes", "isActive": true, "hookCodeJS": &hook }],
        }
    });
    shop.store(collection::COLLECTION_HOOKS, hooks.into()).await;

    let secret = Caller::secret(&shop);
    let ask = async |asked: &str| match asked {
        "hook" => text(&secret.rows(&visits).await, "body"),
        "deep" => {
            let deep = doc! { "deep": "visit_id" };
            let answer = secret.of_table(&guests, true, InstanceApiKind::GetAll, deep, Bson::Undefined).await;
            let rows = rows_of(Given::Envelope(answer));
            assert!(rows[0].get_document("visit_id").is_ok(), "{rows:?}");
            text(&rows, "body")
        }
        custom_api => text(&secret.custom_api(custom_api).await, "body"),
    };
    let somebody_writes = async |table: &str| {
        let body = Bson::Document(doc! { "body": "of somebody" });
        // (The hook of the table runs after this write too, and writes once more : for nobody's answer.)
        secret.of_table(table, false, InstanceApiKind::UpdateById, Document::new(), body).await;
    };
    for (asked, table) in [("writes", &notes), ("emits", &notes), ("hook", &visits), ("deep", &visits)] {
        let first = ask(asked).await;
        assert!(first.len() > 5 && first.bytes().all(|byte| byte.is_ascii_digit()), "{asked} : {first}");
        assert_eq!(ask(asked).await, first, "{asked} : its own write does not keep it from being kept");
        somebody_writes(table).await;
        let second = ask(asked).await;
        assert_ne!(second, first, "{asked} : somebody else wrote");
        assert_eq!(ask(asked).await, second, "{asked} : kept again");
    }

    // Its own write, then the one of somebody else while its code still runs : it is not kept.
    let body = async || {
        let read = shop.context.sql(&format!("SELECT body FROM {notes} WHERE id = 1"), &[]).await.expect("read");
        read.rows[0][0].clone().expect("a text")
    };
    let before = body().await;
    let overtakes = async {
        while body().await == before {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        somebody_writes(&notes).await;
    };
    let (first, ()) = tokio::join!(ask("lasts"), overtakes);
    let second = ask("lasts").await;
    assert_ne!(second, first, "somebody else wrote while the code ran");
    assert_eq!(ask("lasts").await, second);

    // What the agent of a runner hands its server : a call, and a piece of code.
    let asked = Asked::of(&shop.app);
    let key = format!("AM:temp:user:{}:instance-api:supabase:main:{notes}:mine", shop.account.to_hex());
    let code = format!("module.exports = async (g) => {{ {} return body; }};\n", writes(&notes));
    let update = doc! {
        "instance": "supabase", "database": "main", "collection": &notes, "id": 1, "primaryKey": "id",
        "updateData": { "body": "handed" },
    };
    for (ids, kept) in [(Some("outer mine"), true), (Some("other"), false), (None, false)] {
        let with_ids = |mut handed: Document| {
            if let Some(ids) = ids {
                handed.insert("forAnswers", ids);
            }
            Bson::Document(handed)
        };
        let call = vec![
            with_ids(doc! { "category": "CUSTOM_APIS", "adminPath": "shop", "req": {} }),
            Bson::String("db.gen.updateByIdGen".to_owned()),
            Bson::Array(vec![Bson::Document(update.clone())]),
        ];
        let run = vec![with_ids(doc! {
            "category": "CUSTOM_APIS", "user": shop.account.to_hex(), "req": {}, "res": { "errors": [] }, "timeoutMs": 60_000,
            "codes": [{ "apiCategory": "CUSTOM_APIS", "code": &code, "runtime": "node", "native": false }],
        })];
        for (api, args) in [(SYS_ELSEWHERE, call), (RUN_ELSEWHERE, run)] {
            let Looked::Nothing(making) = shop.app.answers.look_up(key.clone(), false).await else {
                panic!("{api} : nothing is kept yet");
            };
            making.has_code();
            let answered = asked.call(api, args, Arc::new(Nowhere)).await;
            let answered = answered.outcome.unwrap_or_else(|errors| panic!("{api} : {errors:?}"));
            assert!(answered.as_document().is_none_or(|left| !left.contains_key("thrown")), "{api} : {answered}");
            let answer = Kept { body: "[]".to_owned(), status: Some(200), ..Kept::default() };
            shop.app.answers.put(&making, &answer).await;
            let found = matches!(shop.app.answers.look_up(key.clone(), false).await, Looked::Kept(_));
            assert_eq!(found, kept, "{api} for {ids:?}");
            somebody_writes(&notes).await;
        }
    }
    shop.app.sandboxes.shutdown().await;
    shop.close().await;
    for folder in [format!("sandboxes-{PORT}"), format!("server-{PORT}")] {
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("api-maker").join(folder));
    }
}

/// The settings of a table and of a whole database are saved : what was kept under them goes, the answers which are being
/// made too. Kept answers which came back once they are allowed again would be older than what was written meanwhile.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_is_kept_goes_when_its_settings_are_saved() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_saved").await else { return };
    let (notes, log) = (shop.table("notes"), shop.table("log"));
    let secret = Caller::secret(&shop);
    let settings = shop.app.meta.database().collection::<Document>(collection::INSTANCE_API_SETTINGS);
    let account = shop.account.to_hex();
    let kept = async || {
        let keys = shop.app.answers.listed(&format!("AM:temp:user:{account}:*")).await.expect("Redis");
        [&notes, &log].map(|table| keys.iter().any(|key| key.contains(&format!(":{table}:"))))
    };
    for of_database in [false, true] {
        settings.delete_many(doc! { "user": shop.account }).await.expect("removed");
        let named = if of_database { vec![text_of_database()] } else { vec![notes.clone(), log.clone()] };
        shop.store(collection::INSTANCE_API_SETTINGS, named.iter().map(|table| shop.settings(table)).collect()).await;
        for table in [&notes, &log] {
            secret.rows(table).await;
        }
        assert_eq!(kept().await, [true, true], "of the database : {of_database}");
        off(&shop, &named[0]).await;
        assert_eq!(kept().await, [false, !of_database], "of the database : {of_database}");
    }
    shop.close().await;
}

/// The name the settings of a whole database are stored under.
fn text_of_database() -> String {
    crate::consts::text::DATABASE_SETTINGS.to_owned()
}

/// A table of the schema `public` is the same table with the schema in its name and without it, wherever it is named :
/// by a custom API which depends on it, by a column which refers to it, by who drops what is kept of it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_table_is_found_by_its_name_without_its_schema() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_names").await else { return };
    let items = format!("{}_items", shop.schema);
    let lines = format!("{}_lines", shop.schema);
    let made = format!(
        "CREATE TABLE public.{items} (id int PRIMARY KEY, name text);
         CREATE TABLE public.{lines} (id int PRIMARY KEY, item_id int REFERENCES public.{items});
         INSERT INTO public.{items} VALUES (1, 'old');
         INSERT INTO public.{lines} VALUES (1, 1);
         GRANT ALL ON public.{items}, public.{lines} TO service_role"
    );
    self::made(&shop, &made).await;
    let of = |table: &str, properties: Document| {
        doc! {
            "user": shop.account, "instanceName": "supabase", "databaseName": "main", "collectionName": table,
            "properties": properties,
        }
    };
    let key = || doc! { "__type": "number", "isPrimaryKey": true };
    let of_items = of(&format!("public.{items}"), doc! { "id": key(), "name": { "__type": "string" } });
    // The column names the table without its schema.
    let of_lines =
        of(&format!("public.{lines}"), doc! { "id": key(), "item_id": { "__type": "number", "table": &items } });
    shop.store(collection::SCHEMAS, vec![of_items, of_lines]).await;
    let settings = [&items, &lines].map(|table| shop.settings(&format!("public.{table}")));
    shop.store(collection::INSTANCE_API_SETTINGS, settings.into()).await;
    let depends_on = [format!("DB:supabase:main:{items}")];
    shop.store(collection::CUSTOM_APIS, vec![report(&shop, "of_items", &items, &depends_on)]).await;
    let secret = Caller::secret(&shop);

    let mut stale = Vec::new();
    for by in ["a write", "a write without a schema", "a write by its whole name", "resetCacheDB"] {
        unseen(&shop, &format!("UPDATE public.{items} SET name = 'old'")).await;
        shop.app.answers.remove(&format!("AM:temp:user:{}:*", shop.account.to_hex())).await;
        let of_report = async || text(&secret.custom_api("of_items").await, "name");
        let with_deep = async || {
            let deep = doc! { "deep": "item_id" };
            let answer = secret.of_table(&lines, true, InstanceApiKind::GetAll, deep, Bson::Undefined).await;
            let rows = rows_of(Given::Envelope(answer));
            rows[0].get_document("item_id").expect("the item").get_str("name").expect("its name").to_owned()
        };
        let of_table = async || text(&secret.rows(&items).await, "name");
        let asked = [of_report().await, with_deep().await, of_table().await];
        assert_eq!(asked, ["old", "old", "old"], "{by}");
        let mut check = |what: &str, found: String| {
            if found != "new" {
                stale.push(format!("{what} after {by}"));
            }
        };
        if by != "resetCacheDB" {
            let new = Bson::Document(doc! { "name": "new" });
            let table = if by.ends_with("whole name") { &format!("public.{items}") } else { &items };
            let schema = by == "a write";
            secret.of_table(table, schema, InstanceApiKind::UpdateById, Document::new(), new).await;
            check("the custom API which depends on it", of_report().await);
            check("the rows of a column which refers to it", with_deep().await);
        } else {
            unseen(&shop, &format!("UPDATE public.{items} SET name = 'new'")).await;
            let gone = secret.reset_cache_of(&items).await;
            check(&format!("{gone} keys went : the rows"), of_table().await);
        }
    }
    unseen(&shop, &format!("DROP TABLE public.{lines}, public.{items}")).await;
    shop.close().await;
    assert!(stale.is_empty(), "old rows : {stale:#?}");
}
