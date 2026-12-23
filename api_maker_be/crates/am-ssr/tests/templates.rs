//! Every website of the templates : its code compiles as a save compiles it, its routes have no problem, its list of
//! libraries reads, and each of its pages and endpoints renders without failing, with a server which has no data.
//! `AM_SSR_TEMPLATE=shop` keeps the test to one template ; `AM_SSR_SHOW=/products` prints what that path renders.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use am_ssr::libraries::List;
use am_ssr::routes::{Kind, Routes};
use am_ssr::{Host, Limits, Module, NoConsole, Pool, Settings, Site, Source, templates};
use futures_util::future::BoxFuture;
use serde_json::{Value, json};

/// A server without data : lists are empty, a record is not found, a sign-in is refused.
struct Empty;

impl Host for Empty {
    fn call(&self, operation: String, _args: String) -> BoxFuture<'static, Result<String, String>> {
        Box::pin(async move {
            let method = operation.rsplit('.').next().unwrap_or_default();
            match operation.as_str() {
                _ if operation.starts_with("db.") || operation.starts_with("api.db.") => match method {
                    "getAll" | "query" | "distinct" | "distinctQuery" | "aggregate" | "getAllGen" | "queryGen"
                    | "aggregateGen" => Ok("[]".to_owned()),
                    "count" | "countGen" => Ok("0".to_owned()),
                    "getById" | "getByIdGen" => {
                        Err(json!({ "status": 404, "message": "No record has this id." }).to_string())
                    }
                    _ => Ok("{}".to_owned()),
                },
                "cache.get" | "cache.find" | "cache.set" | "cache.keep" | "cache.remove" | "pages.revalidate"
                | "auth.logout" => Ok(String::new()),
                "auth.login" | "auth.setToken" => {
                    Err(json!({ "status": 401, "message": "Wrong name or password." }).to_string())
                }
                "api.custom" => Ok("{}".to_owned()),
                other => {
                    Err(json!({ "status": 403, "message": format!("{other} is not reached in this test.") })
                        .to_string())
                }
            }
        })
    }
}

/// What a file of code says of itself, from its compilation.
struct Code {
    exports: Vec<String>,
    config: Option<Value>,
    default: Option<Value>,
}

/// The engines' view of a website : its modules, and what each file of code says.
fn site_of(id: &str, files: &[(String, Vec<u8>)]) -> (Arc<Site>, HashMap<String, Code>, Routes) {
    let mut modules = Vec::new();
    let mut code = HashMap::new();
    let mut paths = Vec::new();
    let mut assets = serde_json::Map::new();
    for (path, bytes) in files {
        paths.push(path.as_str());
        if let Some(url) = path.strip_prefix(am_ssr::routes::PUBLIC) {
            assets.insert(format!("/{url}"), Value::String("0123abcd".to_owned()));
            continue;
        }
        let text = String::from_utf8(bytes.clone()).unwrap_or_else(|_| panic!("{id} : {path} is no text"));
        if path == "libraries.json" {
            List::parse(&text).unwrap_or_else(|error| panic!("{id} : {error}"));
            continue;
        }
        if path.ends_with(".json") {
            serde_json::from_str::<Value>(&text).unwrap_or_else(|error| panic!("{id} : {path} : {error}"));
            modules.push(Module { path: path.clone(), source: Source::Json(text), map: None });
            continue;
        }
        if !am_tsc::ssr::is_code(path) {
            continue;
        }
        let compiled = am_tsc::ssr::compile(path, &text).unwrap_or_else(|error| panic!("{id} : {error}"));
        code.insert(
            path.clone(),
            Code {
                exports: compiled.facts.exports.clone(),
                config: compiled.facts.config.clone(),
                default: compiled.facts.default.clone(),
            },
        );
        if path == "site.config.ts" {
            assert!(
                matches!(compiled.facts.default, Some(Value::Object(_))),
                "{id} : site.config.ts gives its settings as values"
            );
            assert!(
                compiled.facts.default_dynamic.is_empty(),
                "{id} : site.config.ts holds code : {:?}",
                compiled.facts.default_dynamic
            );
        }
        modules.push(Module { path: path.clone(), source: Source::Code(compiled.code), map: Some(compiled.map) });
    }
    let routes = Routes::of(paths.iter().copied());
    assert!(routes.problems().is_empty(), "{id} : {:?}", routes.problems());
    let boot = json!({ "site": { "name": "demo", "title": "Demo", "titleTemplate": "%s · Demo", "loginPath": "/login" }, "assets": assets });
    let site = Arc::new(Site::new(
        format!("t-{id}"),
        1,
        "demo".to_owned(),
        modules,
        boot.to_string(),
        Limits::default(),
        Arc::new(NoConsole),
    ));
    (site, code, routes)
}

