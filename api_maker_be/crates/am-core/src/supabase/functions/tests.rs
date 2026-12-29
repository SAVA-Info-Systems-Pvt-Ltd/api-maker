//! The gateway of the functions as Supabase's answers (recorded against Supabase CLI 3.6), where functions are found,
//! what they read from their environment, and functions run by Deno : those tests need one (`AM_DENO_PATH`, or the
//! engine's own already downloaded). They download nothing.
//!
//! The functions which run do so three times ([`wherever_they_run`]) : as processes of this machine, in a sandbox which is
//! one of this machine too, and in one of Docker, when `AM_TEST_SANDBOX_DOCKER` says that it is there (its image is built,
//! nothing of it stays).

use std::sync::Arc;

use super::*;
use crate::app::App;
use crate::supabase::test_services::left_out;

/// A project with functions where Supabase keeps them, and one the importer wrote.
fn project() -> (tempfile::TempDir, Context) {
    let app = tempfile::tempdir().unwrap();
    let own = app.path().join("api_maker");
    let functions = app.path().join("supabase").join("functions");
    for folder in [
        own.join("edge_functions").join("imported"),
        functions.join("hello"),
        functions.join("_shared"),
        functions.join("guarded"),
        functions.join("empty"),
    ] {
        std::fs::create_dir_all(folder).unwrap();
    }
    std::fs::write(
        own.join("config.toml"),
        "[project]\nname = \"fns\"\n\n[api]\nport = 54999\n\n[db]\nurl = \"postgresql://postgres:postgres@127.0.0.1:1/postgres\"\n\n[secrets]\nenv = [\"STRIPE_*\"]\n",
    )
    .unwrap();
    std::fs::write(
        app.path().join("supabase").join("config.toml"),
        "project_id = \"fns\"\n\n[functions.hello]\nverify_jwt = false\n\n[edge_runtime.secrets]\nFROM_CONFIG = \"yes\"\n",
    )
    .unwrap();
    std::fs::write(
        functions.join("hello").join("index.mjs"),
        r#"import { greeting } from '../_shared/greeting.mjs'
Deno.serve(async (req) => {
    const url = new URL(req.url)
    const body = req.method === 'POST' ? await req.text() : ''
    return new Response(JSON.stringify({ greeting: greeting(url.searchParams.get('name') ?? 'world'), path: url.pathname, body, secret: Deno.env.get('WEBHOOK_SECRET') ?? null, home: Deno.env.get('HOME') ?? null }), {
        status: url.searchParams.has('fail') ? 418 : 200,
        headers: { 'Content-Type': 'application/json', 'x-made-by': 'hello' },
    })
})
"#,
    )
    .unwrap();
    std::fs::write(
        functions.join("_shared").join("greeting.mjs"),
        "export const greeting = (name) => `Hello ${name}!`\n",
    )
    .unwrap();
    std::fs::write(functions.join("guarded").join("index.mjs"), "export default { fetch: () => new Response('in') }\n")
        .unwrap();
    std::fs::write(functions.join(".env"), "WEBHOOK_SECRET=from-env-file\n").unwrap();
    std::fs::write(
        own.join("edge_functions").join("imported").join("index.ts"),
        "Deno.serve(() => new Response('ok'))\n",
    )
    .unwrap();
    let context = Context::of_folder(&own, &|_| None).unwrap();
    (app, context)
}

fn asked(method: &str, path: &str, headers: &[(&str, &str)]) -> Asked {
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    Asked {
        method: method.to_owned(),
        path: path.to_owned(),
        query: query.to_owned(),
        headers: headers.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect(),
        body: Bytes::new(),
        remote: std::net::IpAddr::from([127, 0, 0, 1]),
    }
}

/// A request of a function answered whole.
async fn handle(context: &Context, asked: &Asked, now: i64) -> Reply {
    super::handle(context, asked, now).await.whole().await
}

fn header<'a>(reply: &'a Reply, name: &str) -> Option<&'a str> {
    reply.headers.iter().find(|(found, _)| found == name).map(|(_, value)| value.as_str())
}

fn body(reply: &Reply) -> Value {
    serde_json::from_slice(&reply.body).unwrap_or(Value::Null)
}

#[test]
fn functions_are_found_where_they_are() {
    let (_app, context) = project();
    assert!(entry_of(&context, "hello").unwrap().ends_with("supabase/functions/hello/index.mjs"));
    assert!(entry_of(&context, "imported").unwrap().ends_with("api_maker/edge_functions/imported/index.ts"));
    for none in ["", "_shared", "empty", "missing", "../hello", ".env", "a\\b"] {
        assert!(entry_of(&context, none).is_none(), "{none}");
    }
    assert_eq!(names(&context), ["guarded", "hello", "imported"]);
    let listed = listed(&context);
    assert_eq!(listed[1]["name"], "hello");
    assert_eq!(listed[1]["verify_jwt"], false);
    assert_eq!(listed[0]["verify_jwt"], true);
}

#[test]
fn what_the_settings_name_is_found_where_the_importer_wrote_it() {
    let app = tempfile::tempdir().unwrap();
    let own = app.path().join("api_maker");
    let write = |path: &str| {
        let path = app.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "{}").unwrap();
    };
    write("supabase/functions/digest/main.ts");
    write("supabase/functions/digest/maps/all.json");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("config.toml"), "[db]\nurl = \"postgresql://p@127.0.0.1:1/p\"\n").unwrap();
    std::fs::write(
        app.path().join("supabase/config.toml"),
        "project_id = \"f\"\n[functions.digest]\nentrypoint = \"./functions/digest/main.ts\"\nimport_map = \"./functions/digest/maps/all.json\"\n",
    )
    .unwrap();
    let code = || code_of(&Context::of_folder(&own, &|_| None).unwrap(), "digest").expect("the function");
    let before = code();
    assert_eq!(before.entry, app.path().join("supabase/functions/digest/main.ts"));
    assert_eq!(before.folder, app.path().join("supabase/functions"));
    // Once it is imported, the files of `api_maker/` are the ones which run.
    write("api_maker/edge_functions/digest/main.ts");
    write("api_maker/edge_functions/digest/maps/all.json");
    let after = code();
    assert_eq!(after.entry, own.join("edge_functions/digest/main.ts"));
    assert_eq!(after.settings, Some(own.join("edge_functions/digest/maps/all.json")));
    assert_eq!(after.folder, own.join("edge_functions"));
}

#[tokio::test]
async fn the_gateway_answers_as_supabase() {
    let (_app, context) = project();
    let preflight = super::super::gateway_preflight(&asked(
        "OPTIONS",
        "/functions/v1/hello",
        &[("origin", "http://localhost:3000"), ("access-control-request-headers", "authorization, content-type")],
    ));
    assert_eq!(preflight.status, 200);
    assert!(preflight.body.is_empty());
    assert_eq!(header(&preflight, "access-control-allow-origin"), Some("*"));
    assert_eq!(header(&preflight, "access-control-allow-headers"), Some("authorization, content-type"));
    assert_eq!(
        header(&preflight, "access-control-allow-methods"),
        Some("GET,HEAD,PUT,PATCH,POST,DELETE,OPTIONS,TRACE,CONNECT")
    );
    let missing = handle(&context, &asked("POST", "/functions/v1/no-such-function", &[]), 0).await;
    assert_eq!((missing.status, missing.body.as_ref()), (404, b"Function not found".as_slice()));
    assert_eq!(header(&missing, "content-type"), Some("text/plain; charset=UTF-8"));
}

