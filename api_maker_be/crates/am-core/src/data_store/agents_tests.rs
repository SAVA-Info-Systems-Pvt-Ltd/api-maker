//! The store of API Maker as the agents reach it, for real : a server on a store of its own (the embedded one, or the
//! scratch MongoDB `AM_TEST_STORE` names) with the documents of two accounts, and the store of an agent
//! ([`super::of_an_agent`]) whose asks are answered the way the server answers them ([`crate::agent::Asked`], for what
//! it started the agent of the runner for). What the agent reads, it reads through its own store, as its code does. A
//! token of another account is checked by the server for the agent ([`crate::instance::across`]) : it stands in the
//! sandbox as it does on the server.

use std::sync::Arc;

use am_internal_db::Store;
use am_sandbox::{AgentOf, Called, There};
use bson::oid::ObjectId;
use bson::{Bson, Document, doc};
use futures_util::TryStreamExt as _;
use futures_util::future::BoxFuture;

use crate::app::{App, collection};

/// The runner of an agent : what the server started its agent for, or nothing (no agent was started there).
#[derive(Debug)]
struct Runner(Option<AgentOf>);

impl There for Runner {
    fn runtime(&self) -> &str {
        "node"
    }

    fn ask<'a>(&'a self, what: &'a str, _of: Bson) -> BoxFuture<'a, Result<Bson, am_sandbox::Wrong>> {
        Box::pin(async move { Err(am_sandbox::Wrong::said(&format!("nothing is asked here : {what}"))) })
    }

    fn agent(&self) -> Option<&AgentOf> {
        self.0.as_ref()
    }
}

/// The pipe of an agent to its server : what the agent asks is answered by the server, as a call of its runner.
#[derive(Debug)]
struct Pipe {
    server: crate::agent::Asked,
    runner: Arc<Runner>,
}

impl crate::agent::Backend for Pipe {
    fn ask<'a>(&'a self, api: &'a str, args: Vec<Bson>) -> BoxFuture<'a, Called> {
        Box::pin(async move {
            let there: Arc<dyn There> = Arc::clone(&self.runner) as Arc<dyn There>;
            am_sandbox::call(&self.server, api, args, there).await
        })
    }
}

/// The two accounts of the installation of a test.
struct Accounts {
    server: Arc<App>,
    _root: tempfile::TempDir,
    mine: ObjectId,
    theirs: ObjectId,
    /// A line of the log of the indexes of each.
    my_index: ObjectId,
    their_index: ObjectId,
}

impl Accounts {
    /// A server with two accounts : `shop` (the one of the agents of the tests) and `other`, each with an instance,
    /// a default secret, a default log profile, a custom API and a line of the log of the indexes ; and the settings of
    /// the root user.
    async fn made(name: &str) -> Self {
        Self::made_with(name, &[]).await
    }

    /// [`Accounts::made`] with more settings.
    async fn made_with(name: &str, settings: &[(&str, &str)]) -> Self {
        let more = [&[("am__passDBEncryptDecrypt", crate::testing::DB_KEY)], settings].concat();
        let (server, root) = crate::testing::app_on_store_with(name, &more).await.expect("a store");
        let (mine, theirs) = (ObjectId::new(), ObjectId::new());
        let (my_index, their_index) = (ObjectId::new(), ObjectId::new());
        let store = server.meta.database();
        let person = |id: ObjectId, path: &str| {
            doc! {
                "_id": id, "apiPath": path, "active": true, "userType": "ADMIN", "email": format!("{path}@example.com"),
                "password": format!("hash of {path}"), "mfa": { "secret": path },
                "gitUrlWithCredentials": format!("https://u:p@git/{path}"),
            }
        };
        let insert = |name: &'static str, documents: Vec<Document>| async move {
            store.collection::<Document>(name).insert_many(documents).await.expect("stored");
        };
        insert(collection::USERS, vec![person(mine, "shop"), person(theirs, "other")]).await;
        let of_both = |made: &dyn Fn(ObjectId) -> Document| vec![made(mine), made(theirs)];
        insert(
            collection::SECRETS,
            of_both(&|user| {
                doc! { "user": user, "name": "default", "isDefault": true, "active": true, "keys": user.to_hex() }
            }),
        )
        .await;
        insert(collection::INSTANCES, of_both(&|user| doc! { "user": user, "name": "live", "active": true })).await;
        insert(collection::LOG_PROFILES, of_both(&|user| doc! { "user": user, "isDefault": true, "active": true }))
            .await;
        insert(collection::CUSTOM_APIS, of_both(&|user| doc! { "user": user, "name": "orders", "active": true })).await;
        insert(
            collection::INDEX_CREATE_LOGS,
            vec![
                doc! { "_id": my_index, "user": mine, "name": "ix_orders_status" },
                doc! { "_id": their_index, "user": theirs, "name": "ix_orders_status" },
            ],
        )
        .await;
        insert(
            collection::ROOT_USER_SETTINGS,
            vec![doc! {
                "active": true, "passJWTOfAPIUsers": "the secret of the tokens", "jwtTokenExpiresInSeconds": 60,
                "logDatabaseConnectionString": "mongodb://logs:password@logs/am_logs",
                "rootUserCommunicationToken": "the token of the root",
            }],
        )
        .await;
        Self { server, _root: root, mine, theirs, my_index, their_index }
    }

    /// The store of an agent the server started for `agent` (the main one, or the one of the logs : `logs`).
    fn store_of(&self, agent: Option<AgentOf>, logs: bool) -> Store {
        let pipe = Pipe { server: crate::agent::Asked::of(&self.server), runner: Arc::new(Runner(agent)) };
        super::of_an_agent(Arc::new(pipe), logs)
    }

    /// The agent of the sandbox of `shop`.
    fn sandbox(&self) -> AgentOf {
        AgentOf { account: self.mine.to_hex(), native: false }
    }

    /// The documents of a collection as the server has them.
    async fn kept(&self, name: &str, filter: Document) -> Vec<Document> {
        let found = self.server.meta.database().collection::<Document>(name).find(filter).await.expect("read");
        found.try_collect().await.expect("read")
    }
}

/// The secret the tokens of the installation of the tests of tokens across accounts are signed with.
const SECRET_OF_TOKENS: &str = "the secret of the tokens";

impl Accounts {
    /// The agent of the sandbox of `shop`, with what the code of the account runs with : a store and a server which
    /// are its server, through the pipe of its runner.
    fn agent(&self) -> Arc<App> {
        self.agent_as(self.sandbox())
    }