/// The request of a render of a path, as the server writes it.
fn request_of(routes: &Routes, method: &str, path: &str, user: Option<&Value>, body: Option<&Value>) -> Value {
    let (kind, file, layouts, middlewares, error_page, params) = match routes.find(path) {
        Some(matched) => {
            let params: serde_json::Map<String, Value> = matched
                .params
                .iter()
                .map(|(name, value)| (name.clone(), serde_json::to_value(value).unwrap_or(Value::Null)))
                .collect();
            let kind = if matched.route.kind == Kind::Page { "page" } else { "endpoint" };
            (
                kind,
                Some(matched.route.file.clone()),
                matched.layouts.clone(),
                matched.middlewares.clone(),
                matched.error_page,
                params,
            )
        }
        None => ("notFound", None, Vec::new(), Vec::new(), routes.root_error_page(), serde_json::Map::new()),
    };
    let not_found = routes.not_found(path);
    let error_layouts = error_page
        .as_deref()
        .and_then(|page| page.strip_prefix(am_ssr::routes::PAGES))
        .map(|inside| routes.layouts_of(inside.rsplit_once('/').map_or("", |(folder, _)| folder)))
        .unwrap_or_default();
    json!({
        "kind": kind, "file": file, "layouts": layouts,
        "middlewares": if kind == "notFound" { not_found.as_ref().map(|found| found.middlewares.clone()).unwrap_or_default() } else { middlewares },
        "checks": [], "errorPage": error_page, "errorLayouts": error_layouts,
        "notFoundPage": not_found.as_ref().map(|found| found.page.clone()),
        "notFoundLayouts": not_found.as_ref().map(|found| found.layouts.clone()).unwrap_or_default(),
        "params": params, "method": method, "path": path, "url": path, "query": {}, "headers": { "accept": "text/html" },
        "cookies": {}, "body": body, "files": [], "ip": "127.0.0.1", "user": user, "base": "/ssr/demo",
        "origin": "http://localhost", "locale": "en", "csrf": "token", "dev": true, "flash": [],
    })
}

/// The path of a route, a value in each part which takes one.
fn sample_path(route_path: &str) -> String {
    let parts: Vec<String> = route_path
        .split('/')
        .filter(|part| !part.is_empty())
        .map(|part| if part.starts_with('[') { "sample".to_owned() } else { part.to_owned() })
        .collect();
    format!("/{}", parts.join("/"))
}