#[test]
fn verify_jwt_refuses_as_supabase() {
    let (_app, context) = project();
    let now = chrono::Utc::now().timestamp();
    let refused =
        |headers: &[(&str, &str)]| verify_jwt(&context, &asked("POST", "/functions/v1/guarded", headers), now).err();
    let code = |reply: Option<Reply>| {
        reply.map(|reply| (reply.status, body(&reply)["code"].as_str().unwrap_or_default().to_owned()))
    };
    assert_eq!(code(refused(&[])), Some((401, "UNAUTHORIZED_NO_AUTH_HEADER".to_owned())));
    let missing = refused(&[]).unwrap();
    assert_eq!(
        body(&missing),
        json!({ "code": "UNAUTHORIZED_NO_AUTH_HEADER", "message": "Missing authorization header", "msg": "Missing authorization header" })
    );
    assert_eq!(header(&missing, "sb-error-code"), Some("UNAUTHORIZED_NO_AUTH_HEADER"));
    assert_eq!(header(&missing, "access-control-expose-headers"), Some("sb-error-code"));
    assert_eq!(
        code(refused(&[("authorization", "Basic abc")])),
        Some((401, "UNAUTHORIZED_INVALID_JWT_FORMAT".to_owned()))
    );
    assert_eq!(
        code(refused(&[("authorization", "Bearer abc.def.ghi")])),
        Some((401, "UNAUTHORIZED_INVALID_JWT_FORMAT".to_owned()))
    );
    assert_eq!(code(refused(&[("apikey", "nope")])), Some((401, "UNAUTHORIZED_INVALID_JWT_FORMAT".to_owned())));
    let publishable = context.keys.publishable[0].clone();
    assert_eq!(
        code(refused(&[("authorization", &format!("Bearer {publishable}"))])),
        Some((401, "UNAUTHORIZED_INVALID_JWT_FORMAT".to_owned()))
    );
    // With the key in `apikey` too, the gateway gives the function the JWT the key stands for.
    assert!(refused(&[("apikey", &publishable), ("authorization", &format!("Bearer {publishable}"))]).is_none());
    let claims = json!({ "role": "authenticated", "sub": "x", "exp": now - 100 });
    let expired = am_crypto::jws::sign_hs256(claims.as_object().unwrap(), context.keys.jwt_secret.as_bytes());
    assert_eq!(
        code(refused(&[("authorization", &format!("Bearer {expired}"))])),
        Some((401, "UNAUTHORIZED_JWT".to_owned()))
    );
    let claims = json!({ "role": "authenticated", "sub": "x", "exp": now + 100 });
    let forged = am_crypto::jws::sign_hs256(claims.as_object().unwrap(), b"wrong-secret-wrong-secret-wrong-secret-12");
    assert_eq!(
        code(refused(&[("authorization", &format!("Bearer {forged}"))])),
        Some((401, "UNAUTHORIZED_JWT".to_owned()))
    );
    // What passes : the new keys in apikey, a JWT of the project in either header.
    let user = am_crypto::jws::sign_hs256(claims.as_object().unwrap(), context.keys.jwt_secret.as_bytes());
    assert!(refused(&[("apikey", &publishable)]).is_none());
    assert!(refused(&[("apikey", &context.keys.secret[0])]).is_none());
    assert!(refused(&[("apikey", &context.keys.anon_key)]).is_none());
    assert!(refused(&[("authorization", &format!("Bearer {user}"))]).is_none());
    // Any white space behind the word, a header which says nothing, and more than one token.
    assert!(refused(&[("authorization", &format!("Bearer\t{user}"))]).is_none());
    assert_eq!(code(refused(&[("authorization", "")])), Some((401, "UNAUTHORIZED_NO_AUTH_HEADER".to_owned())));
    let twice = format!("Bearer {user}, Bearer {user}");
    assert_eq!(code(refused(&[("authorization", &twice)])), Some((401, "UNAUTHORIZED_JWT".to_owned())));
}

#[test]
fn functions_read_supabase_names_and_their_secrets_only() {
    let (_app, context) = project();
    let environment = environment(&context);
    let value = |name: &str| environment.iter().find(|(found, _)| found == name).map(|(_, value)| value.clone());
    assert_eq!(value("SUPABASE_URL").as_deref(), Some("http://127.0.0.1:54999"));
    assert_eq!(value("SUPABASE_ANON_KEY"), Some(context.keys.anon_key.clone()));
    assert_eq!(value("SUPABASE_SECRET_KEYS"), Some(json!({ "default": context.keys.secret[0] }).to_string()));
    assert_eq!(value("SUPABASE_PUBLISHABLE_KEY"), Some(context.keys.publishable[0].clone()));
    assert!(value("SUPABASE_JWKS").is_some_and(|jwks| jwks.contains("\"keys\"")));
    assert_eq!(value("WEBHOOK_SECRET").as_deref(), Some("from-env-file"));
    assert_eq!(value("FROM_CONFIG").as_deref(), Some("yes"));
    // Nothing else of the engine's environment.
    assert!(value("PATH").is_none());
    assert!(value("HOME").is_none());
}

/// An engine in the process of an app listens on a port it took itself, not on the one of the project : its functions
/// find their project there.
#[tokio::test]
async fn a_function_finds_its_project_where_the_engine_listens() {
    let (_app, context) = project();
    let url = || environment(&context).into_iter().find(|(name, _)| name == "SUPABASE_URL").map(|(_, value)| value);
    assert_eq!(url().as_deref(), Some("http://127.0.0.1:54999"));
    let Some((app, _root)) = crate::testing::app_on_store_with("functions_port", &[("am__port", "40123")]).await else {
        return;
    };
    context.functions.homes.attach(&app);
    assert_eq!(url().as_deref(), Some("http://127.0.0.1:40123"));
}

#[test]
fn a_function_is_told_where_the_caller_found_it() {
    let told = |headers: &[(&str, &str)]| {
        let headers: std::collections::BTreeMap<&str, String> =
            asked("GET", "/functions/v1/mcp/a", headers).forwarded("/functions/v1/").into_iter().collect();
        ["x-forwarded-proto", "x-forwarded-host", "x-forwarded-port"]
            .map(|name| headers.get(name).cloned().unwrap_or_default())
    };
    // As Supabase's gateway says it on a developer's machine.
    assert_eq!(told(&[("host", "127.0.0.1:54321")]), ["http", "127.0.0.1", "54321"]);
    assert_eq!(told(&[("host", "[::1]:54321")]), ["http", "[::1]", "54321"]);
    assert_eq!(told(&[("host", "[::1]")]), ["http", "[::1]", "80"]);
    // Behind TLS, of the engine or of a proxy which keeps the host.
    assert_eq!(told(&[("host", "crm.example.test"), ("x-forwarded-proto", "https")]), ["", "crm.example.test", "443"]);
    // A proxy which says the host itself : its port is not the one of the engine.
    assert_eq!(
        told(&[("host", "127.0.0.1:38246"), ("x-forwarded-host", "crm.example.test"), ("x-forwarded-proto", "https"),]),
        ["", "", "443"]
    );
    let all = asked("GET", "/functions/v1/mcp/a", &[]).forwarded("/functions/v1/");
    assert!(all.contains(&("x-forwarded-path", "/functions/v1/mcp/a".to_owned())));
    assert!(all.contains(&("x-forwarded-prefix", "/functions/v1/".to_owned())));
}

/// The shared values, and the `.env` file of the function `pay` : a name of its own, one over a shared one, one of
/// Supabase's which is not taken.
const SHARED: &str = "[edge_runtime.secrets]\nFROM_CONFIG = \"shared\"\n";
const OWN_FILE: (&str, &str) =
    ("pay/.env", "STRIPE_KEY=sk_test_1\nFROM_CONFIG=its own\nSUPABASE_URL=http://elsewhere\n");

#[test]
fn a_function_reads_its_own_env_file_over_the_shared_values() {
    let project = Functioning::made(SHARED, &[OWN_FILE]);
    let of = |function: &str, variable: &str| {
        let values = environment_for(&project.context, function);
        values.iter().find(|(name, _)| name == variable).map(|(_, value)| value.clone())
    };
    assert_eq!(of("pay", "STRIPE_KEY").as_deref(), Some("sk_test_1"));
    assert_eq!(of("pay", "FROM_CONFIG").as_deref(), Some("its own"), "its own over the shared one");
    assert_eq!(of("hello", "STRIPE_KEY"), None, "another function does not read it");
    assert_eq!(of("pay", "SUPABASE_FUNCTION_SLUG").as_deref(), Some("pay"));
    assert_eq!(of("pay", "SB_JWT_ISSUER"), Some(format!("{}/auth/v1", project.context.project.external_url)));
    assert_eq!(of("hello", "FROM_CONFIG").as_deref(), Some("shared"));
    // Where it runs, and which version of its code.
    assert_eq!(of("pay", "SB_REGION").as_deref(), Some("local"));
    assert!(of("pay", "DENO_DEPLOYMENT_ID").is_some_and(|version| version.contains("_pay_")));
    // A name of Supabase's stays the engine's, as the CLI skips it.
    assert_eq!(of("pay", "SUPABASE_URL"), of("hello", "SUPABASE_URL"));
    assert_ne!(of("pay", "SUPABASE_URL").as_deref(), Some("http://elsewhere"));
    // Once each : the shared value is replaced, not doubled.
    let names: Vec<String> = environment_for(&project.context, "pay").into_iter().map(|(name, _)| name).collect();
    assert_eq!(names.iter().filter(|name| *name == "FROM_CONFIG").count(), 1);
    // The folder the importer wrote wins over the one of supabase/.
    let own = project.app.path().join("api_maker").join("edge_functions").join("pay");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join(".env"), "STRIPE_KEY=sk_test_2\n").unwrap();
    assert_eq!(of("pay", "STRIPE_KEY").as_deref(), Some("sk_test_2"));
}