    /// The agent the server started for `agent` (the sandbox of an account, or a runner of the machine of the server),
    /// with what the code runs with : a store and a server which are its server, through the pipe of its runner.
    fn agent_as(&self, agent: AgentOf) -> Arc<App> {
        let (native, account) = (agent.native, agent.account.clone());
        let runner = Arc::new(Runner(Some(agent)));
        let pipe: Arc<dyn crate::agent::Backend> =
            Arc::new(Pipe { server: crate::agent::Asked::of(&self.server), runner });
        let meta = Arc::new(am_meta::MetaStore::new(super::of_an_agent(Arc::clone(&pipe), false)));
        // As an agent starts : nothing is kept until the changes of the other processes are heard.
        meta.cache().set_enabled(false);
        let agent = if native {
            crate::agent::Agent::of_a_native_runner(pipe)
        } else {
            crate::agent::Agent::of_a_sandbox(&account, pipe)
        };
        App::for_agent(Arc::clone(&self.server.settings), meta, Arc::new(agent))
    }

    /// The root user lets tokens go across accounts (`allowApiUserTokenAcrossAdminUsers`), or not, and signs the tokens
    /// with [`SECRET_OF_TOKENS`] : as it saves its settings.
    async fn tokens_across_accounts(&self, allowed: bool) {
        let key = &self.server.settings.am.pass_db_encrypt_decrypt;
        let secret = am_crypto::fixed_iv::encrypt(SECRET_OF_TOKENS, key).expect("a key of the right length");
        let set = doc! { "$set": { "passJWTOfAPIUsers": secret, "allowApiUserTokenAcrossAdminUsers": allowed } };
        let root = self.server.meta.database().collection::<Document>(collection::ROOT_USER_SETTINGS);
        root.update_one(doc! { "active": true }, set).await.expect("saved");
        self.server.meta.cache().invalidate(collection::ROOT_USER_SETTINGS);
    }
}

/// `claims` signed with `secret`, as the tokens of the installation are signed.
fn signed(app: &App, claims: &Document, secret: &str) -> String {
    let mut said = serde_json::Map::new();
    for (name, value) in claims {
        said.insert(name.clone(), serde_json::from_str(&am_value::json::to_string(value)).expect("JSON"));
    }
    let now = bson::DateTime::now().timestamp_millis() / 1000;
    am_crypto::jwt::sign(&said, secret.as_bytes(), &crate::sites::users::sign_options(app, 3600.0), now)
        .expect("signed")
}

/// What a store of an agent answered : the text of its error.
fn refusal<T: std::fmt::Debug>(answered: Result<T, am_internal_db::Error>) -> String {
    answered.expect_err("refused").to_string()
}

async fn all(store: &Store, name: &str, filter: Document) -> Vec<Document> {
    let found = store.collection::<Document>(name).find(filter).await.expect("read");
    found.try_collect().await.expect("read")
}

#[tokio::test]
async fn the_agent_of_a_sandbox_reads_the_documents_of_its_account_only() {
    let accounts = Accounts::made("agent_store_reads").await;
    let store = accounts.store_of(Some(accounts.sandbox()), false);
    let (mine, theirs) = (accounts.mine, accounts.theirs);

    // Whatever the filter says, the documents of the other account are not there.
    for name in [collection::INSTANCES, collection::SECRETS, collection::LOG_PROFILES, collection::CUSTOM_APIS] {
        let found = all(&store, name, doc! {}).await;
        assert_eq!(found.len(), 1, "{name}");
        assert_eq!(found[0].get_object_id("user").ok(), Some(mine), "{name}");
        assert!(all(&store, name, doc! { "user": theirs }).await.is_empty(), "{name}");
        let either = doc! { "$or": [{ "user": theirs }, { "user": mine }] };
        assert_eq!(all(&store, name, either).await.len(), 1, "{name}");
        let count = store.collection::<Document>(name).count_documents(doc! {}).await.expect("counted");
        assert_eq!(count, 1, "{name}");
    }
    let indexes = store.collection::<Document>(collection::INDEX_CREATE_LOGS);
    assert!(indexes.find_one(doc! { "_id": accounts.their_index }).await.expect("read").is_none());
    assert!(indexes.find_one(doc! { "_id": accounts.my_index }).await.expect("read").is_some());

    // Its own person, by its path or its id, without what an agent never needs ; never the other one.
    let users = store.collection::<Document>(collection::USERS);
    let me = users.find_one(doc! { "apiPath": "shop", "active": true }).await.expect("read").expect("the account");
    assert_eq!(me.get_object_id("_id").ok(), Some(mine));
    for hidden in ["password", "mfa", "gitUrlWithCredentials"] {
        assert!(!me.contains_key(hidden), "{hidden} : {me}");
    }
    assert_eq!(me.get_str("email").ok(), Some("shop@example.com"));
    for filter in
        [doc! { "apiPath": "other" }, doc! { "_id": theirs }, doc! { "userType": "ADMIN", "_id": { "$ne": mine } }]
    {
        assert!(users.find_one(filter.clone()).await.expect("read").is_none(), "{filter}");
    }
    assert_eq!(all(&store, collection::USERS, doc! {}).await.len(), 1);
    // Nor can a filter look at what is hidden.
    let probe = users.find_one(doc! { "_id": mine, "password": { "$regex": "^hash" } }).await;
    assert!(refusal(probe).contains("may not look at 'password'"));

    // The settings of the root user : the installation's, without the credentials of other services.
    let root = store.collection::<Document>(collection::ROOT_USER_SETTINGS);
    let settings = root.find_one(doc! { "active": true }).await.expect("read").expect("the settings");
    assert_eq!(settings.get_str("passJWTOfAPIUsers").ok(), Some("the secret of the tokens"));
    assert_eq!(settings.get_i32("jwtTokenExpiresInSeconds").ok(), Some(60));
    for hidden in ["logDatabaseConnectionString", "rootUserCommunicationToken"] {
        assert!(!settings.contains_key(hidden), "{hidden} : {settings}");
    }

    // What the code of an agent reads, read through the store of the agent : the same.
    let app = App::new(Arc::clone(&accounts.server.settings), Arc::new(am_meta::MetaStore::new(store)));
    app.meta.ping().await.expect("the server answers a ping");
    let account = app.account_of_path("shop").await.expect("read").expect("the account");
    assert_eq!(account.get_object_id("_id").ok(), Some(mine));
    assert!(app.account_of_path("other").await.expect("read").is_none());
    assert!(app.person_of_path("other").await.expect("read").is_none());
    let secret = crate::instance::context::default_secret(&app, mine).await.expect("read").expect("the secret");
    assert_eq!(secret.get_str("keys").ok(), Some(mine.to_hex().as_str()));
    assert!(crate::instance::context::default_secret(&app, theirs).await.expect("read").is_none());
    assert!(crate::logs::default_profile(&app, mine).await.is_some());
    assert!(crate::logs::default_profile(&app, theirs).await.is_none());
}

