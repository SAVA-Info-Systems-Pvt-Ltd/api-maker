//! The calls of `g.sys` the code of every runtime makes, answered by the server ([`super::Sys`]) on a real
//! installation : the code of a custom API in TypeScript (Node.js, Bun and Deno) reads values of its secret (one path, a list of paths, another secret), keeps a key in the cache, reads it back and
//! removes it, hashes a text, encrypts an object and a text and decrypts them (with the keys of the secret, and with
//! an algorithm and a secret it names), and works with the rows of a table of MongoDB through its generated APIs
//! (`g.sys.db.gen`) : saves several rows, counts them, finds some by a query in an order, reads one by its id, changes
//! one by its id, removes one by its id and the rest by a query (a query which names nothing removes nothing : the API
//! refuses it). Every runtime is answered the same, and that is what
//! the APIs answer. What the system APIs answer, they answer at once ([`super::Sys::at_once`]) : each of those calls is
//! counted.
//!
//! A runtime runs on this machine when its program is here, in a sandbox of its image when `AM_TEST_SANDBOX_DOCKER`
//! says so (`AM_TEST_LANGUAGES_IN_DOCKER=1` : every runtime in a sandbox), else its test does nothing. API Maker's own
//! database is `AM_TEST_MONGODB` (a replica set), with `AM_TEST_REDIS` ; it is the MongoDB of the rows too.
//!
//! ```sh
//! AM_TEST_MONGODB='mongodb://127.0.0.1:27197/am_test_all?replicaSet=rs0&directConnection=true' AM_TEST_REDIS=127.0.0.1:6497 \
//! AM_TEST_SANDBOX_DOCKER=1 CARGO_PROFILE_DEV_CODEGEN_BACKEND=llvm cargo test -p am-core --lib sys::languages_live_tests
//! ```

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use am_sandbox::agent::Supply;
use am_sandbox::docker::{Docker, DockerHost};
use am_sandbox::native::{Options, Runner};
use am_sandbox::{Calls as _, Code, Environment, Host, Job, Link, Ran, Runtime, Runtimes, Sandbox, Start};
use bson::oid::ObjectId;
use bson::{Bson, Document, doc};

use super::Sys;
use crate::app::{App, collection};

const PATIENCE: Duration = Duration::from_secs(600);

/// The runner of a runtime, on this machine or in a sandbox : the sandbox goes with the value.
struct Reached {
    runner: Option<Runner>,
    sandbox: Option<(Sandbox, Arc<Link>)>,
    folder: Option<PathBuf>,
}

impl Reached {
    fn link(&self) -> &Link {
        match (&self.sandbox, &self.runner) {
            (Some((_, link)), _) => link,
            (None, Some(runner)) => runner.link(),
            (None, None) => unreachable!("a runner or a sandbox"),
        }
    }
}

/// A test which fails does not leave its sandbox, or the folder of its runner, behind.
impl Drop for Reached {
    fn drop(&mut self) {
        if let Some((sandbox, _)) = &self.sandbox {
            let _ = std::process::Command::new("docker").args(["rm", "-f", &sandbox.name]).output();
        }
        drop(self.runner.take());
        if let Some(folder) = &self.folder {
            crate::testing::remove_folder(folder);
        }
    }
}

