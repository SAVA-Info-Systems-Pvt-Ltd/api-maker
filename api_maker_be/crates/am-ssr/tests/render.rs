//! Pages compiled as a save compiles them (`am_tsc::ssr`), rendered by the engines of the pool, with a server which
//! answers their calls.

#![expect(clippy::expect_used, reason = "a test states what it expects")]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use am_ssr::{Failure, Host, Limits, Module, NoConsole, Pool, Rendered, Settings, Site, Source};
use futures_util::future::BoxFuture;
use serde_json::{Value, json};

/// A website of these files : what is code compiled, what is JSON a module of JSON.
fn site_of(name: &str, version: u64, files: &[(&str, &str)], limits: Limits) -> Arc<Site> {
    let modules = files
        .iter()
        .map(|(path, source)| {
            if path.ends_with(".json") {
                return Module { path: (*path).to_owned(), source: Source::Json((*source).to_owned()), map: None };
            }
            let compiled = am_tsc::ssr::compile(path, source).unwrap_or_else(|error| panic!("{path} : {error}"));
            Module { path: (*path).to_owned(), source: Source::Code(compiled.code), map: Some(compiled.map) }
        })
        .collect();
    let boot = json!({
        "site": { "name": name, "title": "Demo", "titleTemplate": "%s · Demo", "loginPath": "/login" },
        "assets": { "/app.css": "abc123" },
    });
    Arc::new(Site::new(
        format!("id-{name}"),
        version,
        name.to_owned(),
        modules,
        boot.to_string(),
        limits,
        Arc::new(NoConsole),
    ))
}

fn site(files: &[(&str, &str)]) -> Arc<Site> {
    site_of("demo", 1, files, Limits::default())
}

/// The request of a render, as the server writes it, with `changes` over the defaults.
fn request(changes: Value) -> String {
    let mut request = json!({
        "kind": "page", "file": "pages/index.tsx", "layouts": [], "middlewares": [], "checks": [],
        "errorPage": null, "errorLayouts": [], "notFoundPage": null, "notFoundLayouts": [],
        "params": {}, "method": "GET", "path": "/", "url": "/", "query": {}, "headers": {}, "cookies": {},
        "body": null, "files": [], "ip": "127.0.0.1", "user": null, "base": "/ssr/demo", "origin": "http://localhost",
        "locale": "en", "csrf": "tok", "dev": true, "flash": [],
    });
    if let (Value::Object(request), Value::Object(changes)) = (&mut request, changes) {
        request.extend(changes);
    }
    request.to_string()
}

/// A server which answers `db.query` with rows, `slow` after a while, `deny` with a refusal, and counts the calls.
#[derive(Default)]
struct Server {
    calls: AtomicUsize,
}

impl Host for Server {
    fn call(&self, operation: String, args: String) -> BoxFuture<'static, Result<String, String>> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        Box::pin(async move {
            let args: Value = serde_json::from_str(&args).unwrap_or(Value::Null);
            match operation.as_str() {
                "db.query" => {
                    let limit = args[0]["limit"].as_u64().unwrap_or(2);
                    let rows: Vec<Value> = (1..=limit)
                        .map(|id| json!({ "id": id, "name": format!("Item <{id}>"), "price": id * 10 }))
                        .collect();
                    Ok(Value::Array(rows).to_string())
                }
                "db.getById" => Ok(json!({ "id": args[0]["id"], "who": args[0]["who"] }).to_string()),
                "slow" | "sys.slow" => {
                    tokio::time::sleep(Duration::from_millis(args[0].as_u64().unwrap_or(20))).await;
                    Ok(args[1].to_string())
                }
                "sys.never" => {
                    std::future::pending::<()>().await;
                    Ok(String::new())
                }
                "db.deny" | "db.count" => Err(json!({ "status": 403, "message": "Not for you." }).to_string()),
                "auth.login" => {
                    Ok(json!({ "id": "u1", "name": args[0]["username"], "groups": ["customer"] }).to_string())
                }
                "nothing" | "sys.nothing" => Ok(String::new()),
                other => Err(json!({ "status": 500, "message": format!("unknown call {other}") }).to_string()),
            }
        })
    }
}

fn pool() -> Pool {
    Pool::new(Settings { threads: 2, spread: 1, engines: 8, idle: Duration::from_secs(60) })
}

async fn render(pool: &Pool, site: &Arc<Site>, changes: Value) -> Rendered {
    pool.render(Arc::clone(site), request(changes), Arc::new(Server::default())).await.expect("a render")
}