#[tokio::test]
async fn an_agent_can_not_touch_the_system_collections() {
    let accounts = Accounts::made("agent_store_system").await;
    let store = accounts.store_of(Some(accounts.sandbox()), false);
    let mine = accounts.mine;
    let of = |name: &str| store.collection::<Document>(name);

    let refused = [
        // The persons : not one more, not one changed, not even its own.
        refusal(of(collection::USERS).insert_one(doc! { "_id": ObjectId::new(), "userType": "ROOT" }).await),
        refusal(of(collection::USERS).update_one(doc! { "_id": mine }, doc! { "$set": { "userType": "ROOT" } }).await),
        refusal(of(collection::USERS).delete_many(doc! {}).await),
        // The secrets, the settings of the root user, the code of the account.
        refusal(of(collection::SECRETS).update_many(doc! { "user": mine }, doc! { "$set": { "keys": "x" } }).await),
        refusal(of(collection::SECRETS).insert_one(doc! { "user": mine, "name": "mine" }).await),
        refusal(of(collection::SECRETS).drop().await),
        refusal(
            of(collection::ROOT_USER_SETTINGS)
                .update_one(doc! { "active": true }, doc! { "$set": { "passJWTOfAPIUsers": "x" } })
                .await,
        ),
        refusal(of(collection::CUSTOM_APIS).insert_one(doc! { "user": mine, "name": "planted", "active": true }).await),
        refusal(of(collection::INSTANCES).delete_many(doc! { "user": mine }).await),
        // The rest of the installation.
        refusal(of(collection::USER_SESSIONS).find_one(doc! {}).await),
        refusal(of("am_store_info").find_one(doc! {}).await),
        // Reads otherwise than a find or a count.
        refusal(of(collection::SECRETS).aggregate([doc! { "$match": {} }]).await),
        refusal(of(collection::USERS).distinct("email", doc! {}).await),
        refusal(of(collection::SECRETS).find_one(doc! { "$where": "true" }).await),
    ];
    for refused in refused {
        assert!(refused.starts_with("An agent may"), "{refused}");
    }

    // Nothing changed on the server.
    let persons = accounts.kept(collection::USERS, doc! {}).await;
    assert_eq!(persons.len(), 2);
    assert!(persons.iter().all(|person| person.get_str("userType").ok() == Some("ADMIN")));
    let secrets = accounts.kept(collection::SECRETS, doc! {}).await;
    assert_eq!(secrets.len(), 2);
    assert!(secrets.iter().all(|secret| secret.get_str("keys").ok() != Some("x")));
    assert_eq!(accounts.kept(collection::INSTANCES, doc! {}).await.len(), 2);
    assert_eq!(accounts.kept(collection::CUSTOM_APIS, doc! {}).await.len(), 2);
    let root = accounts.kept(collection::ROOT_USER_SETTINGS, doc! {}).await;
    assert_eq!(root[0].get_str("passJWTOfAPIUsers").ok(), Some("the secret of the tokens"));
}

#[tokio::test]
async fn what_the_requests_of_an_agent_leave_behind_them_is_still_written_for_its_account() {
    let accounts = Accounts::made("agent_store_writes").await;
    let store = accounts.store_of(Some(accounts.sandbox()), false);
    let (mine, theirs) = (accounts.mine, accounts.theirs);
    let of = |name: &str| store.collection::<Document>(name);

    // The log of an index code made : of the account only.
    let indexes = of(collection::INDEX_CREATE_LOGS);
    let index = doc! { "user": mine, "name": "ix_orders_total", "instanceName": "live", "indexOperation": "CREATE" };
    indexes.insert_one(index).await.expect("noted");
    let made = indexes.insert_many([doc! { "user": mine, "name": "ix_a" }]).ordered(false).await;
    assert_eq!(made.expect("made").inserted_ids.len(), 1);
    assert!(refusal(indexes.insert_one(doc! { "user": theirs, "name": "ix_b" }).await).contains("of its own account"));
    assert!(refusal(indexes.insert_one(doc! { "name": "ix_c" }).await).contains("of its own account"));
    // What it wrote stays as it wrote it : no update, even of its own line.
    let changed = indexes.update_one(doc! { "_id": accounts.my_index }, doc! { "$set": { "name": "ix_d" } }).await;
    assert!(refusal(changed).contains("may not run 'update' on 'am_index_create_logs'"));

    // As the server has them.
    let kept = accounts.kept(collection::INDEX_CREATE_LOGS, doc! {}).await;
    assert_eq!(kept.len(), 4);
    assert_eq!(kept.iter().filter(|line| line.get_object_id("user").ok() == Some(mine)).count(), 3);
    let first = kept.iter().find(|line| line.get_object_id("_id").ok() == Some(accounts.my_index));
    assert_eq!(first.and_then(|line| line.get_str("name").ok()), Some("ix_orders_status"), "untouched");

    // The entries of the logs, into the store of the logs : of the account only, and never read back.
    let logs = accounts.store_of(Some(accounts.sandbox()), true);
    let entries = logs.collection::<Document>(crate::logs::store::ENTRIES);
    let entry = |user: ObjectId| doc! { "user": user, "apiPath": "shop", "statusCode": 200 };
    let written = entries.insert_many([entry(mine), entry(mine)]).ordered(false).await;
    match accounts.server.logs.database(&accounts.server).await {
        Some(of_the_logs) => {
            written.expect("written");
            let kept = of_the_logs.collection::<Document>(crate::logs::store::ENTRIES).count_documents(doc! {}).await;
            assert_eq!(kept.expect("counted"), 2);
            assert!(refusal(entries.insert_many([entry(mine), entry(theirs)]).await).contains("of its own account"));
            assert!(refusal(entries.find_one(doc! { "user": mine }).await).contains("may not read 'am_logs'"));
        }
        // A server on MongoDB has a store of the logs only when a setting names one.
        None => assert!(refusal(written).contains("keeps no logs")),
    }
}

#[tokio::test]
async fn the_agent_of_a_runner_of_the_machine_of_the_server_works_for_every_account_by_the_same_rules() {
    let accounts = Accounts::made("agent_store_native").await;
    let store = accounts.store_of(Some(AgentOf { account: String::new(), native: true }), false);
    let of = |name: &str| store.collection::<Document>(name);
    // The code of every account runs in its runner.
    assert_eq!(of(collection::INSTANCES).count_documents(doc! {}).await.expect("counted"), 2);
    assert_eq!(all(&store, collection::USERS, doc! {}).await.len(), 2);
    of(collection::INDEX_CREATE_LOGS).insert_one(doc! { "user": accounts.theirs, "name": "ix_x" }).await.expect("made");
    // Never what an agent does not do, nor what it does not need.
    let person = of(collection::USERS).find_one(doc! { "apiPath": "other" }).await.expect("read").expect("the person");
    assert!(!person.contains_key("password"));
    let changed =
        of(collection::USERS).update_one(doc! { "_id": accounts.mine }, doc! { "$set": { "userType": "ROOT" } });
    assert!(refusal(changed.await).contains("may not run 'update' on 'am_users'"));
    assert!(refusal(of(collection::SECRETS).drop().await).starts_with("An agent may"));
}