/// The runner of a runtime : on this machine when its program is here, else in a sandbox of its image when the tests
/// may start them, else none.
async fn reach(runtime: &Arc<dyn Runtime>, account: &str) -> Option<Reached> {
    let installed = ["--version", "version"].iter().any(|asked| {
        std::process::Command::new(runtime.native_program())
            .arg(asked)
            .output()
            .is_ok_and(|output| output.status.success())
    });
    if installed && std::env::var_os("AM_TEST_LANGUAGES_IN_DOCKER").is_none() {
        let folder = std::env::temp_dir().join(format!("am-sandbox-g-{}-{}", runtime.name(), uuid::Uuid::new_v4()));
        let home = folder.join("runners");
        Runtimes::built_in().install(&home).expect("the files of the runners");
        let options = Options {
            temp: Some(folder.join("work")),
            working_folder: Some(folder.join("work")),
            patience: PATIENCE,
            ..Options::default()
        };
        let runner = Runner::start(runtime.as_ref(), &home, &options).await.expect("a runner");
        return Some(Reached { runner: Some(runner), sandbox: None, folder: Some(folder) });
    }
    std::env::var_os("AM_TEST_SANDBOX_DOCKER")?;
    let docker = Docker::local();
    if !docker.is_there().await {
        return None;
    }
    let supply = Supply {
        named: std::env::var_os("AM_TEST_SANDBOX_AGENT").map(PathBuf::from),
        beside: None,
        cache: std::env::temp_dir().join("am-sandbox-test-agent"),
        builder: String::new(),
    };
    let host: Arc<dyn Host> = Arc::new(DockerHost::new(docker, "am/sandbox-test-languages", supply, None));
    let environment = Environment::plain(Arc::clone(runtime));
    let image = host.image(&environment, account).await.expect("an image");
    let start = Start {
        name: format!("AM____test____g____{}____{}", runtime.name(), uuid::Uuid::new_v4().simple()),
        image,
        binds: Vec::new(),
        env: Vec::new(),
        port: None,
        patience: Duration::from_secs(120),
        token: uuid::Uuid::new_v4().simple().to_string(),
        limits: am_sandbox::house::Limits::default(),
    };
    let sandbox = Sandbox::start(&host, &start).await.expect("a sandbox");
    let link = sandbox.link(runtime.as_ref(), PATIENCE, None).await.expect("a runner");
    Some(Reached { runner: None, sandbox: Some((sandbox, link)), folder: None })
}

/// The keys of the default secret : what the code reads, and where the rows are.
fn default_keys(mongodb: &str) -> Document {
    doc! {
        "app": { "token": "t-123", "n": 7 },
        "db": { "url": mongodb },
        // What a hash of a text is made with, and what is encrypted with when the call names nothing.
        "common": {
            "hashingAlgorithm": "SHA256", "nonce": "the-nonce-of-the-test",
            "encryptionAlgorithmFETransfer": "AES", "secretFETransfer": "the-secret-of-the-test",
        },
    }
}

fn encrypted(keys: &Document) -> String {
    let text = am_value::json::to_string(&Bson::Document(keys.clone()));
    am_crypto::fixed_iv::encrypt(&text, crate::testing::DB_KEY).expect("a key of the right length")
}

/// An installation with an account, its two secrets, and its instance `db` on the MongoDB of the test.
struct Installation {
    app: Arc<App>,
    _root: tempfile::TempDir,
    user_id: ObjectId,
    api_path: String,
    mongodb: String,
}