/// `[functions.<name>.env]` : variables of the project's environment one function reads.
#[test]
fn a_function_reads_what_the_settings_give_it_alone() {
    let settings =
        "[functions.pay.env]\nSTRIPE_KEY = \"env(PATH)\"\nPLAIN = \"as written\"\nNOT_SET = \"env(NOBODY_SET_THIS)\"\n";
    let project = Functioning::made(settings, &[OWN_FILE]);
    let of = |function: &str, variable: &str| {
        let values = environment_for(&project.context, function);
        values.iter().find(|(name, _)| name == variable).map(|(_, value)| value.clone())
    };
    assert_eq!(of("pay", "PLAIN").as_deref(), Some("as written"));
    assert_ne!(of("pay", "STRIPE_KEY").as_deref(), Some("env(PATH)"), "a name of the environment is read there");
    assert_eq!(of("pay", "NOT_SET"), None);
    assert_eq!(of("hello", "PLAIN"), None, "another function does not read it");
}

async fn a_function_runs_with_its_own_variables(way: Way) {
    if !way.is_there().await {
        return;
    }
    let read =
        "Deno.serve(() => new Response(`${Deno.env.get('STRIPE_KEY') ?? 'none'} ${Deno.env.get('FROM_CONFIG')}`))\n";
    let project = Functioning::new(way, SHARED, &[OWN_FILE, ("pay/index.ts", read), ("hello/index.ts", read)]).await;
    assert_eq!(project.ask("pay").await, (200, "sk_test_1 its own".to_owned()));
    assert_eq!(project.ask("hello").await, (200, "none shared".to_owned()));
    project.end().await;
}

/// Whether a Deno is there ([`crate::supabase::test_services`]).
async fn has_deno() -> bool {
    let there = deno::find(Path::new("/nowhere")).await.is_ok_and(|found| found.program().is_some());
    if !there {
        left_out("there is no Deno (on the PATH, or where AM_DENO_PATH says)");
    }
    there
}

/// Where the functions of a test run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Way {
    /// As processes of this machine.
    Process,
    /// In a sandbox which is a process of this machine itself.
    Sandbox,
    /// In a sandbox of Docker.
    Docker,
}

impl Way {
    /// Whether the functions of a test can run that way here.
    pub(crate) async fn is_there(self) -> bool {
        match self {
            Self::Process => has_deno().await,
            Self::Sandbox => cfg!(unix) && has_deno().await,
            Self::Docker => {
                let there = std::env::var_os("AM_TEST_SANDBOX_DOCKER").is_some()
                    && am_sandbox::docker::Docker::local().is_there().await;
                if !there {
                    left_out("AM_TEST_SANDBOX_DOCKER is not set, or Docker does not answer");
                }
                there
            }
        }
    }

    /// The module its tests are in.
    fn module(self) -> &'static str {
        match self {
            Self::Process => "as_processes",
            Self::Sandbox => "in_a_sandbox_of_this_machine",
            Self::Docker => "in_a_sandbox_of_docker",
        }
    }

    /// Gives a project the server whose sandboxes its functions run in. `functions` : the settings the account of the
    /// project has for them.
    pub(crate) async fn give(self, context: &Context, functions: bson::Document) -> Option<Server> {
        if self == Self::Process {
            return None;
        }
        // Sandboxes, images and volumes of their own : a server of this machine has others.
        let some = uuid::Uuid::new_v4().simple().to_string();
        let port = 20_000 + u16::from_str_radix(&some[..4], 16).unwrap() % 20_000;
        let port_text = port.to_string();
        let mut more =
            vec![("am__port", port_text.as_str()), ("am__sandbox__imageName__sandboxNode", "am/test-functions")];
        if self == Self::Sandbox {
            more.push(("AM_SANDBOX_HOST", "local"));
        }
        let (app, root) = crate::testing::app_on_store_with(&format!("functions_{some}"), &more).await?;
        let id = bson::oid::ObjectId::new();
        let server = Server { app, root, id, port, is_docker: self == Self::Docker };
        server.says(functions).await;
        context.set_account(id);
        context.functions.homes.attach(&server.app);
        Some(server)
    }
}

/// A server whose sandboxes the functions of a project run in.
pub(crate) struct Server {
    pub(crate) app: Arc<App>,
    pub(crate) root: tempfile::TempDir,
    pub(crate) id: bson::oid::ObjectId,
    pub(crate) port: u16,
    is_docker: bool,
}

impl Server {
    /// The account of the project says this of its functions, as if it was saved : they follow it themselves.
    pub(crate) async fn says(&self, functions: bson::Document) {
        let mut said = bson::doc! { "runIn": "sandbox" };
        said.extend(functions);
        let user = bson::doc! {
            "_id": self.id, "name": "fns", "userType": "ADMIN", "apiPath": "fns", "active": true,
            "settings": { "sandbox": { "edgeFunctions": said } },
        };
        let users = self.app.meta.database().collection::<bson::Document>(crate::app::collection::USERS);
        users.delete_many(bson::doc! { "_id": self.id }).await.unwrap();
        users.insert_one(&user).await.unwrap();
        self.app.meta.cache().invalidate(crate::app::collection::USERS);
    }

    /// The names of the sandboxes of the functions now.
    pub(crate) async fn sandboxes(&self) -> Vec<String> {
        let shown = self.app.sandboxes.snapshot(Some(&self.id.to_hex())).await;
        assert!(shown.iter().all(|sandbox| sandbox.environment == crate::sandbox_functions::ENVIRONMENT), "{shown:?}");
        shown.into_iter().map(|sandbox| sandbox.name).collect()
    }
}

/// Nothing of a test stays, also of one which failed.
impl Drop for Server {
    fn drop(&mut self) {
        if !self.is_docker {
            return;
        }
        let docker = |args: &[&str]| {
            let output = std::process::Command::new("docker").args(args).output();
            output.map(|output| String::from_utf8_lossy(&output.stdout).into_owned()).unwrap_or_default()
        };
        let name = format!("name=AM____{}____", self.port);
        for container in docker(&["ps", "-aq", "--filter", &name]).split_whitespace() {
            docker(&["rm", "-f", container]);
        }
        docker(&["volume", "rm", "-f", &crate::sandbox_functions::volume(&self.id.to_hex())]);
    }
}

/// The tests of functions which run, each way they can.
macro_rules! wherever_they_run {
    ($($test:ident)*) => {
        wherever_they_run! { @ as_processes Process $($test)* }
        wherever_they_run! { @ in_a_sandbox_of_this_machine Sandbox $($test)* }
        wherever_they_run! { @ in_a_sandbox_of_docker Docker $($test)* }
    };
    (@ $module:ident $way:ident $($test:ident)*) => {
        mod $module {
            $(
                #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
                async fn $test() {
                    super::$test(super::Way::$way).await;
                }
            )*
        }
    };
}

wherever_they_run! {
    a_function_runs_with_its_own_variables
    a_function_runs_in_deno
    every_way_to_serve_is_asked
    an_answer_comes_as_it_is_made
    a_function_may_be_a_web_socket
    a_function_which_is_broken_says_why
    what_goes_on_after_an_answer_comes_to_its_end
    a_function_sees_its_own_secrets_and_files_alone
    a_function_trusts_the_authority_the_engine_is_told_of
    a_loop_without_an_end_is_ended
    the_settings_of_a_function_are_the_ones_of_supabase
    calls_at_once_start_a_function_once
    a_function_ends_when_the_engine_goes
    what_the_account_says_of_its_functions_is_followed
    a_function_without_an_end_to_its_memory_ends_alone
    the_models_of_a_server_are_asked_as_on_supabase
    the_embeddings_of_supabase_are_the_same
    private_packages_come_from_their_registry
}

/// A project with functions of the test : `(path below supabase/functions, text)`, and settings of Supabase.
pub(crate) struct Functioning {
    pub(crate) app: tempfile::TempDir,
    pub(crate) context: Context,
    pub(crate) server: Option<Server>,
}

impl Functioning {
    pub(crate) async fn new(way: Way, settings: &str, files: &[(&str, &str)]) -> Self {
        let mut made = Self::made(settings, files);
        made.server = way.give(&made.context, bson::Document::new()).await;
        made
    }

    /// Without a server.
    pub(crate) fn made(settings: &str, files: &[(&str, &str)]) -> Self {
        // Not where temporary files are : a function may read those.
        let program = std::env::current_exe().unwrap();
        let app = tempfile::tempdir_in(program.parent().unwrap()).unwrap();
        let own = app.path().join("api_maker");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::create_dir_all(app.path().join("supabase")).unwrap();
        std::fs::write(
            own.join("config.toml"),
            "[project]\nname = \"fns\"\n\n[db]\nurl = \"postgresql://postgres:postgres@127.0.0.1:1/postgres\"\n",
        )
        .unwrap();
        std::fs::write(app.path().join("supabase").join("config.toml"), format!("project_id = \"fns\"\n{settings}"))
            .unwrap();
        for (path, text) in files {
            write(app.path(), path, text);
        }
        let context = Context::of_folder(&std::fs::canonicalize(&own).unwrap(), &|_| None).unwrap();
        Self { app, context, server: None }
    }