/// Whether a route asks for a signed-in visitor, as the server decides it : what its layouts say, and what the page
/// says (else `defaultAccess` of the website).
fn asks_for_a_user(code: &HashMap<String, Code>, layouts: &[String], page: &str, default_access: &Value) -> bool {
    let access_of = |file: &String| {
        code.get(file).and_then(|code| code.config.as_ref()).and_then(|config| config.get("access")).cloned()
    };
    let page_access = access_of(&page.to_owned()).unwrap_or_else(|| default_access.clone());
    layouts.iter().filter_map(access_of).chain([page_access]).any(|access| access != "public")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_page_of_every_template_renders() {
    let only = std::env::var("AM_SSR_TEMPLATE").ok();
    let show = std::env::var("AM_SSR_SHOW").ok();
    let pool = Pool::new(Settings { threads: 2, spread: 1, engines: 16, idle: Duration::from_secs(60) });
    let user = json!({
        "id": "u1", "_id": "u1", "name": "Ann", "email": "ann@example.com", "groups": ["admin", "staff", "customer"],
        "provider": "customers", "kind": "db", "claims": {},
    });
    let mut rendered = 0;
    for template in &templates::catalog().websites {
        if only.as_deref().is_some_and(|only| only != template.id) {
            continue;
        }
        let files = templates::website(&template.id, "demo", "Demo's \"site\"", "acme").expect("a template");
        let (site, code, routes) = site_of(&template.id, &files);
        let mut paths: Vec<(String, Kind, String)> =
            routes.all().iter().map(|route| (sample_path(&route.path), route.kind, route.file.clone())).collect();
        paths.push(("/no/such/page".to_owned(), Kind::Page, String::new()));
        // The pages worth opening first render whole, with a status 200.
        let tried: Vec<(String, Kind, String)> = template
            .try_paths
            .iter()
            .map(|path| {
                let matched = routes.find(path).unwrap_or_else(|| panic!("{} : no page answers {path}", template.id));
                (path.clone(), matched.route.kind, matched.route.file.clone())
            })
            .collect();
        let count = paths.len();
        paths.extend(tried);
        let default_access = code
            .get("site.config.ts")
            .and_then(|config| config.default.as_ref())
            .and_then(|settings| settings.get("defaultAccess"))
            .cloned()
            .unwrap_or_else(|| Value::String("public".to_owned()));
        for (index, (path, kind, file)) in paths.into_iter().enumerate() {
            let matched = routes.find(&path);
            let layouts: Vec<String> = matched.as_ref().map(|matched| matched.layouts.clone()).unwrap_or_default();
            let visitor =
                (!file.is_empty() && asks_for_a_user(&code, &layouts, &file, &default_access)).then_some(&user);
            let methods: Vec<&str> = match kind {
                Kind::Page if code.get(&file).is_some_and(|code| code.exports.iter().any(|name| name == "action")) => {
                    vec!["GET", "POST"]
                }
                Kind::Page => vec!["GET"],
                Kind::Endpoint => ["GET", "POST"]
                    .into_iter()
                    .filter(|method| code.get(&file).is_some_and(|code| code.exports.iter().any(|name| name == method)))
                    .collect(),
            };
            for method in methods {
                let body = (method == "POST").then(|| json!({}));
                let request = request_of(&routes, method, &path, visitor, body.as_ref()).to_string();
                let answer = pool.render(Arc::clone(&site), request, Arc::new(Empty)).await.expect("a render");
                let said = format!("{} {method} {path} ({file}) : {:?}\n{}", template.id, answer.meta, answer.body);
                if show.as_deref() == Some(path.as_str()) {
                    eprintln!("{said}");
                }
                assert!(answer.meta.error.is_none() && answer.meta.status < 500, "{said}");
                if kind == Kind::Page && answer.meta.kind == "html" {
                    assert!(answer.body.contains("<html"), "{said}");
                }
                if path == "/no/such/page" {
                    assert_eq!(answer.meta.status, 404, "{said}");
                }
                if index >= count && method == "GET" {
                    assert_eq!(answer.meta.status, 200, "{said}");
                }
                rendered += 1;
            }
        }
    }
    assert!(rendered > 0, "no template was rendered");
}

#[test]
fn every_new_file_compiles_with_its_name() {
    for page in &templates::catalog().pages {
        let content = templates::page(&page.id, "ProductCard").expect("a page");
        assert!(!content.contains("__NAME__"), "{} : its name is written", page.id);
        let path = page.suggested.replace("__NAME__", "ProductCard");
        let compiled = am_tsc::ssr::compile(&path, &content).unwrap_or_else(|error| panic!("{} : {error}", page.id));
        if matches!(page.kind.as_str(), "Page" | "Layout" | "Component") && path.ends_with(".tsx") {
            assert!(
                compiled.facts.exports.iter().any(|export| export == "default"),
                "{} exports no component : {:?}",
                page.id,
                compiled.facts.exports
            );
        }
        if page.kind == "Endpoint" {
            assert!(
                compiled
                    .facts
                    .exports
                    .iter()
                    .any(|export| ["GET", "POST", "PUT", "PATCH", "DELETE", "ALL"].contains(&export.as_str())),
                "{} answers no method : {:?}",
                page.id,
                compiled.facts.exports
            );
        }
    }
}

/// Every template, checked by TypeScript as an editor checks it in the repository of an account : `tsconfig.json`
/// and `am-ssr.d.ts` next to its files, strict. Runs when `AM_SSR_TSC` names the program `tsc` (TypeScript 5 or
/// later) : `AM_SSR_TSC=$PWD/local-client/node_modules/.bin/tsc cargo test -p am-ssr --test templates`.
#[test]
fn every_template_is_checked_by_typescript() {
    let Some(tsc) = std::env::var_os("AM_SSR_TSC") else { return };
    for template in &templates::catalog().websites {
        let folder = std::env::temp_dir().join(format!("am-ssr-tsc-{}-{}", template.id, std::process::id()));
        let files = templates::website(&template.id, "demo", "Demo", "acme").expect("a template");
        for (path, bytes) in &files {
            let file = folder.join(path);
            std::fs::create_dir_all(file.parent().expect("a folder")).expect("a folder");
            std::fs::write(&file, bytes).expect("a file");
        }
        std::fs::write(folder.join("tsconfig.json"), am_ssr::ts_config()).expect("a file");
        std::fs::write(folder.join(am_ssr::TYPES_FILE), am_ssr::TYPES).expect("a file");
        let checked =
            std::process::Command::new(&tsc).arg("-p").arg(folder.join("tsconfig.json")).output().expect("tsc runs");
        let said = String::from_utf8_lossy(&checked.stdout).into_owned();
        let _ = std::fs::remove_dir_all(&folder);
        assert!(checked.status.success(), "{} : {said}", template.id);
    }
}

/// The settings of `site.config.ts` are typed as the server reads them : what the server takes is no error, and a
/// setting of another name, a table which is no `instance/database/table`, a path which is none or a value it does
/// not know is marked by the editor (every `@ts-expect-error` must find its error). Runs when `AM_SSR_TSC` names
/// `tsc`, as [`every_template_is_checked_by_typescript`].
#[test]
fn the_settings_of_a_website_are_typed() {
    let Some(tsc) = std::env::var_os("AM_SSR_TSC") else { return };
    let folder = std::env::temp_dir().join(format!("am-ssr-tsc-settings-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder");
    let settings = r#"import { defineSite } from 'am-ssr';
import type { SiteConfig } from 'am-ssr';

export default defineSite({
    title: 'Shop',
    titleTemplate: '%s · Shop',
    description: 'Things for a calm home.',
    lang: 'en',
    domains: ['shop.example.com'],
    auth: { providers: ['customers'], loginPath: '/login', sessionDays: 30 },
    defaultAccess: { groups: ['staff'], providers: ['customers'] },
    data: {
        read: ['mongodb/shop/products', 'mongodb/shop/*', { table: 'mongodb/shop/orders', where: { customer_id: '$user._id' }, requireUser: true, fields: ['_id'] }],
        write: [{ table: 'mongodb/shop/orders', set: { customer_id: '$user._id' }, allow: ['create', 'update'] }],
        apiUser: 'website',
        allowSys: false,
        fetch: ['api.stripe.com', '*.example.com'],
    },
    cache: { maxAge: 60, staleWhileRevalidate: 300, scope: 'public', tags: ['products'], query: ['page'] },
    security: { csp: "default-src 'self' 'nonce-{nonce}'", frameAncestors: ["'none'"], headers: { 'x-robots-tag': 'noarchive' } },
    seo: { sitemap: true, robots: 'User-agent: *\nDisallow: /cart', noIndex: false },
    redirects: [{ from: '/old/*', to: '/products', status: 301 }, { from: '/blog', to: 'https://blog.example.com' }],
    trailingSlash: 'ignore',
    maintenance: { message: 'Back at 5', allowGroups: ['admin'] },
    limits: { memoryMb: 128, cpuMs: 2000, timeoutMs: 30000 },
});

export const others: SiteConfig[] = [
    { defaultAccess: 'authenticated', maintenance: true, security: { csp: 'relaxed' }, seo: { robots: 'disallow' } },
    // @ts-expect-error : a setting of another name.
    { defaultAcess: 'public' },
    // @ts-expect-error : a table is `instance/database/table`.
    { data: { read: ['shop/products'] } },
    // @ts-expect-error : a write is 'create', 'update' or 'delete'.
    { data: { write: [{ table: 'mongodb/shop/orders', allow: ['insert'] }] } },
    // @ts-expect-error : the page of the sign-in is a path of the website.
    { auth: { loginPath: 'login' } },
    // @ts-expect-error : a redirect is from a path.
    { redirects: [{ from: 'old', to: '/new' }] },
    // @ts-expect-error : a redirect is 301, 302, 307 or 308.
    { redirects: [{ from: '/old', to: '/new', status: 303 }] },
    // @ts-expect-error : 'never', 'always' or 'ignore'.
    { trailingSlash: 'sometimes' },
    // @ts-expect-error : the access of the website says no code (`check` is for pages).
    { defaultAccess: { check: () => true } },
    // @ts-expect-error : the scope of a cache is 'public', 'user' or 'none'.
    { cache: { scope: 'everyone' } },
];
"#;
    std::fs::write(folder.join("site.config.ts"), settings).expect("a file");
    std::fs::write(folder.join("tsconfig.json"), am_ssr::ts_config()).expect("a file");
    std::fs::write(folder.join(am_ssr::TYPES_FILE), am_ssr::TYPES).expect("a file");
    let checked =
        std::process::Command::new(&tsc).arg("-p").arg(folder.join("tsconfig.json")).output().expect("tsc runs");
    let said = String::from_utf8_lossy(&checked.stdout).into_owned();
    let _ = std::fs::remove_dir_all(&folder);
    assert!(checked.status.success(), "{said}");
}
