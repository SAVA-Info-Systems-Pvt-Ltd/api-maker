//! The gateway of the functions as Supabase's answers (recorded against Supabase CLI 3.6), where functions are found,
//! what they read from their environment, and functions run by Deno : those tests need one (`AM_DENO_PATH`, or the
//! engine's own already downloaded), else they do nothing. They download nothing.

use super::*;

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

#[test]
fn a_function_is_told_where_the_caller_found_it() {
    let told = |headers: &[(&str, &str)]| {
        let headers: std::collections::BTreeMap<&str, String> =
            forwarded(&asked("GET", "/functions/v1/mcp/a", headers)).into_iter().collect();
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
    let all = forwarded(&asked("GET", "/functions/v1/mcp/a", &[]));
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
    let project = Functioning::new(SHARED, &[OWN_FILE]);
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

#[tokio::test]
async fn a_function_runs_with_its_own_variables() {
    if !has_deno().await {
        return;
    }
    let read =
        "Deno.serve(() => new Response(`${Deno.env.get('STRIPE_KEY') ?? 'none'} ${Deno.env.get('FROM_CONFIG')}`))\n";
    let project = Functioning::new(SHARED, &[OWN_FILE, ("pay/index.ts", read), ("hello/index.ts", read)]);
    assert_eq!(project.ask("pay").await, (200, "sk_test_1 its own".to_owned()));
    assert_eq!(project.ask("hello").await, (200, "none shared".to_owned()));
    project.context.functions.stop().await;
}

/// Whether a Deno is there : a test of a whole call is skipped without it.
async fn has_deno() -> bool {
    let there = deno::find(Path::new("/nowhere")).await.is_ok_and(|found| found.program().is_some());
    if !there {
        eprintln!("there is no Deno (AM_DENO_PATH) : the functions are not run");
    }
    there
}

/// A project with functions of the test : `(path below supabase/functions, text)`, and settings of Supabase.
struct Functioning {
    app: tempfile::TempDir,
    context: Context,
}

impl Functioning {
    fn new(settings: &str, files: &[(&str, &str)]) -> Self {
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
        Self { app, context }
    }

    fn write(&self, path: &str, text: &str) {
        // The time of a file is told in milliseconds.
        std::thread::sleep(Duration::from_millis(20));
        write(self.app.path(), path, text);
    }

    /// Asks a function with the key of the project : the status, and the text of the answer.
    async fn ask(&self, path: &str) -> (u16, String) {
        let key = self.context.keys.publishable[0].clone();
        let asked = asked("GET", &format!("/functions/v1/{path}"), &[("host", "api.test:54321"), ("apikey", &key)]);
        let reply = handle(&self.context, &asked, 0).await;
        (reply.status, String::from_utf8_lossy(&reply.body).into_owned())
    }

    fn lines(&self, name: &str) -> Vec<String> {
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

#[tokio::test]
async fn a_function_runs_in_deno() {
    if !has_deno().await {
        return;
    }
    let (app, context) = project();
    let mut call =
        asked("POST", "/functions/v1/hello/a/b?name=Deno", &[("host", "example.test:54321"), ("apikey", "anything")]);
    call.body = Bytes::from_static(b"raw body");
    let reply = handle(&context, &call, 0).await;
    assert_eq!(reply.status, 200, "{}", String::from_utf8_lossy(&reply.body));
    assert_eq!(header(&reply, "x-made-by"), Some("hello"));
    assert_eq!(
        body(&reply),
        json!({ "greeting": "Hello Deno!", "path": "/hello/a/b", "body": "raw body", "secret": "from-env-file", "home": null })
    );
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
}

#[tokio::test]
async fn every_way_to_serve_is_asked() {
    if !has_deno().await {
        return;
    }
    let project = Functioning::new(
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
    );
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
    project.context.functions.stop().await;
}

#[tokio::test]
async fn an_answer_comes_as_it_is_made() {
    if !has_deno().await {
        return;
    }
    let project = Functioning::new(
        "",
        &[(
            "events/index.ts",
            "Deno.serve((req) => {\n  let left = 3\n  const body = new ReadableStream({\n    async pull(to) {\n      if (left-- === 0) return to.close()\n\
             to.enqueue(new TextEncoder().encode(`data: ${left}\\n\\n`))\n      await new Promise((done) => setTimeout(done, 400))\n    },\n\
             cancel: () => console.log('the caller went'),\n  })\n  return new Response(body, { headers: { 'content-type': 'text/event-stream' } })\n})\n",
        )],
    );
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
    project.context.functions.stop().await;
}

#[tokio::test]
async fn a_function_may_be_a_web_socket() {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    if !has_deno().await {
        return;
    }
    let project = Functioning::new(
        "\n[functions.talk]\nverify_jwt = false\n",
        &[(
            "talk/index.ts",
            "Deno.serve((req) => {\n  if (req.headers.get('upgrade') !== 'websocket') return new Response('no socket', { status: 426 })\n\
             const { socket, response } = Deno.upgradeWebSocket(req)\n  const name = new URL(req.url).searchParams.get('name')\n\
             socket.onmessage = (event) => socket.send(`${name} heard ${event.data}`)\n  return response\n})\n",
        )],
    );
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
    project.context.functions.stop().await;
}

#[tokio::test]
async fn a_function_which_is_broken_says_why() {
    if !has_deno().await {
        return;
    }
    let project = Functioning::new(
        "",
        &[
            ("broken/index.ts", "import { x } from './missing.ts'\nDeno.serve(() => new Response(x))\n"),
            (
                "throws/index.ts",
                "Deno.serve((req) => { if (req.url.includes('late')) { Promise.reject(new Error('nobody waits')); return new Response('went on') } throw new Error('boom') })\n",
            ),
            ("silent/index.ts", "console.log('I do nothing')\n"),
        ],
    );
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
    assert_eq!(
        (status, thrown.as_str()),
        (500, r#"{"code":"WORKER_ERROR","message":"Function exited due to an error (please check logs)"}"#)
    );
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
    project.context.functions.stop().await;
}

#[tokio::test]
async fn what_goes_on_after_an_answer_comes_to_its_end() {
    if !has_deno().await {
        return;
    }
    let file = |version: &str| {
        format!(
            "Deno.serve(() => {{\n  EdgeRuntime.waitUntil(new Promise((done) => setTimeout(() => {{ console.log('{version} is done'); done(0) }}, 700)))\n\
             return new Response('{version}')\n}})\naddEventListener('beforeunload', (event) => console.log('{version} ends :', (event as CustomEvent).detail.reason))\n"
        )
    };
    let project = Functioning::new("", &[("tasks/index.ts", &file("one"))]);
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

#[tokio::test]
async fn a_function_sees_its_own_secrets_and_files_alone() {
    if !has_deno().await {
        return;
    }
    let project = Functioning::new(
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
    );
    std::fs::create_dir_all(project.app.path().join("supabase/pages")).unwrap();
    std::fs::write(project.app.path().join("supabase/pages/mail.html"), "<p>").unwrap();
    let (status, seen) = project.ask("look").await;
    assert_eq!(status, 200, "{seen}");
    let seen: Value = serde_json::from_str(&seen).unwrap();
    let mut names: Vec<String> = environment(&project.context).into_iter().map(|(name, _)| name).collect();
    // What the runtime of Supabase says of itself.
    names.extend(["SB_EXECUTION_ID", "SUPABASE_FUNCTION_SLUG"].map(str::to_owned));
    names.sort();
    let proxies = |name: &str| name.to_ascii_lowercase().ends_with("_proxy");
    let visible: Vec<&str> =
        seen["names"].as_array().unwrap().iter().filter_map(Value::as_str).filter(|name| !proxies(name)).collect();
    assert_eq!(visible, names);
    assert!(names.contains(&"MINE".to_owned()));
    assert_eq!((&seen["own"], &seen["page"], &seen["temporary"]), (&json!("a note"), &json!("<p>"), &json!("kept")));
    for refused in ["settings", "hosts", "elsewhere", "program"] {
        assert_eq!(seen[refused], json!("NotCapable"), "{refused}");
    }
    project.context.functions.stop().await;
}

/// An authority of one's own (a mail server, a proxy of a company) : the variables of Deno which name it are read, and
/// the function does not see them.
#[tokio::test]
async fn a_function_trusts_the_authority_the_engine_is_told_of() {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    if !has_deno().await {
        return;
    }
    let Some((file, key)) = std::env::var_os("DENO_CERT").zip(std::env::var_os("AM_TEST_KEY")) else {
        // The authority is made here, and a process of its own is told of it.
        let folder = tempfile::tempdir().unwrap();
        let made = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()]).expect("a certificate");
        let (file, key) = (folder.path().join("authority.pem"), folder.path().join("key.der"));
        std::fs::write(&file, made.cert.pem()).unwrap();
        std::fs::write(&key, made.signing_key.serialize_der()).unwrap();
        let test = "supabase::functions::tests::a_function_trusts_the_authority_the_engine_is_told_of";
        let told = [("DENO_CERT", file.as_os_str()), ("AM_TEST_KEY", key.as_os_str())];
        assert!(crate::testing::ran_alone_with(test, &told));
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
    let code = format!(
        "Deno.serve(async () => Response.json([await (await fetch('https://localhost:{port}/')).text(), Deno.env.get('DENO_CERT') ?? null]))\n"
    );
    let project = Functioning::new("", &[("trusts/index.ts", &code)]);
    let (status, said) = project.ask("trusts").await;
    assert_eq!((status, said.as_str()), (200, "[\"fine\",null]"), "{:?}", project.lines("trusts"));
    project.context.functions.stop().await;
}

#[tokio::test]
async fn a_loop_without_an_end_is_ended() {
    if !has_deno().await {
        return;
    }
    let project = Functioning::new(
        "\n[edge_runtime]\ntimeout = \"1s\"\n",
        &[(
            "loops/index.ts",
            "Deno.serve(async (req) => { if (req.url.includes('spin')) while (true) {} ; if (req.url.includes('slow')) await new Promise((done) => setTimeout(done, 2500)); return new Response('ok') })\n",
        )],
    );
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
    project.context.functions.stop().await;
}

#[tokio::test]
async fn the_settings_of_a_function_are_the_ones_of_supabase() {
    if !has_deno().await {
        return;
    }
    let says = |from: &str| format!("export const who = '{from}'\n");
    let entry = "import { who } from 'who'\nDeno.serve(() => new Response(who))\n";
    let project = Functioning::new(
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
    );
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
    project.context.functions.stop().await;
}

#[tokio::test]
async fn calls_at_once_start_a_function_once() {
    if !has_deno().await {
        return;
    }
    let project =
        Functioning::new("", &[("once/index.ts", "console.log('started')\nDeno.serve(() => new Response('ok'))\n")]);
    let asked = futures_util::future::join_all((0..20).map(|_| project.ask("once"))).await;
    assert!(asked.iter().all(|answer| *answer == (200, "ok".to_owned())), "{asked:?}");
    assert_eq!(project.lines("once"), ["started"]);
    project.context.functions.stop().await;
}

#[tokio::test]
async fn a_function_ends_when_the_engine_goes() {
    if !has_deno().await {
        return;
    }
    let project = Functioning::new("", &[("stays/index.ts", "Deno.serve(() => new Response('ok'))\n")]);
    assert_eq!(project.ask("stays").await.0, 200);
    let code = code_of(&project.context, "stays").unwrap();
    let at = project.context.functions.place(&project.context, "stays", &code).await.unwrap();
    assert!(tokio::net::TcpStream::connect(("127.0.0.1", at.port)).await.is_ok());
    // A stranger on this machine is told nothing.
    let stranger = crate::fetch::Asked {
        method: "GET".to_owned(),
        url: format!("http://127.0.0.1:{}/stays", at.port),
        headers: Vec::new(),
        body: Vec::new(),
    };
    let answer = crate::fetch::once(stranger, Duration::from_secs(5), 1000).await.unwrap();
    assert_eq!((answer.status, answer.body.as_slice()), (403, br#"{"message":"Not the engine"}"#.as_slice()));
    drop(project);
    let mut gone = false;
    for _ in 0..100 {
        if tokio::net::TcpStream::connect(("127.0.0.1", at.port)).await.is_err() {
            gone = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(gone, "the function did not end");
}