async fn installation(name: &str) -> Option<Installation> {
    let mongodb = std::env::var("AM_TEST_MONGODB").ok()?;
    // The keys code keeps are kept in the Redis of the answers : the one of the test.
    let (host, port) =
        std::env::var("AM_TEST_REDIS").ok()?.split_once(':').map(|(host, port)| (host.to_owned(), port.to_owned()))?;
    let nodes = format!(r#"{{nodes: [{{port: {port}, host: "{host}", pass: ""}}]}}"#);
    let (app, root) = crate::testing::installation_with(name, &[("am__redisExternal", nodes.as_str())]).await?;
    let user_id = ObjectId::new();
    let database = app.meta.database();
    let user = doc! {
        "_id": user_id, "name": name, "apiPath": name, "email": format!("{name}@g.test"), "userType": "ADMIN", "active": true,
    };
    database.collection::<Document>(collection::USERS).insert_one(user).await.expect("the account");
    let secrets = [
        doc! { "user": user_id, "name": "Default", "isDefault": true, "active": true, "keys": encrypted(&default_keys(&mongodb)) },
        doc! { "user": user_id, "name": "other", "isDefault": false, "active": true, "keys": encrypted(&doc! { "app": { "token": "t-other" } }) },
    ];
    database.collection::<Document>(collection::SECRETS).insert_many(secrets).await.expect("the secrets");
    let instance = doc! {
        "user": user_id, "active": true, "name": "db", "type": "MONGO_DB", "connectionString": "db.url",
    };
    database.collection::<Document>(collection::INSTANCES).insert_one(instance).await.expect("the instance");
    app.meta.cache().invalidate_all();
    Some(Installation { app, _root: root, user_id, api_path: name.to_owned(), mongodb })
}

/// The code of the custom API in a runtime : `DB` is the database of its rows, `KEY` the key it keeps in the cache.
fn code_of(language: &str, database: &str, key: &str) -> String {
    let code = match language {
        "node" | "bun" | "deno" => {
            r"module.exports = async function main(g) {
    const s = g.sys.system, c = g.sys.cache, db = g.sys.db;
    const at = { instance: 'db', database: 'DB', collection: 'items' };
    const out = {};
    out.secret = await s.getSecret('app.token');
    out.secrets = await s.getSecret(['app.token', 'app.n']);
    out.other = await s.getSecret('app.token', 'other');
    await c.setKey('KEY', 'v1');
    out.got = await c.getKey('KEY');
    await c.removeKey('KEY');
    out.gone = await c.getKey('KEY');
    out.hash = await s.hash('password');
    out.opened = (await s.decrypt(await s.encrypt({ card: '4111' }))).card;
    out.openedWith = await s.decrypt(await s.encrypt('text', 'RC4', 'pass-1'), 'RC4', 'pass-1');
    await db.gen.saveSingleOrMultipleGen({ ...at, saveData: [{ _id: 1, n: 1, name: 'a' }, { _id: 2, n: 2, name: 'b' }, { _id: 3, n: 3, name: 'c' }] });
    out.count = await db.gen.countGen({ ...at, find: {} });
    out.found = (await db.gen.queryGen({ ...at, find: { n: { $gte: 2 } }, sort: { n: 1 } })).map(row => row.name);
    out.byId = (await db.gen.getByIdGen({ ...at, id: 2 })).name;
    out.updated = (await db.gen.updateByIdGen({ ...at, id: 2, updateData: { name: 'B' } })).name;
    await db.gen.removeByIdGen({ ...at, id: 3 });
    out.left = await db.gen.countGen({ ...at, find: {} });
    await db.gen.removeByQueryGen({ ...at, find: { n: { $gte: 0 } } });
    out.end = await db.gen.countGen({ ...at, find: {} });
    return out;
};
"
        }
        other => panic!("no code in {other}"),
    };
    code.replace("DB", database).replace("KEY", key)
}

/// A place of code which asks nothing : for a call of the test itself.
#[derive(Debug)]
struct NoRunner;

impl am_sandbox::There for NoRunner {
    fn runtime(&self) -> &str {
        "node"
    }

    fn ask<'a>(
        &'a self,
        what: &'a str,
        _of: Bson,
    ) -> futures_util::future::BoxFuture<'a, Result<Bson, am_sandbox::Wrong>> {
        Box::pin(async move { Err(am_sandbox::Wrong::said(&format!("nothing is asked here : {what}"))) })
    }
}

/// A JSON value with its numbers as numbers of one kind : `7`, `7.0` and `7_i64` are one value whatever a language
/// sends.
fn normal(value: Bson) -> Bson {
    match value {
        Bson::Int32(number) => Bson::Double(f64::from(number)),
        #[expect(clippy::cast_precision_loss, reason = "the small numbers of the test")]
        Bson::Int64(number) => Bson::Double(number as f64),
        Bson::Document(object) => Bson::Document(object.into_iter().map(|(key, value)| (key, normal(value))).collect()),
        Bson::Array(items) => Bson::Array(items.into_iter().map(normal).collect()),
        other => other,
    }
}