#[tokio::test]
async fn a_runner_the_server_started_for_no_account_is_answered_nothing() {
    let accounts = Accounts::made("agent_store_nobody").await;
    // No agent was started in the runner : what asks there is no agent of the server.
    let unknown = accounts.store_of(None, false);
    assert!(refusal(unknown.ping().await).contains("only for the agent of a runner it started"));
    assert!(
        refusal(unknown.collection::<Document>(collection::INSTANCES).find_one(doc! {}).await).contains("only for")
    );
    // The agent of a sandbox started for no account.
    let nobody = accounts.store_of(Some(AgentOf { account: String::new(), native: false }), false);
    assert!(refusal(nobody.ping().await).contains("started for no account"));
    // What the server tells an agent it runs in is what it is answered for.
    let told = |native: &str| {
        format!(
            r#"{{"account":"{}","environment":"node","runtime":"node","port":4400{native}}}"#,
            accounts.mine.to_hex()
        )
    };
    assert_eq!(AgentOf::of_told(told("").as_bytes()), accounts.sandbox());
    let native = AgentOf::of_told(br#"{"account":"","environment":"","runtime":"node","port":0,"native":true}"#);
    assert_eq!(native, AgentOf { account: String::new(), native: true });
    assert_eq!(AgentOf::of_told(b"not JSON"), AgentOf::default());
}

/// What a runner said to the server through its link, until `wanted` is in it : the frames it was told.
async fn told_until(told: &parking_lot::Mutex<Vec<String>>, wanted: &str) -> String {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        if let Some(found) = told.lock().iter().find(|frame| frame.contains(wanted)) {
            return found.clone();
        }
        assert!(tokio::time::Instant::now() < deadline, "never told {wanted} : {:?}", told.lock());
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
}

/// The link of a runner of a sandbox, as the server has it ([`am_sandbox::Link`], a runner in this process) : the
/// account the server answers its agent for is the one it started the agent for, not one the agent names.
#[tokio::test]
async fn the_server_answers_the_agent_of_a_runner_for_the_account_it_started_it_for() {
    let accounts = Accounts::made("agent_store_link").await;
    let told: Arc<parking_lot::Mutex<Vec<String>>> = Arc::default();
    let deliver: Arc<dyn Fn(Vec<u8>) + Send + Sync> = {
        let told = Arc::clone(&told);
        Arc::new(move |message: Vec<u8>| told.lock().push(String::from_utf8_lossy(&message).into_owned()))
    };
    let hello = am_sandbox::Hello { agent: Some("a build".to_owned()), ..am_sandbox::Hello::default() };
    let link = Arc::new(am_sandbox::Link::here(deliver, "node", hello, None));
    let sandbox =
        format!(r#"{{"account":"{}","environment":"node","runtime":"node","port":4400}}"#, accounts.mine.to_hex());
    let asks: Arc<dyn am_sandbox::Calls> = Arc::new(crate::agent::Asked::of(&accounts.server));
    let starting = {
        let link = Arc::clone(&link);
        let patience = std::time::Duration::from_secs(10);
        tokio::spawn(async move { link.start_agent(b"{}", sandbox.as_bytes(), Some(asks), patience).await })
    };
    told_until(&told, r#""t":"agent""#).await;
    link.hear(br#"{"t":"agent","ok":true}"#.to_vec());
    starting.await.expect("the start").expect("the agent started");

    // The agent asks for every instance, and names the other account : it gets the instance of its own.
    let call = |id: u32, operation: &str| {
        let theirs = accounts.theirs.to_hex();
        let ask = format!(r#"{{"store":"main","account":"{theirs}","native":true,"operation":{operation}}}"#);
        format!(r#"{{"t":"call","id":{id},"api":"agent.store","args":[{ask}]}}"#).into_bytes()
    };
    link.hear(call(7, r#"{"op":"find","collection":"am_instances","filter":{}}"#));
    let answer = told_until(&told, r#""t":"result","id":7"#).await;
    assert!(answer.contains(&accounts.mine.to_hex()), "{answer}");
    assert!(!answer.contains(&accounts.theirs.to_hex()), "{answer}");
    // Nor does it write what an agent may not.
    let set = r#"{"op":"update","collection":"am_users","filter":{},"update":{"$set":{"userType":"ROOT"}},"multi":true,"upsert":false}"#;
    link.hear(call(8, set));
    let answer = told_until(&told, r#""t":"result","id":8"#).await;
    assert!(answer.contains("An agent may not run 'update' on 'am_users'"), "{answer}");
    let persons = accounts.kept(collection::USERS, doc! {}).await;
    assert!(persons.iter().all(|person| person.get_str("userType").ok() == Some("ADMIN")));
}

/// The root user lets tokens go across accounts : the token of an API user of another account stands in a sandbox for
/// the API user of that name, with the same password, as it does on the server. The agent reads nothing of the other
/// account for it : its server checks the token, for the account it started the agent for.
#[tokio::test]
async fn a_token_of_an_api_user_of_another_account_stands_in_a_sandbox_as_on_the_server() {
    let accounts = Accounts::made("agent_store_across_api_users").await;
    accounts.tokens_across_accounts(true).await;
    let (server, mine, theirs) = (&accounts.server, accounts.mine, accounts.theirs);
    // `reader` has the same password in both accounts, `writer` another one, `solo` is theirs alone.
    let key = &server.settings.am.pass_db_encrypt_decrypt;
    let api_user = |user: ObjectId, name: &str, password: &str| {
        doc! {
            "_id": ObjectId::new(), "guid": format!("guid-{name}-{user}"), "username": name, "user": user,
            "active": true, "password": am_crypto::fixed_iv::encrypt(password, key).expect("a key of the right length"),
            "apiUserPasswordChangedAt": bson::DateTime::from_millis(1_791_080_503_959),
        }
    };
    let users = [
        api_user(mine, "reader", "the same password"),
        api_user(theirs, "reader", "the same password"),
        api_user(mine, "writer", "the password of shop"),
        api_user(theirs, "writer", "the password of other"),
        api_user(theirs, "solo", "the password of solo"),
    ];
    let stored = server.meta.database().collection::<Document>(collection::API_USERS);
    stored.insert_many(users.clone()).await.expect("stored");
    // The token of an API user, as `get-token` makes it.
    let token_of = |api_user: &Document, secret: &str| {
        let claims: Document = ["username", "apiUserPasswordChangedAt", "user", "guid"]
            .into_iter()
            .map(|name| (name.to_owned(), api_user.get(name).cloned().expect("a field of the API user")))
            .collect();
        signed(server, &claims, secret)
    };
    let (reader, writer, solo) = (
        token_of(&users[1], SECRET_OF_TOKENS),
        token_of(&users[3], SECRET_OF_TOKENS),
        token_of(&users[4], SECRET_OF_TOKENS),
    );
    let sandbox = accounts.agent();
    let lets_through = async |app: &App, token: &str| {
        crate::instance::access::lets_code_through(app, mine, token).await.expect("checked")
    };

    // The token of `reader` of the other account stands for `reader` of `shop`, in the sandbox as on the server.
    assert!(lets_through(server, &reader).await, "on the server");
    assert!(lets_through(&sandbox, &reader).await, "in the sandbox");
    // Another password, no API user of that name : neither here nor there.
    for token in [&writer, &solo] {
        assert!(!lets_through(server, token).await, "on the server");
        assert!(!lets_through(&sandbox, token).await, "in the sandbox");
    }
    // The sandbox still reads nothing of the other account.
    assert!(sandbox.find(collection::API_USERS, doc! { "user": theirs }).await.expect("read").is_empty());

    // The server answers for the account it started the agent for, with the token it reads itself : an API user of
    // another account, or a token it did not sign, stands for nothing.
    let id_of = |api_user: &Document| api_user.get_object_id("_id").expect("an id");
    let ask = |token: &str, api_user: ObjectId| doc! { "token": token, "apiUser": api_user };
    let sandbox_of_shop = accounts.sandbox();
    let answer = async |asked: Document| {
        let checked = crate::instance::across::for_an_agent(server, Some(&sandbox_of_shop), &asked).await;
        checked.expect("answered").expect("checked")
    };
    assert_eq!(answer(ask(&reader, id_of(&users[0]))).await, Bson::Boolean(true));
    assert_eq!(answer(ask(&reader, id_of(&users[1]))).await, Bson::Boolean(false), "an API user of theirs");
    let forged = token_of(&users[1], "another secret");
    assert_eq!(answer(ask(&forged, id_of(&users[0]))).await, Bson::Boolean(false), "a token of no installation");
    // Only the agent of a sandbox started for an account is answered, and only about an API user or a provider.
    let asked = ask(&reader, id_of(&users[0]));
    for (agent, said) in [
        (None, "only for the agent of a sandbox"),
        (Some(AgentOf { account: mine.to_hex(), native: true }), "only for the agent of a sandbox"),
        (Some(AgentOf { account: String::new(), native: false }), "started for no account"),
    ] {
        let refused = crate::instance::across::for_an_agent(server, agent.as_ref(), &asked).await;
        assert!(refused.expect_err("refused").contains(said), "{agent:?}");
    }
    let neither =
        crate::instance::across::for_an_agent(server, Some(&sandbox_of_shop), &doc! { "token": &reader }).await;
    assert!(neither.expect_err("refused").contains("names neither"));

    // The setting off : the token stands for nobody of `shop`, here or there.
    accounts.tokens_across_accounts(false).await;
    assert!(!lets_through(server, &reader).await, "on the server");
    assert!(!lets_through(&sandbox, &reader).await, "in the sandbox");
}

/// The same for the token of a user of the table of a provider of another account : the server reads the table of the
/// other account, and answers the user of that name of the table of `shop`, which the sandbox reads it from, as the
/// server does. Needs `AM_TEST_MONGODB` (the databases of the instances of both accounts).
#[tokio::test]
async fn a_token_of_a_user_of_a_table_of_another_account_stands_in_a_sandbox_as_on_the_server() {
    let Ok(instances) = std::env::var("AM_TEST_MONGODB") else { return };
    let accounts = Accounts::made("agent_store_across_tables").await;
    accounts.tokens_across_accounts(true).await;
    let (server, mine, theirs) = (&accounts.server, accounts.mine, accounts.theirs);
    // Each account has a table of customers in a database of its own, and a provider of tokens of its users : `alice`
    // has the same password in both, `bob` another one.
    let client = crate::testing::mongodb_of_instances().await;
    let store = server.meta.database();
    let mut databases = Vec::new();
    for (user, path) in [(mine, "shop"), (theirs, "other")] {
        let database = format!("am_across_{path}_{}", std::process::id());
        let instance = doc! {
            "_id": ObjectId::new(), "user": user, "active": true, "name": "customers_db", "type": "MONGO_DB",
            "connectionStringForTesting": &instances,
        };
        store.collection::<Document>(collection::INSTANCES).insert_one(instance).await.expect("the instance");
        let provider = doc! {
            "_id": ObjectId::new(), "guid": format!("customers-{path}"), "name": "customers", "user": user, "active": true,
            "generatorType": "DB_TOKEN_GENERATOR", "instance": "customers_db", "database": &database,
            "collection": "customers", "usernameColumn": "email", "passwordColumn": "password",
            "passwordChangedAtColumn": "password_changed_at", "select": "of",
        };
        store.collection::<Document>(collection::AUTH_PROVIDERS).insert_one(provider).await.expect("the provider");
        let customers = client.database(&database).collection::<Document>("customers");
        customers.drop().await.expect("a table of the test's own");
        let rows = [
            doc! { "email": "alice@shop.test", "password": "the same password", "of": path },
            doc! { "email": "bob@shop.test", "password": format!("the password of bob of {path}"), "of": path },
        ];
        customers.insert_many(rows).await.expect("the customers");
        databases.push(database);
    }
    server.meta.cache().invalidate_all();
    let token_of = |email: &str| {
        let claims = doc! {
            crate::instance::providers::PROVIDER_OF_TOKEN: "customers",
            crate::instance::providers::ACCOUNT_OF_TOKEN: theirs.to_hex(),
            "email": email,
        };
        signed(server, &claims, SECRET_OF_TOKENS)
    };
    // The user of `shop` a token stands for, as a connection of web socket events of `shop` asks for it.
    let user_of = async |app: &Arc<App>, token: &str| {
        let person = app.find_one(collection::USERS, doc! { "_id": mine }).await.expect("read").expect("the account");
        let am = crate::instance::context::of_account(app, person).await.expect("the account");
        let providers =
            app.find(collection::AUTH_PROVIDERS, doc! { "user": mine, "active": true }).await.expect("read");
        let asked: Vec<&Arc<Document>> = providers.iter().collect();
        let claims = crate::instance::access::claims_of(app, token).await.expect("read").expect("a token");
        let found = crate::instance::providers::socket_user_of_token(app, &am, &asked, (token, &claims), mine).await;
        found.map(|(row, _)| row)
    };
    let sandbox = accounts.agent();
    let (alice, bob) = (token_of("alice@shop.test"), token_of("bob@shop.test"));

    // `alice` of the other account stands for `alice` of `shop`, in the sandbox as on the server.
    let on_the_server = user_of(server, &alice).await.expect("alice of shop");
    assert_eq!(on_the_server.as_document().and_then(|row| row.get_str("of").ok()), Some("shop"), "{on_the_server}");
    assert_eq!(user_of(&sandbox, &alice).await.expect("alice of shop"), on_the_server, "in the sandbox");
    // `bob` has another password : the same refusal here and there.
    let refused = user_of(server, &bob).await.expect_err("another password");
    assert_eq!(user_of(&sandbox, &bob).await.expect_err("another password"), refused, "in the sandbox");
    // The setting off : the token is one of no provider of `shop`, here and there.
    accounts.tokens_across_accounts(false).await;
    let refused = user_of(server, &alice).await.expect_err("tokens stay in their account");
    assert_eq!(user_of(&sandbox, &alice).await.expect_err("tokens stay in their account"), refused, "in the sandbox");

    for database in databases {
        client.database(&database).drop().await.expect("the database of the test is removed");
    }
}

/// The agent of a sandbox asks its server to run code and to answer calls of `g.sys` (`agent.run`, `agent.sys`) for the
/// account of its sandbox only : an ask which names another account is refused, whatever the agent says. Its own
/// account is answered as before : as the agent of a runner of the machine of the server is answered, which runs the
/// code of every account and is answered for any of them.
#[tokio::test]
async fn the_server_runs_code_and_g_sys_for_the_account_of_the_sandbox_only() {
    use crate::agent::Backend as _;
    let accounts = Accounts::made("agent_store_asks_of_account").await;
    let (mine, theirs) = (accounts.mine, accounts.theirs);
    let pipe_of = |agent: AgentOf| Pipe {
        server: crate::agent::Asked::of(&accounts.server),
        runner: Arc::new(Runner(Some(agent))),
    };
    let (sandbox, native) = (pipe_of(accounts.sandbox()), pipe_of(AgentOf { account: String::new(), native: true }));
    let nobody = pipe_of(AgentOf { account: String::new(), native: false });
    // The pieces of code of a request of an account : none here, what matters is the account they are run for.
    let run = |user: ObjectId| {
        let asked = doc! {
            "category": "CUSTOM_APIS", "user": user.to_hex(), "codes": [], "req": {}, "res": {}, "asIs": false,
            "timeoutMs": 1000,
        };
        vec![Bson::Document(asked)]
    };
    // A call of `g.sys` of the code of the account `admin_path`, on a request of the account `of_request`.
    let sys = |admin_path: &str, of_request: &str| {
        let of = doc! {
            "category": "CUSTOM_APIS", "adminPath": admin_path, "quiet": true,
            "req": { "params": { "apiPath": of_request }, "headers": {} },
        };
        let changes = doc! { "changes": [], "dryRun": true };
        vec![
            Bson::Document(of),
            Bson::String(crate::sys::RECORDED_CHANGES.to_owned()),
            Bson::Array(vec![changes.into()]),
        ]
    };
    let said = |called: &Called| match &called.outcome {
        Err(errors) => {
            errors.iter().filter_map(Bson::as_document).filter_map(|error| error.get_str("message").ok()).collect()
        }
        Ok(_) => String::new(),
    };
    let run_of_another = "The server runs the code of the account of a sandbox only";
    let sys_of_another = "is the path of another account";

    // The account of the sandbox : answered as the agent of a runner of the machine of the server is answered.
    for (api, args) in [
        (crate::agent::RUN_ELSEWHERE, run(mine)),
        (crate::agent::SYS_ELSEWHERE, sys("shop", "shop")),
        (crate::agent::SYS_ELSEWHERE, sys("shop", "")),
        // A path of no account opens no other account : `g.sys` says what it says of it, as before.
        (crate::agent::SYS_ELSEWHERE, sys("nobody", "")),
    ] {
        let (here, there) = (sandbox.ask(api, args.clone()).await, native.ask(api, args.clone()).await);
        assert_eq!(here.outcome, there.outcome, "{api} {args:?}");
        assert!(!said(&here).contains("another account"), "{}", said(&here));
    }
    // Another account, by the account of the code or by the path of the request : refused for the sandbox only.
    for (api, args, refusal) in [
        (crate::agent::RUN_ELSEWHERE, run(theirs), run_of_another),
        (crate::agent::SYS_ELSEWHERE, sys("other", ""), sys_of_another),
        (crate::agent::SYS_ELSEWHERE, sys("other", "other"), sys_of_another),
        (crate::agent::SYS_ELSEWHERE, sys("shop", "other"), sys_of_another),
    ] {
        let refused = sandbox.ask(api, args.clone()).await;
        assert!(said(&refused).contains(refusal), "{api} {args:?} : {}", said(&refused));
        let answered = native.ask(api, args.clone()).await;
        assert!(!said(&answered).contains("another account"), "{api} {args:?} : {}", said(&answered));
        // The agent of a sandbox started for no account is answered nothing.
        let refused = nobody.ask(api, args).await;
        assert!(said(&refused).contains("started for no account"), "{}", said(&refused));
    }
}

/// The admin panel sends the code of an API it tests with its token (API Testing : `authorization`), and the calls of
/// `g.sys` of that code carry it : the agent of the runner the code runs in checks it as the server does
/// ([`crate::instance::fill::admin_panel`]). An agent is not given the passwords of the persons ([`super::agents`]) :
/// its server checks the person of the token for it, and says only what the check gave. A token of the panel was
/// answered « Password changed. » in every agent, a token of a developer « Cannot read properties of null » in a
/// sandbox (its person is not one the sandbox reads).
#[tokio::test]
async fn a_token_of_the_admin_panel_stands_in_an_agent_as_on_the_server() {
    use crate::sites::PersonRefused;
    let accounts = Accounts::made("agent_store_panel_tokens").await;
    let (server, mine, theirs) = (&accounts.server, accounts.mine, accounts.theirs);
    // A developer of `shop` : a person of the account, with a document of its own.
    let developer = doc! {
        "_id": ObjectId::new(), "user": mine, "userType": "DEVELOPER", "active": true, "email": "developer@example.com",
        "password": "hash of the developer",
    };
    server.meta.database().collection::<Document>(collection::USERS).insert_one(developer).await.expect("stored");
    let person = async |filter: Document| accounts.kept(collection::USERS, filter).await.remove(0);
    let token_of = async |person: &Document| crate::sites::users::person_token(server, person).await.expect("a token");
    let admin = token_of(&person(doc! { "_id": mine }).await).await;
    let of_developer = token_of(&person(doc! { "email": "developer@example.com" }).await).await;
    let of_other = token_of(&person(doc! { "_id": theirs }).await).await;
    let (sandbox, native) = (accounts.agent(), accounts.agent_as(AgentOf { account: String::new(), native: true }));
    let agents = [("the sandbox", &sandbox), ("the native runner", &native)];
    let checked = async |app: &App, token: &str| {
        crate::sites::person_of_token(app, token).await.map(|claims| claims.get_str("email").map(str::to_owned).ok())
    };

    // A person of the account, an administrator or a developer, and a person of another account (the server lets the
    // token of any person of the panel through) : the same claims in an agent as on the server.
    for (token, email) in
        [(&admin, "shop@example.com"), (&of_developer, "developer@example.com"), (&of_other, "other@example.com")]
    {
        assert_eq!(checked(server, token).await, Ok(Some(email.to_owned())), "{email} on the server");
        for (name, agent) in agents {
            assert_eq!(checked(agent, token).await, Ok(Some(email.to_owned())), "{email} in {name}");
        }
    }
    // The request of the code goes through the gate of the panel : a request of the panel, in an agent as on the
    // server.
    for (name, app) in [("the server", server), ("the sandbox", &sandbox), ("the native runner", &native)] {
        let mut request = crate::request::ApiRequest {
            headers: doc! { "authorization": &admin },
            ..crate::request::ApiRequest::default()
        };
        assert!(crate::instance::fill::admin_panel(app, &mut request).await.is_ok(), "{name}");
        assert!(request.internals.is_fe_request, "{name}");
    }
    // Whether it is the panel of `shop` : the token of its own person is, and the one of the root user. The one of a person with
    // another account is not. (The agent of a sandbox reads no other person than its own : its server says who is the root user.)
    let root = doc! {
        "_id": ObjectId::new(), "apiPath": "root", "userType": "ROOT", "active": true, "email": "root@example.com",
        "password": "hash of the root user",
    };
    server.meta.database().collection::<Document>(collection::USERS).insert_one(root).await.expect("stored");
    server.meta.cache().invalidate(collection::USERS);
    let of_root = token_of(&person(doc! { "apiPath": "root" }).await).await;
    for (name, app) in [("the server", server), ("the sandbox", &sandbox), ("the native runner", &native)] {
        for (who, token, is_of_shop) in [
            ("its own person", &admin, true),
            ("a developer", &of_developer, false),
            ("another account", &of_other, false),
            ("the root user", &of_root, true),
        ] {
            let mut request = crate::request::ApiRequest {
                headers: doc! { "authorization": token },
                ..crate::request::ApiRequest::default()
            };
            let Ok(person) = crate::instance::fill::admin_panel(app, &mut request).await else {
                panic!("{who}, {name}")
            };
            assert!(request.internals.is_fe_request, "{who}, {name}");
            crate::instance::fill::is_for(&mut request, person, Some(mine));
            assert_eq!(request.internals.is_fe_request, is_of_shop, "{who}, {name}");
        }
    }

    // What the server refuses, an agent refuses with the same words.
    let jwt = server.settings.am.pass_jwt.clone();
    let claims_of = |token: &str| -> Document {
        let now = bson::DateTime::now().timestamp_millis() / 1000;
        let said = am_crypto::jwt::verify(token, jwt.as_bytes(), &server.token_checks(), now).expect("a token");
        let Bson::Document(mut claims) = am_value::json5::from_json(said) else { panic!("claims") };
        // What a signing writes, the signing of the test writes anew.
        for claim in am_crypto::jwt::WRITTEN_BY_SIGN {
            claims.remove(claim);
        }
        claims
    };
    let mut refresh = claims_of(&admin);
    refresh.insert("__isRefreshToken", true);
    let mut gone = claims_of(&admin);
    gone.insert("_id", ObjectId::new().to_hex());
    let mut forged = claims_of(&admin);
    forged.insert("password", format!("amfp1:{}", "0".repeat(64)));
    let refused = [
        (String::new(), PersonRefused::Text("Please provide 'authorization' header.")),
        (
            signed(server, &claims_of(&admin), "another secret"),
            PersonRefused::Text("Please provide valid 'authorization' header. Provided token might be expired."),
        ),
        (signed(server, &refresh, &jwt), PersonRefused::Refresh),
        (signed(server, &gone, &jwt), PersonRefused::Gone),
        (signed(server, &forged, &jwt), PersonRefused::Text("Password changed.")),
    ];
    for (token, refusal) in &refused {
        assert_eq!(checked(server, token).await, Err(*refusal), "{refusal:?} on the server");
        for (name, agent) in agents {
            assert_eq!(checked(agent, token).await, Err(*refusal), "{refusal:?} in {name}");
        }
    }
    // The password changes : the tokens made with the old one are refused everywhere.
    let users = server.meta.database().collection::<Document>(collection::USERS);
    users.update_one(doc! { "_id": mine }, doc! { "$set": { "password": "another hash" } }).await.expect("changed");
    server.meta.cache().invalidate(collection::USERS);
    assert_eq!(checked(server, &admin).await, Err(PersonRefused::Text("Password changed.")), "on the server");
    for (name, agent) in agents {
        assert_eq!(checked(agent, &admin).await, Err(PersonRefused::Text("Password changed.")), "in {name}");
    }

    // The agent still reads no password : the check of the person is its server's.
    let me = sandbox.find_one(collection::USERS, doc! { "_id": mine }).await.expect("read").expect("the account");
    assert!(!me.contains_key("password"), "{me}");
    // The server checks the person of a token for the agent of a runner it started only, and only says what the check
    // gave : nothing of the person.
    let asked = doc! { "token": &of_developer };
    let sandbox_of_shop = accounts.sandbox();
    let answered = crate::sites::person_for_an_agent(server, Some(&sandbox_of_shop), &asked).await;
    assert_eq!(answered.expect("answered"), doc! {}, "nothing of the person");
    let of_admin = doc! { "token": &admin };
    let answered = crate::sites::person_for_an_agent(server, Some(&sandbox_of_shop), &of_admin).await;
    assert_eq!(answered.expect("answered"), doc! { "refused": "text", "text": "Password changed." });
    for (agent, said) in [
        (None, "only for the agent of a runner it started"),
        (Some(AgentOf { account: String::new(), native: false }), "started for no account"),
    ] {
        let refused = crate::sites::person_for_an_agent(server, agent.as_ref(), &asked).await;
        assert!(refused.expect_err("refused").contains(said), "{agent:?}");
    }
}

/// A server which runs a project (`api_maker/` of an app), its account `shop` : the folder, and the installation.
async fn project_of_shop(name: &str, database: &str) -> (tempfile::TempDir, Accounts, Arc<crate::supabase::Context>) {
    let folder = tempfile::tempdir().expect("a folder");
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).expect("the folder of the project");
    let config = format!("[project]\nname = \"p\"\n\n[db]\nurl = \"{database}\"\n\n[secrets]\nenv = [\"MINE\"]\n");
    std::fs::write(own.join("config.toml"), config).expect("written");
    std::fs::write(own.join(".env.secrets"), "MINE=yes\n").expect("written");
    let accounts = Accounts::made_with(name, &[("am__project", &own.to_string_lossy())]).await;
    let environment = crate::supabase::environment_of(&own);
    let context = crate::supabase::Context::of_folder(&own, &|name| environment.get(name).cloned()).expect("a project");
    let context = Arc::new(context);
    context.set_account(accounts.mine);
    accounts.server.supabase.set(Arc::clone(&context));
    let store = accounts.server.meta.database();
    let keys = am_crypto::fixed_iv::encrypt(r#"{"own":"of the secret"}"#, crate::testing::DB_KEY).expect("a key");
    let secrets = store.collection::<Document>(collection::SECRETS);
    secrets.update_one(doc! { "user": accounts.mine }, doc! { "$set": { "keys": keys } }).await.expect("saved");
    // The instance the import of a project makes : its address is a name of the environment of the project.
    let instance = doc! {
        "user": accounts.mine, "name": "supabase", "active": true, "type": "POSTGRE_SQL_DB",
        "connectionString": "SUPABASE_DB_URL", "rowLevelSecurity": { "enabled": true, "claimsFrom": "authSupabase" },
    };
    store.collection::<Document>(collection::INSTANCES).insert_one(instance).await.expect("stored");
    accounts.server.meta.cache().invalidate_all();
    (folder, accounts, context)
}

/// What a call of the code of `shop` answers, the code of a request with these headers : in the server, or in the sandbox
/// of the account (`app`).
async fn code_calls(app: &Arc<App>, runner: AgentOf, headers: Document, api: &str, args: Vec<Bson>) -> Called {
    use am_sandbox::Calls as _;
    let request = doc! { "params": { "apiPath": "shop" }, "headers": headers };
    let sys = crate::sys::Sys::new(Arc::clone(app), "CUSTOM_APIS", "shop", &request);
    sys.call(api, args, Arc::new(Runner(Some(runner)))).await
}

/// The message of what a call threw.
fn thrown(called: &Called) -> String {
    let errors = called.outcome.as_ref().expect_err("an error");
    errors[0].as_document().and_then(|error| error.get_str("message").ok()).unwrap_or_default().to_owned()
}

/// The environment of a project (the secrets of its functions, the address of its database) and its keys are read by its
/// server alone : what code in a sandbox asks of them is asked of the server.
#[tokio::test]
async fn the_agent_of_a_project_leaves_what_only_the_project_knows_to_its_server() {
    let (_folder, accounts, context) = project_of_shop("agent_of_a_project", "postgresql://u:p@127.0.0.1:1/p").await;
    let agent = accounts.agent();
    let call = async |headers: Document, api: &str, arg: Bson| {
        code_calls(&agent, accounts.sandbox(), headers, api, vec![arg]).await
    };
    let secret = async |name: Bson| call(doc! {}, "system.getSecret", name).await.outcome.expect("a value");
    assert_eq!(secret("own".into()).await, Bson::from("of the secret"));
    assert_eq!(secret("MINE".into()).await, Bson::from("yes"), "of the environment of the project");
    assert_eq!(
        secret(bson::bson!(["own", "MINE", "NOBODY"])).await,
        Bson::Array(vec!["of the secret".into(), "yes".into(), Bson::Undefined])
    );

    // The server finds the address of the database (nobody listens there), the agent would not.
    let of_table = || doc! { "instance": "supabase", "database": "postgres", "collection": "public.orders" };
    let sql = || doc! { "instance": "supabase", "database": "postgres", "query": "select 1" };
    for (api, asked) in
        [("system.executeQuery", sql()), ("system.getTableMeta", of_table()), ("system.getIndexes", of_table())]
    {
        let said = thrown(&call(doc! {}, api, asked.into()).await);
        assert!(!said.contains("not found in instance") && !said.is_empty(), "{api} : {said}");
    }
    // Who calls is known by the server, which has the keys : a key which is none of them is refused there.
    let stranger = call(doc! { "apikey": "sb_publishable_nope" }, "system.executeQuery", sql().into()).await;
    assert_eq!(thrown(&stranger), "The API key is not one of the project.");
    let known = call(doc! { "apikey": &context.keys.anon_key }, "system.executeQuery", sql().into()).await;
    assert!(!thrown(&known).contains("API key"), "{known:?}");
}

/// The SQL of the code of a project runs as the caller of its request, in the server and in a sandbox : the policies decide
/// the rows. A request without a key of the project (a scheduler) runs as the role of the connection. Needs a database with
/// Supabase's roles (`AM_TEST_SUPABASE_DB`).
#[tokio::test]
async fn the_code_of_a_project_reads_as_the_caller_of_its_request() {
    let Some(database) = crate::supabase::test_services::supabase_database() else { return };
    let (_folder, accounts, context) = project_of_shop("agent_caller", &database).await;
    let agent = accounts.agent();
    let person = "11111111-1111-4111-8111-111111111111";
    let expires = chrono::Utc::now().timestamp() + 600;
    let claims = serde_json::json!({ "sub": person, "role": "authenticated", "exp": expires });
    let jwt = am_crypto::jws::sign_hs256(claims.as_object().expect("claims"), context.keys.jwt_secret.as_bytes());
    let signed_in = doc! { "apikey": &context.keys.anon_key, "x-supabase-authorization": format!("Bearer {jwt}") };
    let query = "select current_user::text as who, auth.uid()::text as uid";
    for (place, app) in [("the server", &accounts.server), ("a sandbox", &agent)] {
        let who = async |headers: &Document| {
            let asked = doc! { "instance": "supabase", "database": "postgres", "query": query };
            let called =
                code_calls(app, accounts.sandbox(), headers.clone(), "system.executeQuery", vec![asked.into()]).await;
            let rows = called.outcome.unwrap_or_else(|errors| panic!("{place} : {errors:?}"));
            let row = rows.as_array().and_then(|rows| rows.first()).and_then(Bson::as_document).cloned();
            let row = row.expect("a row");
            let text = |name: &str| row.get_str(name).ok().map(str::to_owned);
            (text("who"), text("uid"))
        };
        let of = |role: &str, uid: Option<&str>| (Some(role.to_owned()), uid.map(str::to_owned));
        assert_eq!(who(&signed_in).await, of("authenticated", Some(person)), "{place}");
        assert_eq!(who(&doc! { "apikey": &context.keys.anon_key }).await, of("anon", None), "{place}");
        assert_eq!(who(&doc! { "apikey": &context.keys.service_role_key }).await.0.as_deref(), Some("service_role"));
        assert_eq!(who(&doc! {}).await.0.as_deref(), Some("postgres"), "{place} : no caller");
    }
}