    /// The end of the test : its functions end, and so does their sandbox.
    pub(crate) async fn end(self) {
        self.context.functions.stop().await;
        if let Some(server) = &self.server {
            server.app.sandboxes.shutdown().await;
        }
    }

    pub(crate) fn write(&self, path: &str, text: &str) {
        // The time of a file is told in milliseconds.
        std::thread::sleep(Duration::from_millis(20));
        write(self.app.path(), path, text);
    }

    /// Asks a function with the key of the project : the status, and the text of the answer.
    pub(crate) async fn ask(&self, path: &str) -> (u16, String) {
        let key = self.context.keys.publishable[0].clone();
        let asked = asked("GET", &format!("/functions/v1/{path}"), &[("host", "api.test:54321"), ("apikey", &key)]);
        let reply = handle(&self.context, &asked, 0).await;
        (reply.status, String::from_utf8_lossy(&reply.body).into_owned())
    }

    pub(crate) fn lines(&self, name: &str) -> Vec<String> {
        let lines = self.context.functions.lines(Some(name));
        lines.iter().filter_map(|line| line["text"].as_str().map(str::to_owned)).collect()
    }

    /// Waits, a little, until a function wrote a line.
    async fn wrote(&self, name: &str, text: &str) -> bool {
        for _ in 0..100 {
            if self.lines(name).iter().any(|line| line.contains(text)) {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        false
    }
}

fn write(app: &Path, path: &str, text: &str) {
    let path = app.join("supabase").join("functions").join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

async fn a_function_runs_in_deno(way: Way) {
    if !way.is_there().await {
        return;
    }
    let (app, context) = project();
    let server = way.give(&context, bson::Document::new()).await;
    let mut call =
        asked("POST", "/functions/v1/hello/a/b?name=Deno", &[("host", "example.test:54321"), ("apikey", "anything")]);
    call.body = Bytes::from_static(b"raw body");
    let reply = handle(&context, &call, 0).await;
    assert_eq!(reply.status, 200, "{}", String::from_utf8_lossy(&reply.body));
    assert_eq!(header(&reply, "x-made-by"), Some("hello"));
    assert_eq!(
        body(&reply),
        json!({
            "greeting": "Hello Deno!", "path": "/hello/a/b", "body": "raw body", "secret": "from-env-file",
            // The folder of the person who runs the engine is not told ; the one of a sandbox is the sandbox's.
            "home": if way == Way::Process { Value::Null } else { body(&reply)["home"].clone() },
        })
    );
    let homes = context.functions.homes.describe(&context).await;
    match &server {
        Some(server) => {
            assert_eq!((&homes["in"], &homes["why"]), (&json!("sandbox"), &Value::Null), "{homes}");
            assert_eq!(server.sandboxes().await, [homes["sandbox"]["name"].as_str().unwrap_or_default()]);
        }
        None => assert_eq!((&homes["in"], &homes["sandbox"]), (&json!("process"), &Value::Null), "{homes}"),
    }
    // The status of the function is kept.
    let teapot = handle(&context, &asked("GET", "/functions/v1/hello?fail", &[]), 0).await;
    assert_eq!(teapot.status, 418);
    // A change of a file of the function, or of `_shared`, is seen at the next call ; so is one of a secret.
    std::thread::sleep(Duration::from_millis(20));
    let functions = app.path().join("supabase").join("functions");
    std::fs::write(functions.join("_shared/greeting.mjs"), "export const greeting = (name) => `Hi ${name}!`\n")
        .unwrap();
    let again = handle(&context, &asked("GET", "/functions/v1/hello?name=Again", &[]), 0).await;
    assert_eq!(body(&again)["greeting"], "Hi Again!");
    std::fs::write(functions.join(".env"), "WEBHOOK_SECRET=changed\n").unwrap();
    *context.secrets.lock() = None;
    let again = handle(&context, &asked("GET", "/functions/v1/hello", &[]), 0).await;
    assert_eq!(body(&again)["secret"], "changed");
    // `export default { fetch }`, behind verify_jwt.
    let guarded =
        handle(&context, &asked("GET", "/functions/v1/guarded", &[("apikey", &context.keys.publishable[0])]), 0).await;
    assert_eq!((guarded.status, guarded.body.as_ref()), (200, b"in".as_slice()));
    assert_eq!(context.functions.state("guarded"), (true, None));
    assert_eq!(context.functions.state("imported"), (false, None), "nobody called it");
    context.functions.stop().await;
    assert_eq!(context.functions.state("guarded"), (false, None));
    if let Some(server) = &server {
        server.app.sandboxes.shutdown().await;
    }
}

async fn every_way_to_serve_is_asked(way: Way) {
    if !way.is_there().await {
        return;
    }
    let project = Functioning::new(way,
        "",
        &[
            (
                "typed/index.ts",
                "interface Task { title: string }\nenum Mood { Good = 'good' }\nconst task: Task = { title: 'typed' }\n\
                 Deno.serve({ port: 8000, onListen: ({ port }) => console.log(`told ${port}`) }, (req: Request, info: Deno.ServeHandlerInfo) =>\n\
                 Response.json({ ...task, mood: Mood.Good, url: req.url, from: (info.remoteAddr as Deno.NetAddr).hostname }))\n",
            ),
            (
                "errors/index.ts",
                "Deno.serve({ handler: () => { throw new Error('mine') }, onError: (error) => new Response(`caught ${(error as Error).message}`, { status: 409 }) })\n",
            ),
            (
                // As `serve` of `https://deno.land/std@0.168.0/http/server.ts` does it.
                "older/index.ts",
                "const listener = Deno.listen({ port: 8000, hostname: '0.0.0.0', transport: 'tcp' })\n\
                 ;(async () => {\n  while (true) {\n    const connection = await listener.accept()\n    const http = (Deno as any).serveHttp(connection)\n\
                 ;(async () => {\n      while (true) {\n        const event = await http.nextRequest()\n        if (event === null) break\n\
                 await event.respondWith(new Response(`older ${new URL(event.request.url).search} ${connection.remoteAddr.hostname}`))\n      }\n    })()\n  }\n})()\n",
            ),
            (
                "node/index.ts",
                "import { createServer } from 'node:http'\nimport { Buffer } from 'node:buffer'\n\
                 createServer((request, response) => { response.setHeader('x-kept', 'yes'); response.end(Buffer.from(`node ${request.method} ${request.url} ${request.headers['x-forwarded-host']}`)) }).listen(3000)\n",
            ),
            ("plain/index.js", "export default (request) => new Response(`plain ${new URL(request.url).pathname}`)\n"),
        ],
    ).await;
    let (status, typed) = project.ask("typed?x=1").await;
    assert_eq!(status, 200, "{typed}");
    let typed: Value = serde_json::from_str(&typed).unwrap();
    assert_eq!(
        typed,
        json!({ "title": "typed", "mood": "good", "url": "http://api.test:54321/typed?x=1", "from": "127.0.0.1" })
    );
    assert!(project.wrote("typed", "told 8000").await);
    assert_eq!(project.ask("errors").await, (409, "caught mine".to_owned()));
    assert_eq!(project.ask("older?a=b").await, (200, "older ?a=b 127.0.0.1".to_owned()));
    assert_eq!(project.ask("older?a=c").await, (200, "older ?a=c 127.0.0.1".to_owned()), "again");
    assert_eq!(project.ask("node/deep?q=1").await, (200, "node GET /node/deep?q=1 api.test:54321".to_owned()));
    assert_eq!(project.ask("plain/x").await, (200, "plain /plain/x".to_owned()));
    project.end().await;
}

async fn an_answer_comes_as_it_is_made(way: Way) {
    if !way.is_there().await {
        return;
    }
    let project = Functioning::new(way,
        "",
        &[(
            "events/index.ts",
            "Deno.serve((req) => {\n  let left = 3\n  const body = new ReadableStream({\n    async pull(to) {\n      if (left-- === 0) return to.close()\n\
             to.enqueue(new TextEncoder().encode(`data: ${left}\\n\\n`))\n      await new Promise((done) => setTimeout(done, 400))\n    },\n\
             cancel: () => console.log('the caller went'),\n  })\n  return new Response(body, { headers: { 'content-type': 'text/event-stream' } })\n})\n",
        )],
    ).await;
    let key = project.context.keys.publishable[0].clone();
    let call = asked("GET", "/functions/v1/events", &[("apikey", &key)]);
    let Answer::Streamed { status, headers, mut body } = super::handle(&project.context, &call, 0).await else {
        panic!("a whole answer")
    };
    assert_eq!(status, 200);
    assert!(headers.contains(&("content-type".to_owned(), "text/event-stream".to_owned())), "{headers:?}");
    let mut pieces = Vec::new();
    let mut first = None;
    while let Some(frame) = body.frame().await {
        let piece = frame.expect("a piece").into_data().expect("data");
        first.get_or_insert_with(std::time::Instant::now);
        pieces.push(String::from_utf8_lossy(&piece).into_owned());
    }
    assert_eq!(pieces.concat(), "data: 2\n\ndata: 1\n\ndata: 0\n\n");
    assert!(first.unwrap().elapsed() > Duration::from_millis(600), "the first piece came before the last was made");
    // A caller who goes away ends it.
    let Answer::Streamed { mut body, .. } = super::handle(&project.context, &call, 0).await else { panic!("whole") };
    assert!(body.frame().await.is_some());
    drop(body);
    assert!(project.wrote("events", "the caller went").await, "{:?}", project.lines("events"));
    project.end().await;
}

async fn a_function_may_be_a_web_socket(way: Way) {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    if !way.is_there().await {
        return;
    }
    let project = Functioning::new(way,
        "\n[functions.talk]\nverify_jwt = false\n",
        &[(
            "talk/index.ts",
            "Deno.serve((req) => {\n  if (req.headers.get('upgrade') !== 'websocket') return new Response('no socket', { status: 426 })\n\
             const { socket, response } = Deno.upgradeWebSocket(req)\n  const name = new URL(req.url).searchParams.get('name')\n\
             socket.onmessage = (event) => socket.send(`${name} heard ${event.data}`)\n  return response\n})\n",
        )],
    ).await;
    let key = "dGhlIHNhbXBsZSBub25jZQ==";
    let call = asked(
        "GET",
        "/functions/v1/talk?name=it",
        &[
            ("host", "api.test"),
            ("upgrade", "websocket"),
            ("connection", "Upgrade"),
            ("sec-websocket-key", key),
            ("sec-websocket-version", "13"),
        ],
    );
    let Ok(Socket { headers, mut connection }) = socket(&project.context, &call, 0).await else { panic!("no socket") };
    let accept = headers.iter().find(|(name, _)| name == "sec-websocket-accept").map(|(_, value)| value.as_str());
    assert_eq!(accept, Some("s3pPLMBiTxaQ9kYGzzhZRbK+xOo="), "RFC 6455, 1.3");
    // A text of a client (RFC 6455, 5.2) : final, masked ; the answer of the server is not masked.
    let mask = [1_u8, 2, 3, 4];
    let masked = b"hello".iter().zip(mask.iter().cycle()).map(|(letter, mask)| letter ^ mask);
    let frame: Vec<u8> = [0x81, 0x80 | 5].into_iter().chain(mask).chain(masked).collect();
    connection.write_all(&frame).await.unwrap();
    let mut heard = [0_u8; 2 + "it heard hello".len()];
    tokio::time::timeout(Duration::from_secs(10), connection.read_exact(&mut heard)).await.expect("an echo").unwrap();
    assert_eq!((heard[0], usize::from(heard[1])), (0x81, heard.len() - 2));
    assert_eq!(&heard[2..], b"it heard hello");
    // What the function answers instead of a socket is the answer.
    let refused = asked("GET", "/functions/v1/talk", &[("sec-websocket-key", key)]);
    assert_eq!(handle(&project.context, &refused, 0).await.status, 426);
    let nobody = asked("GET", "/functions/v1/no-such", &[("upgrade", "websocket")]);
    let Err(answer) = socket(&project.context, &nobody, 0).await else { panic!("a socket") };
    assert_eq!(answer.whole().await.status, 404);
    project.end().await;
}

async fn a_function_which_is_broken_says_why(way: Way) {
    if !way.is_there().await {
        return;
    }
    let project = Functioning::new(way,
        "",
        &[
            ("broken/index.ts", "import { x } from './missing.ts'\nDeno.serve(() => new Response(x))\n"),
            (
                "throws/index.ts",
                "Deno.serve((req) => { if (req.url.includes('late')) { Promise.reject(new Error('nobody waits')); return new Response('went on') } if (req.url.includes('none')) return; throw new Error('boom') })\n",
            ),
            ("silent/index.ts", "console.log('I do nothing')\n"),
            ("early/index.ts", "Promise.reject(new Error('an aside'))\nawait new Promise((next) => setTimeout(next, 50))\nthrow new Error('not today')\n"),
            ("aside/index.ts", "Promise.reject(new Error('an aside'))\nawait new Promise((next) => setTimeout(next, 50))\nDeno.serve(() => new Response('here'))\n"),
        ],
    ).await;
    // Code which throws before it serves says so at once, and what fails beside it does not end it.
    let began = std::time::Instant::now();
    assert_eq!(
        project.ask("early").await,
        (500, r#"{"code":"WORKER_ERROR","message":"Function exited due to an error (please check logs)"}"#.to_owned())
    );
    assert!(began.elapsed() < Duration::from_secs(60), "{:?}", began.elapsed());
    assert!(project.wrote("early", "Error: not today").await);
    assert_eq!(project.ask("aside").await, (200, "here".to_owned()));
    let (status, refused) = project.ask("broken").await;
    assert_eq!(
        (status, refused.as_str()),
        (503, r#"{"code":"BOOT_ERROR","message":"Function failed to start (please check logs)"}"#)
    );
    let (runs, problem) = project.context.functions.state("broken");
    assert!(!runs);
    assert!(
        problem.as_ref().is_some_and(|why| why.contains("Module not found") && why.contains("missing.ts")),
        "{problem:?}"
    );
    // Its packages can not be fetched either, and it says the same.
    let code = code_of(&project.context, "broken").unwrap();
    let why = project.context.functions.fetch(&project.context, "broken", &code).await.expect_err("it is broken");
    assert!(why.contains("missing.ts"), "{why}");
    project.write("broken/missing.ts", "export const x = 'mended'\n");
    assert_eq!(project.ask("broken").await, (200, "mended".to_owned()));
    assert_eq!(project.context.functions.state("broken"), (true, None));
    let (status, thrown) = project.ask("throws").await;
    assert_eq!((status, thrown.as_str()), (500, "Internal Server Error"));
    assert_eq!(project.ask("throws?none").await, (502, "Bad Gateway".to_owned()));
    assert!(project.wrote("throws", "Error: boom").await);
    // A promise nobody waits for does not end the function.
    assert_eq!(project.ask("throws?late").await, (200, "went on".to_owned()));
    assert!(project.wrote("throws", "nobody waits").await);
    assert_eq!(project.ask("silent").await.0, 503);
    assert!(
        project.lines("silent").iter().any(|line| line.contains("serves nothing")),
        "{:?}",
        project.lines("silent")
    );
    project.end().await;
}

async fn what_goes_on_after_an_answer_comes_to_its_end(way: Way) {
    if !way.is_there().await {
        return;
    }
    let file = |version: &str| {
        format!(
            "Deno.serve(() => {{\n  EdgeRuntime.waitUntil(new Promise((done) => setTimeout(() => {{ console.log('{version} is done'); done(0) }}, 700)))\n\
             return new Response('{version}')\n}})\naddEventListener('beforeunload', (event) => console.log('{version} ends :', (event as CustomEvent).detail.reason))\n"
        )
    };
    let project = Functioning::new(way, "", &[("tasks/index.ts", &file("one"))]).await;
    assert_eq!(project.ask("tasks").await, (200, "one".to_owned()));
    // Replaced while its task goes on : the new one answers, the old one ends after its task.
    project.write("tasks/index.ts", &file("two"));
    assert_eq!(project.ask("tasks").await, (200, "two".to_owned()));
    assert!(project.wrote("tasks", "one ends : termination").await, "{:?}", project.lines("tasks"));
    let lines = project.lines("tasks");
    let at = |text: &str| lines.iter().position(|line| line == text);
    assert!(at("one is done") < at("one ends : termination"), "{lines:?}");
    project.context.functions.stop().await;
    assert!(project.wrote("tasks", "two ends : termination").await, "it hears that the engine goes");
}

async fn a_function_sees_its_own_secrets_and_files_alone(way: Way) {
    if !way.is_there().await {
        return;
    }
    let project = Functioning::new(way,
        "\n[functions.look]\nstatic_files = [\"./pages/*.html\"]\n\n[edge_runtime.secrets]\nMINE = \"yes\"\n",
        &[
            (
                "look/index.ts",
                "const tried = async (what: () => unknown) => { try { return await what() } catch (error) { return (error as Error).name } }\n\
                 Deno.serve(async () => Response.json({\n  names: Object.keys(Deno.env.toObject()).sort(),\n\
                 own: await tried(() => Deno.readTextFile(new URL('./note.txt', import.meta.url))),\n\
                 page: await tried(() => Deno.readTextFile(new URL('../../pages/mail.html', import.meta.url))),\n\
                 settings: await tried(() => Deno.readTextFile(new URL('../../../api_maker/config.toml', import.meta.url))),\n\
                 hosts: await tried(() => Deno.readTextFile('/etc/hosts')),\n\
                 temporary: await tried(async () => { const file = await Deno.makeTempFile(); await Deno.writeTextFile(file, 'kept'); const kept = await Deno.readTextFile(file); await Deno.remove(file); return kept }),\n\
                 elsewhere: await tried(() => Deno.writeTextFile(new URL('./written.txt', import.meta.url), 'x')),\n\
                 program: await tried(() => new Deno.Command('/bin/ls').output()),\n}))\n",
            ),
            ("look/note.txt", "a note"),
        ],
    ).await;
    std::fs::create_dir_all(project.app.path().join("supabase/pages")).unwrap();
    std::fs::write(project.app.path().join("supabase/pages/mail.html"), "<p>").unwrap();
    let (status, seen) = project.ask("look").await;
    assert_eq!(status, 200, "{seen}");
    let seen: Value = serde_json::from_str(&seen).unwrap();
    let mut names: Vec<String> = environment(&project.context).into_iter().map(|(name, _)| name).collect();
    // What the runtime of Supabase says of itself.
    names.extend(["SB_EXECUTION_ID", "SUPABASE_FUNCTION_SLUG", "SB_REGION", "DENO_DEPLOYMENT_ID"].map(str::to_owned));
    names.sort();
    let proxies = |name: &str| name.to_ascii_lowercase().ends_with("_proxy");
    let visible: Vec<&str> =
        seen["names"].as_array().unwrap().iter().filter_map(Value::as_str).filter(|name| !proxies(name)).collect();
    if way == Way::Process {
        assert_eq!(visible, names);
    } else {
        // The variables of its sandbox are there too (`PATH`), but the ones of API Maker and of Deno.
        assert!(names.iter().all(|name| visible.contains(&name.as_str())), "{visible:?}");
        let is_of_deno = |name: &str| name.starts_with("DENO_") && name != "DENO_DEPLOYMENT_ID";
        assert!(!visible.iter().any(|name| name.starts_with("AM_") || is_of_deno(name)), "{visible:?}");
        assert!(visible.contains(&"PATH"), "{visible:?}");
    }
    assert!(names.contains(&"MINE".to_owned()));
    assert_eq!((&seen["own"], &seen["page"], &seen["temporary"]), (&json!("a note"), &json!("<p>"), &json!("kept")));
    for refused in ["hosts", "program"] {
        assert_eq!(seen[refused], json!("NotCapable"), "{refused}");
    }
    // The settings of the engine : not allowed beside it, not there at all in a sandbox.
    assert_eq!(seen["settings"], json!(if way == Way::Process { "NotCapable" } else { "NotFound" }));
    // (The folder of a sandbox of this machine is one of temporary files.)
    if way != Way::Sandbox {
        assert_eq!(seen["elsewhere"], json!("NotCapable"));
    }
    project.end().await;
}

/// An authority of one's own (a mail server, a proxy of a company) : the variables of Deno which name it are read, and
/// the function does not see them.
async fn a_function_trusts_the_authority_the_engine_is_told_of(way: Way) {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    if !way.is_there().await {
        return;
    }
    let Some((file, key)) = std::env::var_os("DENO_CERT").zip(std::env::var_os("AM_TEST_KEY")) else {
        // The authority is made here, and a process of its own is told of it.
        let folder = tempfile::tempdir().unwrap();
        let made = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()]).expect("a certificate");
        let (file, key) = (folder.path().join("authority.pem"), folder.path().join("key.der"));
        std::fs::write(&file, made.cert.pem()).unwrap();
        std::fs::write(&key, made.signing_key.serialize_der()).unwrap();
        let test = format!(
            "supabase::functions::tests::{}::a_function_trusts_the_authority_the_engine_is_told_of",
            way.module()
        );
        let told = [("DENO_CERT", file.as_os_str()), ("AM_TEST_KEY", key.as_os_str())];
        assert!(crate::testing::ran_alone_with(&test, &told));
        return;
    };
    let pem = std::fs::read_to_string(file).unwrap();
    let body: String = pem.lines().filter(|line| !line.starts_with("-----")).collect();
    let certificate = rustls::pki_types::CertificateDer::from(am_value::base64::decode_like_node(&body));
    let key = rustls::pki_types::PrivatePkcs8KeyDer::from(std::fs::read(key).unwrap());
    let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![certificate], key.into())
        .unwrap();
    let listening = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listening.local_addr().unwrap().port();
    tokio::spawn(async move {
        let acceptor = tokio_rustls::TlsAcceptor::from(std::sync::Arc::new(config));
        while let Ok((tcp, _)) = listening.accept().await {
            let Ok(mut stream) = acceptor.accept(tcp).await else { continue };
            let _ = stream.read(&mut [0; 2048]).await;
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 4\r\nconnection: close\r\n\r\nfine").await;
            let _ = stream.shutdown().await;
        }
    });
    // (A server of this machine, which a secret names : a sandbox has it at the same address.)
    let server = format!("\n[edge_runtime.secrets]\nMAILS = \"https://localhost:{port}/\"\n");
    let code = "Deno.serve(async () => Response.json([await (await fetch(Deno.env.get('MAILS')!)).text(), Deno.env.get('DENO_CERT') ?? null]))\n";
    let project = Functioning::new(way, &server, &[("trusts/index.ts", code)]).await;
    let (status, said) = project.ask("trusts").await;
    assert_eq!((status, said.as_str()), (200, "[\"fine\",null]"), "{:?}", project.lines("trusts"));
    project.end().await;
}

async fn a_loop_without_an_end_is_ended(way: Way) {
    if !way.is_there().await {
        return;
    }
    let project = Functioning::new(way,
        "\n[edge_runtime]\ntimeout = \"1s\"\n",
        &[(
            "loops/index.ts",
            "Deno.serve(async (req) => { if (req.url.includes('spin')) while (true) {} ; if (req.url.includes('slow')) await new Promise((done) => setTimeout(done, 2500)); return new Response('ok') })\n",
        )],
    ).await;
    assert_eq!(project.ask("loops").await, (200, "ok".to_owned()));
    let code = code_of(&project.context, "loops").unwrap();
    let place = async || project.context.functions.place(&project.context, "loops", &code).await.unwrap().token;
    let first = place().await;
    // Slow : the caller is told, the function goes on.
    let limit =
        r#"{"code":"WORKER_LIMIT","message":"Worker failed to respond due to a resource limit (please check logs)"}"#;
    assert_eq!(project.ask("loops?slow").await, (546, limit.to_owned()));
    assert_eq!(place().await, first);
    // A loop : no other request gets through, so it is ended ; the next one starts it.
    assert_eq!(project.ask("loops?spin").await, (546, limit.to_owned()));
    assert_eq!(project.ask("loops").await, (200, "ok".to_owned()));
    assert_ne!(place().await, first);
    project.end().await;
}

async fn the_settings_of_a_function_are_the_ones_of_supabase(way: Way) {
    if !way.is_there().await {
        return;
    }
    let says = |from: &str| format!("export const who = '{from}'\n");
    let entry = "import { who } from 'who'\nDeno.serve(() => new Response(who))\n";
    let project = Functioning::new(
        way,
        "\n[functions.named]\nimport_map = \"./maps/named.json\"\n\n[functions.off]\nenabled = false\n",
        &[
            ("_shared/one.ts", &says("deno.json")),
            ("_shared/two.ts", &says("import_map.json")),
            ("_shared/three.ts", &says("all functions")),
            ("_shared/four.ts", &says("config.toml")),
            ("config/index.ts", entry),
            ("config/deno.json", r#"{ "imports": { "who": "../_shared/one.ts" }, "nodeModulesDir": "auto" }"#),
            ("map/index.ts", entry),
            ("map/import_map.json", r#"{ "imports": { "who": "../_shared/two.ts" } }"#),
            ("shared/index.ts", entry),
            ("import_map.json", r#"{ "imports": { "who": "./_shared/three.ts" } }"#),
            ("named/index.ts", entry),
            ("named/deno.json", r#"{ "imports": { "who": "../_shared/one.ts" } }"#),
            ("off/index.ts", entry),
        ],
    )
    .await;
    // The app around them has settings of its own, which are not theirs.
    std::fs::write(project.app.path().join("package.json"), r#"{ "dependencies": { "who": "file:./nowhere" } }"#)
        .unwrap();
    std::fs::write(project.app.path().join("deno.json"), r#"{ "imports": { "who": "./nowhere.ts" } }"#).unwrap();
    std::fs::create_dir_all(project.app.path().join("supabase/maps")).unwrap();
    std::fs::write(
        project.app.path().join("supabase/maps/named.json"),
        r#"{ "imports": { "who": "../functions/_shared/four.ts" } }"#,
    )
    .unwrap();
    for (name, from) in
        [("config", "deno.json"), ("map", "import_map.json"), ("shared", "all functions"), ("named", "config.toml")]
    {
        let answer = project.ask(name).await;
        assert_eq!(answer, (200, from.to_owned()), "{name} : {:?}", project.context.functions.state(name));
    }
    assert_eq!(project.ask("off").await, (404, "Function not found".to_owned()));
    assert_eq!(names(&project.context), ["config", "map", "named", "shared"]);
    project.end().await;
}

async fn calls_at_once_start_a_function_once(way: Way) {
    if !way.is_there().await {
        return;
    }
    let project = Functioning::new(
        way,
        "",
        &[("once/index.ts", "console.log('started')\nDeno.serve(() => new Response('ok'))\n")],
    )
    .await;
    let asked = futures_util::future::join_all((0..20).map(|_| project.ask("once"))).await;
    assert!(asked.iter().all(|answer| *answer == (200, "ok".to_owned())), "{asked:?}");
    assert_eq!(project.lines("once"), ["started"]);
    project.end().await;
}

async fn a_function_ends_when_the_engine_goes(way: Way) {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    if !way.is_there().await {
        return;
    }
    let project = Functioning::new(way, "", &[("stays/index.ts", "Deno.serve(() => new Response('ok'))\n")]).await;
    assert_eq!(project.ask("stays").await.0, 200);
    let code = code_of(&project.context, "stays").unwrap();
    let at = project.context.functions.place(&project.context, "stays", &code).await.unwrap();
    assert!(at.connect().await.is_ok());
    // A stranger is told nothing : one of this machine, or of the sandbox.
    let mut stranger = at.connect().await.unwrap();
    stranger.write_all(b"GET /stays HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\r\n").await.unwrap();
    let mut answer = String::new();
    stranger.read_to_string(&mut answer).await.unwrap();
    assert!(answer.starts_with("HTTP/1.1 403") && answer.ends_with(r#"{"message":"Not the engine"}"#), "{answer}");
    if way == Way::Docker {
        assert!(
            tokio::net::TcpStream::connect(("127.0.0.1", at.port)).await.is_err(),
            "no port of it is this machine's"
        );
    }
    drop(project);
    let mut gone = false;
    for _ in 0..100 {
        if at.connect().await.is_err() {
            gone = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(gone, "the function did not end");
}

/// The account of the project says what its functions may do, and what they may take : what it saves is followed by the
/// functions which run. Another sandbox is made when this one may take more, or less, of its machine ; they go there
/// once it is ready.
async fn what_the_account_says_of_its_functions_is_followed(way: Way) {
    if !way.is_there().await {
        return;
    }
    let project = Functioning::new(
        way,
        "",
        &[(
            "may/index.ts",
            "const tried = async (what: () => unknown) => { try { return await what() } catch (error) { return (error as Error).name } }\n\
             Deno.serve(async () => Response.json([\n  await tried(async () => new TextDecoder().decode((await new Deno.Command('sh', { args: ['-c', 'echo ran'], clearEnv: true }).output()).stdout)),\n\
             await tried(async () => (await fetch('http://nowhere.invalid')).status),\n  Deno.env.get('SUPABASE_FUNCTION_SLUG'),\n]))\n",
        )],
    )
    .await;
    let Some(server) = &project.server else { return project.end().await };
    // As on Supabase : no other program, any host (this one is none).
    assert_eq!(project.ask("may").await, (200, r#"["NotCapable","TypeError","may"]"#.to_owned()));
    let before = server.sandboxes().await;
    server.says(bson::doc! { "permissions": { "run": ["sh"], "net": ["api.example.com"] }, "memoryMb": 128 }).await;
    let mut said = (0, String::new());
    for _ in 0..200 {
        said = project.ask("may").await;
        if said.1.contains("ran") {
            break;
        }
        // The function as it was answers meanwhile.
        assert_eq!(said.0, 200, "{said:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(said, (200, r#"["ran\n","NotCapable","may"]"#.to_owned()), "{:?}", project.lines("may"));
    assert_eq!(server.sandboxes().await, before, "what a function may do makes no sandbox anew");
    // The sandbox itself may take less : another one takes its place, and no call fails meanwhile.
    let less = bson::doc! { "permissions": { "run": ["sh"] }, "sandboxMemoryMb": 512, "sandboxProcessors": 1.5 };
    server.says(less).await;
    let mut after = before.clone();
    for _ in 0..200 {
        let said = project.ask("may").await;
        assert_eq!(said.0, 200, "{said:?}");
        after = server.sandboxes().await;
        if after.len() == 1 && after != before {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(after.len() == 1 && after != before, "{before:?} {after:?}");
    assert_eq!(project.ask("may").await.1, r#"["ran\n","TypeError","may"]"#);
    // Processes of the machine of the server : the sandbox is not kept for them, and a program they may start is found.
    if has_deno().await {
        server.says(bson::doc! { "runIn": "process", "permissions": { "run": ["sh"], "net": false } }).await;
        for _ in 0..200 {
            let said = project.ask("may").await;
            assert_eq!(said.0, 200, "{said:?}");
            if server.sandboxes().await.is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert_eq!(server.sandboxes().await, Vec::<String>::new());
        assert_eq!(project.ask("may").await, (200, r#"["ran\n","NotCapable","may"]"#.to_owned()));
    }
    project.end().await;
}

/// A function which takes more memory than it may ends alone : the next call starts it again, and no other one notices.
async fn a_function_without_an_end_to_its_memory_ends_alone(way: Way) {
    if !way.is_there().await {
        return;
    }
    let project = Functioning::new(
        way,
        "",
        &[
            (
                "takes/index.ts",
                "Deno.serve((req) => { if (!req.url.includes('all')) return new Response('ok'); const kept: unknown[] = []; while (true) kept.push(new Array(1e5).fill(kept.length)) })\n",
            ),
            ("other/index.ts", "let asked = 0\nDeno.serve(() => new Response(String(++asked)))\n"),
        ],
    )
    .await;
    let Some(server) = &project.server else { return project.end().await };
    server.says(bson::doc! { "memoryMb": 64 }).await;
    assert_eq!(project.ask("other").await, (200, "1".to_owned()));
    assert_eq!(project.ask("takes").await, (200, "ok".to_owned()));
    let error = r#"{"code":"WORKER_ERROR","message":"Function exited due to an error (please check logs)"}"#;
    assert_eq!(project.ask("takes?all").await, (500, error.to_owned()));
    assert!(project.wrote("takes", "JavaScript out of memory").await, "{:?}", project.lines("takes"));
    assert_eq!(project.ask("takes").await, (200, "ok".to_owned()));
    assert_eq!(project.ask("other").await, (200, "2".to_owned()), "it still runs");
    project.end().await;
}

/// A server of this machine which answers each request with what `answer` makes of its first line, its headers and its body.
async fn serving(answer: impl Fn(&str, &str) -> String + Send + Sync + 'static) -> u16 {
    let listening = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listening.local_addr().unwrap().port();
    let answer = Arc::new(answer);
    // (`localhost` may be `::1` first, where another program could have the same port.)
    let beside = tokio::net::TcpListener::bind(("::1", port)).await;
    for listening in std::iter::once(listening).chain(beside.ok()) {
        let answer = Arc::clone(&answer);
        tokio::spawn(async move {
            while let Ok((stream, _)) = listening.accept().await {
                tokio::spawn(answers(stream, Arc::clone(&answer)));
            }
        });
    }
    port
}

/// Answers the one request of a connection.
async fn answers(
    mut stream: tokio::net::TcpStream,
    answer: Arc<impl Fn(&str, &str) -> String + Send + Sync + 'static>,
) {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let mut asked = Vec::new();
    let mut piece = [0_u8; 4096];
    let (head, body) = loop {
        let Ok(read) = stream.read(&mut piece).await else { return };
        asked.extend_from_slice(&piece[..read]);
        let text = String::from_utf8_lossy(&asked).into_owned();
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            if read == 0 {
                return;
            }
            continue;
        };
        let length = head.to_ascii_lowercase().split_once("content-length: ").map(|(_, rest)| {
            rest.chars().take_while(char::is_ascii_digit).collect::<String>().parse::<usize>().unwrap()
        });
        if body.len() >= length.unwrap_or(0) || read == 0 {
            break (head.to_owned(), body.to_owned());
        }
    };
    let _ = stream.write_all(answer(&head, &body).as_bytes()).await;
    let _ = stream.shutdown().await;
}

fn answered(status: &str, kind: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\ncontent-type: {kind}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// `new Supabase.ai.Session('mistral')` : a server of the project's own (`AI_INFERENCE_API_HOST`), Ollama or one which
/// answers as OpenAI, whole or as the answer is made.
async fn the_models_of_a_server_are_asked_as_on_supabase(way: Way) {
    if !way.is_there().await {
        return;
    }
    let port = serving(|head, body| {
        let asked: Value = serde_json::from_str(body).unwrap_or_default();
        let (stream, model) = (asked["stream"] == true, asked["model"].as_str().unwrap_or_default());
        if model == "missing" {
            return answered("404 Not Found", "application/json", r#"{"error":"model 'missing' not found"}"#);
        }
        if head.starts_with("POST /api/generate ") {
            let said = format!("{model} heard {}", asked["prompt"].as_str().unwrap_or_default());
            return if stream {
                let lines = said.split(' ').map(|word| format!("{}\n", json!({ "response": word, "done": false })));
                let lines = lines.collect::<String>() + &format!("{}\n", json!({ "response": "", "done": true }));
                answered("200 OK", "application/x-ndjson", &lines)
            } else {
                answered("200 OK", "application/json", &json!({ "response": said, "done": true }).to_string())
            };
        }
        assert!(head.starts_with("POST /v1/chat/completions "), "{head}");
        let key =
            if head.to_ascii_lowercase().contains("authorization: bearer sk-mine") { "with a key" } else { "alone" };
        let said = format!("{} {key}", asked["messages"][0]["content"].as_str().unwrap_or_default());
        if !stream {
            let choice = json!({ "message": { "content": said }, "finish_reason": "stop" });
            return answered("200 OK", "application/json", &json!({ "choices": [choice] }).to_string());
        }
        let event = |delta: Value, finish: Value| {
            format!("data: {}\n\n", json!({ "choices": [{ "delta": delta, "finish_reason": finish }] }))
        };
        let events =
            event(json!({ "content": said }), Value::Null) + &event(json!({}), json!("stop")) + "data: [DONE]\n\n";
        answered("200 OK", "text/event-stream", &events)
    })
    .await;
    let settings = format!(
        "\n[edge_runtime.secrets]\nAI_INFERENCE_API_HOST = \"http://localhost:{port}\"\nAI_INFERENCE_API_KEY = \"sk-mine\"\n"
    );
    let asks = r"
const said = async (what: () => Promise<unknown>) => { try { return await what() } catch (error) { return (error as Error).message } }
const all = async (pieces: AsyncIterable<any>, of: (piece: any) => string) => { const found: string[] = []; for await (const piece of pieces) found.push(of(piece)); return found }
Deno.serve(async () => {
    const [llm, openai] = [new Supabase.ai.Session('mistral'), new EdgeRuntime.ai.Session('gpt')]
    const chat = { messages: [{ role: 'user', content: 'Hi' }] }
    return Response.json([
        (await llm.run('Hello there')).response,
        await all(await llm.run('you', { stream: true }), (piece) => piece.response),
        (await openai.run(chat, { mode: 'openaicompatible' })).choices[0].message.content,
        await all(await openai.run(chat, { mode: 'openaicompatible', stream: true }), (piece) => piece.choices[0].delta.content ?? 'end'),
        await said(() => new Supabase.ai.Session('missing').run('x')),
        await said(() => llm.run('x', { mode: 'telepathy' })),
    ])
})
";
    let project = Functioning::new(way, &settings, &[("asks/index.ts", asks), ("alone/index.ts", "Deno.serve(async () => { Deno.env.delete('AI_INFERENCE_API_HOST'); try { await new Supabase.ai.Session('mistral').run('x'); return new Response('ran') } catch (error) { return new Response((error as Error).message) } })\n")]).await;
    let (status, said) = project.ask("asks").await;
    assert_eq!(status, 200, "{said} {:?}", project.lines("asks"));
    assert_eq!(
        serde_json::from_str::<Value>(&said).unwrap(),
        json!([
            "mistral heard Hello there",
            ["mistral", "heard", "you", ""],
            "Hi with a key",
            ["Hi with a key", "end"],
            "Failed to fetch inference API host. Status 404: Not Found",
            "invalid mode: telepathy",
        ])
    );
    let (_, alone) = project.ask("alone").await;
    assert!(alone.contains("Set the secret AI_INFERENCE_API_HOST"), "{alone}");
    project.end().await;
}

/// `new Supabase.ai.Session('gte-small')` makes the embeddings Supabase's runtime makes. It downloads the model (67 MB, once
/// for the folder `AM_TEST_SUPABASE_AI` names, where the packages of Deno are kept) : run on purpose.
async fn the_embeddings_of_supabase_are_the_same(way: Way) {
    let Some(kept) = std::env::var_os("AM_TEST_SUPABASE_AI").map(PathBuf::from).filter(|_| way != Way::Docker) else {
        return;
    };
    if !way.is_there().await {
        return;
    }
    let embeds = r"
const model = new Supabase.ai.Session('gte-small')
Deno.serve(async (req) => {
    const one = async (text: string, more = {}) => await model.run(text, { mean_pool: true, normalize: true, ...more }) as number[]
    const [hello, world, rows] = await Promise.all([one('Hello world'), one('Hallo, world!'), one('Hello world', { mean_pool: false })])
    const of = (a: number[], b: number[]) => a.reduce((sum, x, at) => sum + x * b[at], 0)
    return Response.json([hello.length, hello.slice(0, 3).map((x) => x.toFixed(4)), of(hello, hello).toFixed(4), of(hello, world) > 0.8, rows.length / 384])
})
";
    let project = Functioning::new(way, "", &[("embeds/index.ts", embeds)]).await;
    let code = code_of(&project.context, "embeds").unwrap();
    {
        // One of the two ways downloads the model, the other one finds it. The folder is copied into the project : Deno
        // follows no link out of what a function may read.
        static ONE_AFTER_THE_OTHER: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let _alone = ONE_AFTER_THE_OTHER.lock().await;
        let packages = project.context.folder.join(".run/functions/deno");
        let copy = |from: &Path, to: &Path| {
            std::fs::create_dir_all(to).unwrap();
            let copied = std::process::Command::new("cp").arg("-R").arg(from.join(".")).arg(to).status();
            assert!(copied.unwrap().success());
        };
        let is_there = kept.join("npm").is_dir();
        if is_there {
            copy(&kept, &packages);
        }
        let functions = &project.context.functions;
        functions.fetch(&project.context, "embeds", &code).await.expect("the model is fetched before a call");
        if !is_there {
            copy(&packages, &kept);
        }
    }
    let (status, said) = project.ask("embeds").await;
    assert_eq!(status, 200, "{said} {:?}", project.lines("embeds"));
    // (The numbers of onnxruntime with the whole model, as Supabase's runtime runs it.)
    assert_eq!(said, r#"[384,["-0.0308","0.0008","0.0357"],"1.0000",true,128]"#);
    project.end().await;
}

/// A private package of a function : its `.npmrc` names the registry of the package, and the secret which opens it.
async fn private_packages_come_from_their_registry(way: Way) {
    if !way.is_there().await {
        return;
    }
    let asked = Arc::new(parking_lot::Mutex::new(Vec::<String>::new()));
    let keeps = Arc::clone(&asked);
    let port = serving(move |head, _| {
        let token =
            head.lines().find_map(|line| line.to_ascii_lowercase().strip_prefix("authorization: ").map(str::to_owned));
        keeps.lock().push(format!("{} {}", head.lines().next().unwrap_or_default(), token.unwrap_or_default()));
        answered("404 Not Found", "application/json", "{}")
    })
    .await;
    let npmrc = format!("@acme:registry=http://127.0.0.1:{port}/\n//127.0.0.1:{port}/:_authToken=${{NPM_TOKEN}}\n");
    let settings =
        format!("\n[edge_runtime.secrets]\nNPM_TOKEN = \"npm_secret\"\nREGISTRY = \"http://127.0.0.1:{port}/\"\n");
    let uses = |name: &str| format!("import x from 'npm:@acme/{name}@1'\nDeno.serve(() => new Response(x))\n");
    let project = Functioning::new(
        way,
        &settings,
        &[
            ("plain/index.ts", uses("plain").as_str()),
            ("plain/.npmrc", npmrc.as_str()),
            ("configured/index.ts", uses("configured").as_str()),
            ("configured/deno.json", "{}"),
            ("configured/.npmrc", npmrc.as_str()),
        ],
    )
    .await;
    for name in ["plain", "configured"] {
        let code = code_of(&project.context, name).unwrap();
        let why =
            project.context.functions.fetch(&project.context, name, &code).await.expect_err("there is no package");
        assert!(why.contains(&format!("@acme/{name}")), "{why}");
        assert_eq!(project.ask(name).await.0, 503);
        let asked = std::mem::take(&mut *asked.lock());
        assert!(asked.len() >= 2, "{asked:?}");
        let expected = format!("GET /@acme%2f{name} HTTP/1.1 bearer npm_secret");
        assert!(asked.iter().all(|line| line.eq_ignore_ascii_case(&expected)), "{asked:?}");
    }
    project.end().await;
}