const LAYOUT: &str = r#"
export async function loader(ctx) { return { nav: ['Home', 'Shop'] }; }
export default function Layout({ children, data }: any) {
    return <html lang="en"><head><meta charset="utf-8" /></head><body><nav>{data?.nav?.join(' | ')}</nav><main>{children}</main></body></html>;
}
"#;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_page_renders_in_its_layout_with_what_its_loader_reads() {
    let site = site(&[
        ("pages/_layout.tsx", LAYOUT),
        (
            "pages/index.tsx",
            r#"
import { formatCurrency } from 'am-ssr';
export const config = { title: 'Products', description: 'All the <best> things' };
export async function loader(ctx: any) {
    return { items: await ctx.db.query({ table: 'products', limit: 3 }) };
}
export default function Page({ data }: any) {
    return <ul class="items">{data.items.map((item: any) => <li><a href={'/products/' + item.id}>{item.name}</a> {formatCurrency(item.price, 'USD')}</li>)}</ul>;
}
"#,
        ),
    ]);
    let pool = pool();
    let rendered = render(&pool, &site, json!({ "layouts": ["pages/_layout.tsx"] })).await;
    assert_eq!(rendered.meta.status, 200);
    assert_eq!(rendered.meta.kind, "html");
    assert_eq!(
        rendered.body,
        "<html lang=\"en\"><head><meta charset=\"utf-8\"></head><body><nav>Home | Shop</nav><main><ul class=\"items\"><li><a href=\"\0B/products/1\">Item &lt;1&gt;</a> $10.00</li><li><a href=\"\0B/products/2\">Item &lt;2&gt;</a> $20.00</li><li><a href=\"\0B/products/3\">Item &lt;3&gt;</a> $30.00</li></ul></main></body></html>"
    );
    assert_eq!(
        rendered.meta.head,
        "<title>Products · Demo</title><meta name=\"description\" content=\"All the &lt;best&gt; things\"><meta property=\"og:title\" content=\"Products\"><meta property=\"og:description\" content=\"All the &lt;best&gt; things\">"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn async_components_are_waited_for() {
    let site = site(&[(
        "pages/index.tsx",
        r#"
async function Price({ id }: { id: number }) {
    const value = await (globalThis as any).slowValue(id);
    return <b>{value}</b>;
}
(globalThis as any).slowValue = async (id: number) => id * 2;
export default function Page() {
    return <div>{[1, 2, 3].map((id) => <Price id={id} />)}<i>end</i></div>;
}
"#,
    )]);
    let rendered = render(&pool(), &site, json!({})).await;
    assert_eq!(rendered.body, "<div><b>2</b><b>4</b><b>6</b><i>end</i></div>");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn endpoints_answer_data_for_their_methods() {
    let site = site(&[(
        "pages/api/items.ts",
        r#"
import { json } from 'am-ssr';
export async function GET(ctx: any) { return { items: await ctx.db.query({ limit: 1 }), q: ctx.query.q }; }
export async function POST(ctx: any) { return json({ saved: ctx.body }, { status: 201 }); }
export function DELETE() { return 'gone'; }
"#,
    )]);
    let pool = pool();
    let endpoint = |method: &str| json!({ "kind": "endpoint", "file": "pages/api/items.ts", "method": method, "query": { "q": "x" }, "body": { "a": 1 } });
    let got = render(&pool, &site, endpoint("GET")).await;
    assert_eq!((got.meta.status, got.meta.kind.as_str()), (200, "json"));
    assert_eq!(
        serde_json::from_str::<Value>(&got.body).expect("JSON"),
        json!({ "items": [{ "id": 1, "name": "Item <1>", "price": 10 }], "q": "x" })
    );
    let posted = render(&pool, &site, endpoint("POST")).await;
    assert_eq!((posted.meta.status, posted.body.as_str()), (201, r#"{"saved":{"a":1}}"#));
    let deleted = render(&pool, &site, endpoint("DELETE")).await;
    assert_eq!((deleted.meta.status, deleted.meta.kind.as_str(), deleted.body.as_str()), (200, "text", "gone"));
    let refused = render(&pool, &site, endpoint("PUT")).await;
    assert_eq!(refused.meta.status, 405);
    assert!(
        refused.meta.headers.iter().any(|(name, value)| name == "allow" && value == "GET, POST, DELETE"),
        "{:?}",
        refused.meta.headers
    );
    assert!(refused.body.contains("answers GET, POST, DELETE, not PUT"), "{}", refused.body);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_action_takes_the_form_and_redirects() {
    let site = site(&[(
        "pages/login.tsx",
        r#"
export async function action(ctx: any) {
    if (!ctx.form.username) return { error: 'A name, please.' };
    await ctx.auth.login({ provider: 'customers', username: ctx.form.username, password: ctx.form.password });
    ctx.flash('success', 'Welcome back');
    ctx.redirect('/account');
}
export default function Login({ actionData }: any) {
    return <form method="post">{actionData?.error && <p class="error">{actionData.error}</p>}<input name="username" /></form>;
}
"#,
    )]);
    let pool = pool();
    let form = |body: Value| json!({ "file": "pages/login.tsx", "method": "POST", "path": "/login", "url": "/login", "body": body });
    let again = render(&pool, &site, form(json!({ "username": "" }))).await;
    assert_eq!(again.meta.status, 200);
    assert_eq!(
        again.body,
        "<form method=\"post\"><input type=\"hidden\" name=\"_csrf\" value=\"\0C\"><p class=\"error\">A name, please.</p><input name=\"username\"></form>"
    );
    let signed_in = render(&pool, &site, form(json!({ "username": "ann", "password": "x" }))).await;
    assert_eq!((signed_in.meta.status, signed_in.meta.kind.as_str()), (302, "redirect"));
    assert_eq!(signed_in.meta.location.as_deref(), Some("/account"));
    assert_eq!(signed_in.meta.flash, vec![json!({ "type": "success", "text": "Welcome back" })]);
    let got = render(&pool, &site, json!({ "file": "pages/login.tsx", "method": "PUT" })).await;
    assert_eq!(got.meta.status, 200, "an action answers every method but GET : {}", got.body);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_page_without_an_action_takes_no_form() {
    let site = site(&[("pages/index.tsx", "export default () => <p>read only</p>;")]);
    let got = render(&pool(), &site, json!({ "method": "POST" })).await;
    assert_eq!(got.meta.status, 405);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_page_renders_the_page_of_its_error() {
    let site = site(&[
        ("pages/_layout.tsx", LAYOUT),
        (
            "pages/index.tsx",
            "export async function loader() {\n    const items: any = null;\n    return items.length;\n}\nexport default () => <p>never</p>;\n",
        ),
        (
            "pages/_error.tsx",
            "export default function Failed({ error }: any) { return <section><h1>{error.status}</h1><p>{error.message}</p>{error.stack && <pre>{error.stack}</pre>}</section>; }",
        ),
    ]);
    let pool = pool();
    let failing = |dev: bool| json!({ "layouts": ["pages/_layout.tsx"], "errorPage": "pages/_error.tsx", "errorLayouts": ["pages/_layout.tsx"], "dev": dev });
    let shown = render(&pool, &site, failing(true)).await;
    assert_eq!(shown.meta.status, 500);
    assert!(shown.body.starts_with("<html lang=\"en\">"), "rendered in its layouts : {}", shown.body);
    assert!(shown.body.contains("<h1>500</h1>"), "{}", shown.body);
    assert!(shown.body.contains("cannot read property &#39;length&#39; of null"), "{}", shown.body);
    // The stack is written as the lines of the TSX : the error is on line 3 of the file.
    assert!(shown.body.contains("pages/index.tsx:3:"), "{}", shown.body);
    let error = shown.meta.error.expect("the error, for the logs");
    assert!(error.stack.contains("pages/index.tsx:3:"), "{}", error.stack);
    assert!(shown.meta.head.contains("<title>500 · Server error · Demo</title>"), "{}", shown.meta.head);
    let hidden = render(&pool, &site, failing(false)).await;
    assert!(hidden.body.contains("Something went wrong"), "{}", hidden.body);
    assert!(!hidden.body.contains("length"), "what failed is not shown to visitors : {}", hidden.body);
    assert!(!hidden.body.contains("<pre>"), "{}", hidden.body);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_path_nothing_answers_renders_the_404_page() {
    let site = site(&[
        ("pages/_layout.tsx", LAYOUT),
        (
            "pages/_404.tsx",
            "export const config = { title: 'Lost' };\nexport default ({ error }: any) => <h1>Nothing at {error.status}</h1>;",
        ),
    ]);
    let got = render(&pool(), &site, json!({ "kind": "notFound", "file": null, "notFoundPage": "pages/_404.tsx", "notFoundLayouts": ["pages/_layout.tsx"] })).await;
    assert_eq!(got.meta.status, 404);
    assert!(got.body.contains("<main><h1>Nothing at 404</h1></main>"), "{}", got.body);
    assert!(got.meta.head.contains("<title>Lost · Demo</title>"), "{}", got.meta.head);
    let bare = render(
        &pool(),
        &site_of("bare", 1, &[("pages/index.tsx", "export default () => null;")], Limits::default()),
        json!({ "kind": "notFound" }),
    )
    .await;
    assert_eq!(bare.meta.status, 404);
    assert!(bare.body.contains("<h1>404</h1>"), "the page of last resort : {}", bare.body);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refusal_of_the_server_is_an_error_with_its_status() {
    let site = site(&[
        (
            "pages/index.tsx",
            "export async function loader(ctx: any) { return ctx.db.count({}); }\nexport default () => <p>x</p>;",
        ),
        (
            "pages/caught.tsx",
            "export async function loader(ctx: any) { try { await ctx.db.count({}); } catch (error: any) { return error.status + ' ' + error.message; } }\nexport default ({ data }: any) => <p>{data}</p>;",
        ),
    ]);
    let pool = pool();
    let refused = render(&pool, &site, json!({})).await;
    assert_eq!(refused.meta.status, 403);
    let caught = render(&pool, &site, json!({ "file": "pages/caught.tsx" })).await;
    assert_eq!(caught.body, "<p>403 Not for you.</p>");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_anonymous_visitor_of_a_page_for_users_goes_to_sign_in() {
    let site = site(&[("pages/index.tsx", "export default (p: any) => { p.ctx.unauthorized(); };")]);
    let got = render(&pool(), &site, json!({ "url": "/orders?page=2", "path": "/orders" })).await;
    assert_eq!(got.meta.status, 302);
    assert_eq!(got.meta.location.as_deref(), Some("/login?next=%2Forders%3Fpage%3D2"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn middlewares_run_first_and_can_answer() {
    let site = site(&[
        (
            "pages/_middleware.ts",
            "export default function (ctx: any) { ctx.setHeader('x-seen', 'yes'); if (ctx.query.stop) ctx.redirect('/elsewhere', 307); }",
        ),
        ("pages/index.tsx", "export default () => <p>page</p>;"),
    ]);
    let pool = pool();
    let through = render(&pool, &site, json!({ "middlewares": ["pages/_middleware.ts"] })).await;
    assert_eq!(through.body, "<p>page</p>");
    assert!(through.meta.headers.contains(&("x-seen".to_owned(), "yes".to_owned())));
    let stopped =
        render(&pool, &site, json!({ "middlewares": ["pages/_middleware.ts"], "query": { "stop": "1" } })).await;
    assert_eq!((stopped.meta.status, stopped.meta.location.as_deref()), (307, Some("/elsewhere")));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn modules_import_each_other_json_and_the_runtime() {
    let site = site(&[
        (
            "components/Card.tsx",
            "export function Card({ title, children }: any) { return <article><h2>{title}</h2>{children}</article>; }",
        ),
        ("lib/format.ts", "export const shout = (text: string) => text.toUpperCase() + '!';"),
        ("data/plans.json", r#"{ "plans": ["free", "pro"] }"#),
        (
            "pages/index.tsx",
            r#"
import { Card } from '../components/Card';
import { shout } from '@/lib/format';
import data from '../data/plans.json';
import { asset, url, slugify, paginate, formatDate } from 'am-ssr';
export default function Page() {
    const pages = paginate({ page: 3, perPage: 10, total: 95 });
    return <Card title={shout('plans')}>
        <link rel="stylesheet" href={asset('/app.css')} />
        <a href={url('/x')}>{slugify('Hello, Wörld !')}</a>
        <span>{(data as any).plans.join(',')}</span>
        <span>{pages.items.join(' ')}|{pages.skip}</span>
        <time>{formatDate('2026-10-14T09:05:00Z', 'ddd, D MMM YYYY [at] HH:mm')}</time>
    </Card>;
}
"#,
        ),
    ]);
    let got = render(&pool(), &site, json!({})).await;
    assert_eq!(
        got.body,
        "<article><h2>PLANS!</h2><link rel=\"stylesheet\" href=\"\0B/app.css?v=abc123\"><a href=\"\0B/x\">hello-world</a><span>free,pro</span><span>1 2 3 4 … 10|20</span><time>Wed, 14 Oct 2026 at 09:05</time></article>"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_missing_module_is_told_by_its_name() {
    let site = site(&[("pages/index.tsx", "import { X } from './nowhere';\nexport default () => <X />;")]);
    let got = render(&pool(), &site, json!({})).await;
    assert_eq!(got.meta.status, 500);
    let error = got.meta.error.expect("an error");
    assert!(error.message.contains("Cannot find module './nowhere' from 'pages/index.tsx'"), "{}", error.message);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_objects_of_javascript_are_shared_by_no_page() {
    let site = site(&[(
        "pages/index.tsx",
        r#"
class AppError extends Error { constructor(message: string) { super(message); this.name = 'AppError'; } }
export async function loader() {
    const tried: string[] = [];
    try { (Object.prototype as any).polluted = 1; } catch { tried.push('Object.prototype frozen'); }
    try { (Array.prototype as any).push = () => 0; } catch { tried.push('Array.prototype frozen'); }
    const own: any = {}; own.toString = () => 'mine';
    const error = new AppError('x');
    tried.push(String(own), error.name, String(({} as any).polluted));
    return tried;
}
export default ({ data }: any) => <p>{data.join(' | ')}</p>;
"#,
    )]);
    let got = render(&pool(), &site, json!({})).await;
    assert_eq!(got.body, "<p>Object.prototype frozen | Array.prototype frozen | mine | AppError | undefined</p>");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn code_which_never_ends_is_stopped_and_its_engine_made_anew() {
    let limits = Limits { cpu: Duration::from_millis(150), ..Limits::default() };
    let site = site_of(
        "loop",
        1,
        &[(
            "pages/index.tsx",
            "let runs = 0;\nexport default (p: any) => { runs++; if (p.ctx.query.spin) { while (true) {} } return <p>{runs}</p>; };",
        )],
        limits,
    );
    let pool = Pool::new(Settings { threads: 1, spread: 1, engines: 8, idle: Duration::from_secs(60) });
    assert_eq!(render(&pool, &site, json!({})).await.body, "<p>1</p>");
    assert_eq!(render(&pool, &site, json!({})).await.body, "<p>2</p>", "the engine is kept between renders");
    let spun =
        pool.render(Arc::clone(&site), request(json!({ "query": { "spin": "1" } })), Arc::new(Server::default())).await;
    assert_eq!(spun, Err(Failure::TooLong(Duration::from_millis(150))));
    assert_eq!(render(&pool, &site, json!({})).await.body, "<p>1</p>", "the engine which was stopped is made anew");
    assert_eq!(pool.stats().failures, 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_page_which_takes_all_the_memory_fails_alone() {
    let limits = Limits { memory: 16 << 20, ..Limits::default() };
    let site = site_of(
        "memory",
        1,
        &[(
            "pages/index.tsx",
            "export default (p: any) => { if (p.ctx.query.grow) { const all: string[] = []; while (true) all.push('x'.repeat(1 << 16) + all.length); } return <p>fine</p>; };",
        )],
        limits,
    );
    let pool = pool();
    let grown =
        pool.render(Arc::clone(&site), request(json!({ "query": { "grow": "1" } })), Arc::new(Server::default())).await;
    assert!(
        matches!(grown, Err(Failure::OutOfMemory) | Ok(Rendered { meta: am_ssr::Meta { status: 500, .. }, .. })),
        "{grown:?}"
    );
    assert_eq!(render(&pool, &site, json!({})).await.body, "<p>fine</p>");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_render_waits_for_the_server_no_longer_than_it_may() {
    let limits = Limits { wall: Duration::from_millis(200), ..Limits::default() };
    let site = site_of(
        "wait",
        1,
        &[(
            "pages/index.tsx",
            "export async function loader(ctx: any) { await ctx.sys.never(); }\nexport default () => <p>x</p>;",
        )],
        limits,
    );
    let got = pool().render(Arc::clone(&site), request(json!({})), Arc::new(Server::default())).await;
    assert_eq!(got, Err(Failure::TimedOut(Duration::from_millis(200))));
}

/// What a render asked its server with goes with the render, whatever its code keeps, or with the last call it did not wait for.
/// (The server ends then what the calls of the page left open.)
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_render_which_is_over_holds_nothing_of_its_server() {
    let site = site(&[
        (
            "pages/keeps.tsx",
            r#"
export async function loader(ctx: any) {
    ((globalThis as any).kept ??= []).push(ctx);
    return { items: await ctx.db.query({}) };
}
export default ({ data }: any) => <p>{data.items.length}</p>;
"#,
        ),
        (
            "pages/fails.tsx",
            r#"
export async function loader(ctx: any) {
    (globalThis as any).failed = ctx;
    await ctx.db.query({});
    throw new Error('no');
}
export default () => <p>never</p>;
"#,
        ),
        (
            "pages/leaves.tsx",
            r#"
export async function loader(ctx: any) {
    (globalThis as any).left = ctx.sys.slow(400, 'late');
    return { items: await ctx.db.query({}) };
}
export default ({ data }: any) => <p>{data.items.length}</p>;
"#,
        ),
    ]);
    let pool = pool();
    for (file, status, waits) in
        [("pages/keeps.tsx", 200, false), ("pages/fails.tsx", 500, false), ("pages/leaves.tsx", 200, true)]
    {
        for round in 0..2 {
            let server = Arc::new(Server::default());
            let held = Arc::downgrade(&server);
            let rendered =
                pool.render(Arc::clone(&site), request(json!({ "file": file })), server).await.expect("a render");
            assert_eq!(rendered.meta.status, status, "{file}, round {round} : {}", rendered.body);
            assert_eq!(held.strong_count() > 0, waits, "{file}, round {round} : right after it");
            let gone = async {
                while held.strong_count() > 0 {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            };
            let gone = tokio::time::timeout(Duration::from_secs(10), gone).await;
            assert!(gone.is_ok(), "{file}, round {round} : it is held");
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_render_makes_so_many_calls_at_most() {
    let limits = Limits { calls: 5, ..Limits::default() };
    let site = site_of(
        "calls",
        1,
        &[(
            "pages/index.tsx",
            "export async function loader(ctx: any) { for (let i = 0; i < 10; i++) await ctx.sys.nothing(); }\nexport default () => <p>x</p>;",
        )],
        limits,
    );
    let got = render(&pool(), &site, json!({})).await;
    assert_eq!(got.meta.status, 429, "{}", got.body);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn renders_of_one_engine_take_turns_and_keep_to_their_own_requests() {
    let site = site(&[(
        "pages/index.tsx",
        r#"
export async function loader(ctx: any) {
    const first = await ctx.sys.slow(Number(ctx.query.wait), ctx.query.who);
    const row = await ctx.db.getById({ id: 1, who: ctx.query.who });
    return { first, second: row.who, user: ctx.user?.name };
}
export default ({ data, ctx }: any) => <p>{ctx.query.who}:{data.first}:{data.second}:{data.user}</p>;
"#,
    )]);
    let pool = Arc::new(Pool::new(Settings { threads: 2, spread: 1, engines: 8, idle: Duration::from_secs(60) }));
    let mut running = Vec::new();
    for index in 0..40_u64 {
        let (pool, site) = (Arc::clone(&pool), Arc::clone(&site));
        running.push(tokio::spawn(async move {
            let who = format!("v{index}");
            let changes = json!({ "query": { "who": who, "wait": (40 - index) % 7 * 5 }, "user": { "name": who } });
            let got = pool.render(site, request(changes), Arc::new(Server::default())).await.expect("a render");
            (who, got.body)
        }));
    }
    for task in running {
        let (who, body) = task.await.expect("a task");
        assert_eq!(body, format!("<p>{who}:{who}:{who}:{who}</p>"));
    }
    assert!(pool.stats().engines >= 1);
    assert_eq!(pool.stats().running, 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_new_version_of_a_website_gets_a_new_engine() {
    let pool = pool();
    let first = site_of("versions", 1, &[("pages/index.tsx", "export default () => <p>one</p>;")], Limits::default());
    assert_eq!(render(&pool, &first, json!({})).await.body, "<p>one</p>");
    let second = site_of("versions", 2, &[("pages/index.tsx", "export default () => <p>two</p>;")], Limits::default());
    assert_eq!(render(&pool, &second, json!({})).await.body, "<p>two</p>");
}

#[test]
fn the_runtime_parameter_is_the_one_of_the_compiler() {
    assert_eq!(am_ssr::RUNTIME_PARAMETER, am_tsc::ssr::RUNTIME);
}

#[test]
fn the_escapes_of_the_engine_are_the_ones_of_the_compiler() {
    for text in ["plain", "<a href=\"x\">Tom & 'Jerry'</a>", "\0B", "é ✓ 名前 <>&\"'", ""] {
        assert_eq!(am_ssr::html::escape(text), am_tsc::ssr::html::escape(text), "{text:?}");
    }
}