/// The code of one language, run on its runner with the server answering its calls : what it answered is what the
/// APIs answer, the same in every runtime.
async fn check(language: &str) {
    let name = format!("glang_{language}");
    let Some(installation) = installation(&name).await else { return };
    let Some(runtime) = Runtimes::built_in().get(language).cloned() else { panic!("no runtime {language}") };
    let Some(reached) = reach(&runtime, &installation.user_id.to_hex()).await else {
        eprintln!("{language} : no runner here (AM_TEST_SANDBOX_DOCKER=1 starts a sandbox for it)");
        crate::testing::drop_database(&installation.app).await;
        return;
    };
    let database = format!("am_glang_{language}_{}", std::process::id());
    let key = format!("glang:{language}:{}", std::process::id());
    let job = Job {
        admin: installation.user_id.to_hex(),
        admin_path: installation.api_path.clone(),
        codes: vec![Code {
            api_category: "CUSTOM_APIS".to_owned(),
            code: code_of(language, &database, &key).into(),
            name: Some(format!("g of {language}")),
            ..Code::default()
        }],
        req: doc! { "headers": {}, "params": {}, "query": {}, "body": {} },
        res: doc! { "errors": [] },
        ..Job::default()
    };
    // What the hash of the server is : the same for the same text, whoever asks.
    let sys = Sys::new(Arc::clone(&installation.app), "CUSTOM_APIS", &installation.api_path, &job.req);
    let runner: Arc<dyn am_sandbox::There> = Arc::new(NoRunner);
    let hash = sys.call("system.hash", vec![Bson::String("password".to_owned())], runner).await.outcome;
    let hash = hash.unwrap_or_else(|errors| panic!("{language} : the hash of the server : {errors:?}"));
    let ran: Ran = reached.link().run(&job, Arc::new(sys), Some(PATIENCE)).await.expect("a run");
    let errors = ran.res.get_array("errors").cloned().unwrap_or_default();
    assert!(errors.is_empty(), "{language} : {errors:?}");
    let output = ran.res.get("output").cloned().unwrap_or(Bson::Null);
    // A key which is not there : nothing.
    let expected = doc! {
        "secret": "t-123", "secrets": ["t-123", 7], "other": "t-other", "got": "v1", "gone": Bson::Null, "hash": hash,
        "opened": "4111", "openedWith": "text",
        "count": 3, "found": ["b", "c"], "byId": "b", "updated": "B", "left": 2, "end": 0,
    };
    let Bson::Document(output) = normal(output) else { panic!("{language} : an object") };
    // The keys in the order of the expected answer.
    let ordered: Document =
        expected.keys().map(|key| (key.clone(), output.get(key).cloned().unwrap_or(Bson::Undefined))).collect();
    assert_eq!(
        ordered,
        normal(Bson::Document(expected)).as_document().cloned().unwrap_or_default(),
        "{language} : {output}"
    );
    // The system APIs answered every call of the code at once (and the hash of the test itself) : the account has
    // nothing set which the whole way would do more for.
    let at_once =
        |id: &'static str| super::AT_ONCE.lock().get(&(installation.api_path.clone(), id)).copied().unwrap_or_default();
    for (id, calls) in [
        ("GET_SECRET", 3),
        ("GET_REDIS_KEY", 2),
        ("SET_REDIS_KEY", 1),
        ("REMOVE_REDIS_KEY", 1),
        ("HASH_DATA", 2),
        ("ENCRYPT_DATA", 2),
        ("DECRYPT_DATA", 2),
    ] {
        assert_eq!(at_once(id), calls, "{language} : the calls of {id} answered at once");
    }
    // The rows of the test go with their database.
    if let Ok(client) = mongodb::Client::with_uri_str(&installation.mongodb).await {
        let _ = client.database(&database).drop().await;
    }
    drop(reached);
    crate::testing::drop_database(&installation.app).await;
}

macro_rules! in_every_language {
    ($($test:ident => $language:literal),* $(,)?) => {
        $(
            #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
            async fn $test() {
                check($language).await;
            }
        )*
    };
}

in_every_language!(
    the_calls_of_typescript_on_node_are_answered_by_the_server => "node",
    the_calls_of_typescript_on_bun_are_answered_by_the_server => "bun",
    the_calls_of_typescript_on_deno_are_answered_by_the_server => "deno",
);
