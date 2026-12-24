//! The SSR websites of an installation, end to end : made from the templates by the routes of the panel, answered as
//! the HTTP server hands them requests (pages, forms and their CSRF tokens, endpoints, public files, the cache, the
//! preview, who may open what), and written to and read from a repository. They run when `AM_TEST_MONGODB` and
//! `AM_TEST_REDIS` name a scratch database and a Redis ; no sandbox is started.

use std::collections::BTreeMap;
use std::sync::Arc;

use bson::{Bson, Document, doc};

use super::routes::{Name, handle};
use super::serve::{Request, Response, route, serve};
use crate::app::App;
use crate::request::ApiRequest;

/// A route of the SSR page of the panel, for the account of a path.
async fn panel(app: &Arc<App>, name: Name, api_path: &str, body: Document) -> Result<Bson, crate::error::Thrown> {
    let request = ApiRequest { method: "POST".to_owned(), body: Bson::Document(body), ..ApiRequest::default() };
    handle(app, &request, name, api_path, None).await
}

pub(super) async fn panel_ok(app: &Arc<App>, name: Name, api_path: &str, body: Document) -> Document {
    match panel(app, name, api_path, body).await {
        Ok(Bson::Document(answer)) => answer,
        Ok(other) => doc! { "value": other },
        Err(thrown) => panic!("{name:?} : {}", crate::system::indexes::said(&thrown)),
    }
}

/// A browser of the websites : it keeps the cookies the answers set, and sends them back.
pub(crate) struct Browser<'a> {
    app: &'a Arc<App>,
    cookies: BTreeMap<String, String>,
}

impl<'a> Browser<'a> {
    pub(crate) fn new(app: &'a Arc<App>) -> Self {
        Self { app, cookies: BTreeMap::new() }
    }

    /// The cookies it sends.
    pub(super) fn cookies(&self) -> String {
        self.cookies.iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>().join("; ")
    }

    pub(super) async fn send(&mut self, method: &str, address: &str, body: Bson, headers: &[(&str, &str)]) -> Response {
        let (path, query) = address.split_once('?').unwrap_or((address, ""));
        let address = route(path).unwrap_or_else(|| panic!("{path} is no address of a website"));
        let mut sent =
            vec![("host".to_owned(), "localhost:48246".to_owned()), ("accept".to_owned(), "text/html".to_owned())];
        if !self.cookies.is_empty() {
            sent.push(("cookie".to_owned(), self.cookies()));
        }
        for (name, value) in headers {
            sent.retain(|(known, _)| known != name);
            sent.push(((*name).to_owned(), (*value).to_owned()));
        }
        let request = Request {
            method: method.to_owned(),
            account: address.account.to_owned(),
            site: address.site.to_owned(),
            path: address.tail.to_owned(),
            query: query.to_owned(),
            headers: sent,
            body,
            files: None,
            ip: "127.0.0.1".to_owned(),
            tls: false,
        };
        let response = serve(self.app, request).await;
        for (name, value) in &response.headers {
            if name != "set-cookie" {
                continue;
            }
            let pair = value.split(';').next().unwrap_or_default();
            let Some((cookie, content)) = pair.split_once('=') else { continue };
            if value.contains("Max-Age=0") || content.is_empty() {
                self.cookies.remove(cookie);
            } else {
                self.cookies.insert(cookie.to_owned(), content.to_owned());
            }
        }
        response
    }

    pub(crate) async fn get(&mut self, address: &str) -> Response {
        self.send("GET", address, Bson::Undefined, &[]).await
    }

    async fn post(&mut self, address: &str, form: Document) -> Response {
        self.send("POST", address, Bson::Document(form), &[("content-type", "application/x-www-form-urlencoded")]).await
    }
}

pub(crate) fn text(response: &Response) -> String {
    String::from_utf8_lossy(&response.body).into_owned()
}

pub(super) fn header<'r>(response: &'r Response, name: &str) -> Option<&'r str> {
    response.headers.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str())
}

/// The value of an attribute after a text of a page : `value="…"` after `name="_csrf"`.
fn after(page: &str, start: &str, attribute: &str) -> String {
    let from = page.find(start).unwrap_or_else(|| panic!("no {start} in {page}"));
    let rest = &page[from..];
    let at = rest.find(&format!("{attribute}=\"")).expect("the attribute") + attribute.len() + 2;
    rest[at..].split('"').next().unwrap_or_default().to_owned()
}

/// On the stack of the workers of a server : on MongoDB, in a build which is not optimised, its pages go deeper than
/// the 2 MiB of the thread of a test.
#[test]
fn websites_are_made_answered_kept_and_written_to_git() {
    crate::testing::on_a_worker_stack(websites_made_answered_kept_and_written);
}

async fn websites_made_answered_kept_and_written() {
    let Some((app, _root)) = crate::testing::installation("ssr_websites").await else { return };
    let owner = crate::testing::person(&app, "ADMIN", "owner@example.com", "a password of the owner").await;
    let other = crate::testing::person(&app, "ADMIN", "other@example.com", "a password of the other").await;

    // Every template builds without a problem on the server : its settings, its routes, its libraries.
    let templates = panel_ok(&app, Name::Templates, "owner", Document::new()).await;
    let ids: Vec<String> = templates
        .get_array("websites")
        .expect("websites")
        .iter()
        .filter_map(|website| website.as_document()?.get_str("id").ok().map(str::to_owned))
        .collect();
    assert!(ids.len() >= 7, "{ids:?}");
    for id in &ids {
        let made = panel_ok(
            &app,
            Name::Create,
            "owner",
            doc! { "name": format!("t-{id}"), "title": format!("The {id}"), "template": id },
        )
        .await;
        assert_eq!(made.get_array("problems").map(Vec::len).ok(), Some(0), "{id} : {made}");
        assert!(made.get_array("routes").is_ok_and(|routes| !routes.is_empty()), "{id}");
        if id == "shop" {
            // The Routes view : who may open a page and whether it is kept, with what its layouts say.
            let routes = made.get_array("routes").expect("routes");
            let row = |path: &str| {
                routes
                    .iter()
                    .filter_map(Bson::as_document)
                    .find(|route| route.get_str("path").ok() == Some(path))
                    .unwrap_or_else(|| panic!("{path} : {routes:?}"))
                    .clone()
            };
            assert_eq!(row("/account/orders").get_str("access").ok(), Some("authenticated (its layout)"));
            assert_eq!(row("/products").get_bool("cached").ok(), Some(true));
            assert_eq!(row("/cart").get("access"), Some(&Bson::Null), "the website's default");
        }
    }
    let demo =
        panel_ok(&app, Name::Create, "owner", doc! { "name": "demo", "title": "Demo", "template": "starter" }).await;
    let demo_id = demo.get_object_id("_id").expect("an id").to_hex();

    // A name is the address of a website after the path of its account : one in an account, and another account
    // has a website of the same name at an address of its own.
    let taken = panel(&app, Name::Create, "owner", doc! { "name": "demo", "template": "blank" }).await;
    assert!(taken.is_err(), "the name is taken in the account");
    let theirs =
        panel_ok(&app, Name::Create, "other", doc! { "name": "demo", "title": "Theirs", "template": "blank" }).await;
    assert_eq!(theirs.get_str("url").ok(), Some("/ssr/other/demo/"));
    assert_eq!(demo.get_str("url").ok(), Some("/ssr/owner/demo/"));
    // A website of another account is none for this one.
    let refused = panel(&app, Name::Get, "other", doc! { "website": &demo_id }).await;
    assert!(
        matches!(refused, Err(crate::error::Thrown::Errors(errors)) if errors[0].get_i32("code").ok() == Some(404))
    );
    let _ = other;

    let mut browser = Browser::new(&app);

    // The sitemap : the pages for everyone, not the ones a layout closes (the account pages of the Shop say
    // `access: 'authenticated', index: false` in pages/account/_layout.tsx).
    let sitemap = text(&browser.get("/ssr/owner/t-shop/sitemap.xml").await);
    assert!(sitemap.contains("/ssr/owner/t-shop/products</loc>"), "{sitemap}");
    assert!(!sitemap.contains("/account"), "{sitemap}");

    // A page : HTML with its head, its CSRF token and the nonce of its scripts, which the CSP names.
    let home = browser.get("/ssr/owner/demo/").await;
    let page = text(&home);
    assert_eq!(home.status, 200, "{page}");
    assert!(page.starts_with("<!DOCTYPE html>") && page.contains("<title>Home · Demo</title>"), "{page}");
    assert!(!page.contains('\0'), "every marker is written");
    assert!(page.contains("href=\"/ssr/owner/demo/examples\""), "the links of the website get its base path");
    let policy = header(&home, "content-security-policy").expect("a CSP").to_owned();
    let nonce = policy.split("'nonce-").nth(1).and_then(|rest| rest.split('\'').next()).expect("a nonce");
    assert!(page.contains(&format!("nonce=\"{nonce}\"")), "the scripts have the nonce of the policy");
    assert_eq!(header(&home, "x-content-type-options"), Some("nosniff"));
    assert!(browser.cookies.contains_key("am_c_demo"), "the secret of the CSRF tokens : {:?}", browser.cookies);
    // What the scripts of a page are given : the base path and the token, as the markers were written.
    let meta_token = after(&page, "name=\"csrf-token\"", "content");
    assert_eq!(meta_token.len(), 40, "{page}");
    assert!(
        page.contains(&format!(
            "window.__AM_SSR__={{\"base\":\"/ssr/owner/demo\",\"site\":\"demo\",\"csrf\":\"{meta_token}\"}}"
        )),
        "{page}"
    );

    // A part of the path which takes a value, and a value which names nothing.
    let product = browser.get("/ssr/owner/demo/examples/products/3").await;
    assert!(product.status == 200 && text(&product).contains("Cedar notebook"), "{}", text(&product));
    let missing = browser.get("/ssr/owner/demo/examples/products/999").await;
    assert_eq!(missing.status, 404);
    assert!(text(&missing).contains("No product has the id 999."), "{}", text(&missing));
    assert_eq!(browser.get("/ssr/owner/demo/no/such/page").await.status, 404);

    // A form : refused without its token, its checks said, then the redirect and the message.
    let form = text(&browser.get("/ssr/owner/demo/examples/form").await);
    let token = after(&form, "name=\"_csrf\"", "value");
    let refused = browser.post("/ssr/owner/demo/examples/form", doc! { "name": "Ann" }).await;
    assert_eq!(refused.status, 403, "a form without its token");
    let wrong =
        browser.post("/ssr/owner/demo/examples/form", doc! { "_csrf": &token, "name": "", "email": "ann" }).await;
    assert_eq!(wrong.status, 422);
    assert!(text(&wrong).contains("This field is required."), "{}", text(&wrong));
    let sent = browser
        .post(
            "/ssr/owner/demo/examples/form",
            doc! { "_csrf": &token, "name": "Ann", "email": "ann@example.com", "topic": "question", "message": "A question of mine." },
        )
        .await;
    assert_eq!(sent.status, 303, "{}", text(&sent));
    assert_eq!(header(&sent, "location"), Some("/ssr/owner/demo/examples/form"));
    let thanked = text(&browser.get("/ssr/owner/demo/examples/form").await);
    assert!(thanked.contains("Thanks Ann, your message was sent."), "{thanked}");
    let again = text(&browser.get("/ssr/owner/demo/examples/form").await);
    assert!(!again.contains("Thanks Ann"), "a message is shown once");

    // An endpoint : JSON, and a POST of a script with the token in its header.
    let hello = browser
        .send("GET", "/ssr/owner/demo/api/hello?name=Bob", Bson::Undefined, &[("accept", "application/json")])
        .await;
    assert_eq!(hello.status, 200);
    assert!(text(&hello).contains("\"message\":\"Hello, Bob!\""), "{}", text(&hello));
    let json_body = Bson::Document(doc! { "text": "from a script" });
    let without = browser
        .send("POST", "/ssr/owner/demo/api/hello", json_body.clone(), &[("content-type", "application/json")])
        .await;
    assert_eq!(without.status, 403);
    let with = browser
        .send(
            "POST",
            "/ssr/owner/demo/api/hello",
            json_body,
            &[("content-type", "application/json"), ("x-csrf-token", &token)],
        )
        .await;
    assert_eq!(with.status, 201, "{}", text(&with));

    // A public file, and the same with the hash of its content : kept by browsers for a year.
    let styles = browser.get("/ssr/owner/demo/styles.css").await;
    assert_eq!(styles.status, 200);
    assert!(header(&styles, "content-type").is_some_and(|kind| kind.starts_with("text/css")));
    let versioned = after(&page, "rel=\"stylesheet\"", "href");
    let kept = browser.get(&versioned).await;
    assert!(
        header(&kept, "cache-control").is_some_and(|control| control.contains("immutable")),
        "{versioned} : {:?}",
        kept.headers
    );

    // The data a page may read : the grid of the starter reads the table its settings list, and says what the server
    // answered while the account has no such table.
    let grid = browser.get("/ssr/owner/demo/examples/database").await;
    assert_eq!(grid.status, 200, "{}", text(&grid));
    assert!(
        text(&grid).contains("mongodb/starter/contacts") && text(&grid).contains("The server said"),
        "{}",
        text(&grid)
    );
    // A table the website does not list is refused, whatever the code asks.
    let unlisted = "import type { PageContext } from 'am-ssr';\nexport async function loader(ctx: PageContext) {\n    try {\n        await ctx.db.query({ instance: 'mongodb', database: 'shop', table: 'products', find: {} });\n        return { said: 'read' };\n    } catch (error) {\n        return { said: String((error as Error).message) };\n    }\n}\nexport default function Unlisted({ data }: { data: { said: string } }) { return <p>{data.said}</p>; }";
    panel_ok(
        &app,
        Name::SaveFile,
        "owner",
        doc! { "website": &demo_id, "path": "pages/unlisted.tsx", "content": unlisted },
    )
    .await;
    let refused = text(&browser.get("/ssr/owner/demo/unlisted").await);
    assert!(refused.contains("The website does not read mongodb/shop/products"), "{refused}");
    panel_ok(&app, Name::RemoveFile, "owner", doc! { "website": &demo_id, "path": "pages/unlisted.tsx" }).await;

    // A page for signed-in visitors : before its code runs, the visitor is sent to the sign-in, which comes back to it.
    let private = browser.get("/ssr/owner/demo/examples/private").await;
    assert_eq!(private.status, 302, "{}", text(&private));
    assert_eq!(header(&private, "location"), Some("/ssr/owner/demo/examples/login?next=%2Fexamples%2Fprivate"));
    let form = browser.get("/ssr/owner/demo/examples/database/new").await;
    assert_eq!(header(&form, "location"), Some("/ssr/owner/demo/examples/login?next=%2Fexamples%2Fdatabase%2Fnew"));
    // The sign-in names its auth provider : the account has none, and the page says so.
    let login = text(&browser.get("/ssr/owner/demo/examples/login?next=%2Fexamples%2Fprivate").await);
    let login_token = after(&login, "name=\"_csrf\"", "value");
    assert!(login.contains("name=\"next\" value=\"/examples/private\""), "{login}");
    let signed = browser
        .post(
            "/ssr/owner/demo/examples/login",
            doc! { "_csrf": &login_token, "email": "ann@example.com", "password": "a password", "next": "/examples/private" },
        )
        .await;
    assert_eq!(signed.status, 400, "{}", text(&signed));
    assert!(text(&signed).contains("The account has no auth provider `customers`."), "{}", text(&signed));

    // The cache : the second answer is the kept one, until its tag is dropped.
    let first = browser.get("/ssr/owner/demo/examples/cache").await;
    assert_eq!(header(&first, "x-am-cache"), Some("MISS"));
    let second = browser.get("/ssr/owner/demo/examples/cache").await;
    assert_eq!(header(&second, "x-am-cache"), Some("HIT"));
    let time = |response: &Response| {
        text(response).split("rendered at <strong>").nth(1).and_then(|rest| rest.split('<').next()).map(str::to_owned)
    };
    assert!(time(&first).is_some() && time(&first) == time(&second), "the kept page is the same page");
    let dropped = browser
        .post("/ssr/owner/demo/api/revalidate", doc! { "_csrf": &token, "tag": "clock", "back": "/examples/cache" })
        .await;
    assert_eq!(dropped.status, 303);
    // The message of the drop makes the next page one of its own ; the one after is made anew and kept.
    let _ = browser.get("/ssr/owner/demo/examples/cache").await;
    assert_eq!(header(&browser.get("/ssr/owner/demo/examples/cache").await, "x-am-cache"), Some("MISS"));

    // The preview of the panel : its pass goes into a cookie, and the pages show what fails.
    let preview = panel_ok(&app, Name::Preview, "owner", doc! { "website": &demo_id, "path": "/examples/cache" }).await;
    let address = preview.get_str("url").expect("an address").to_owned();
    let opened = browser.get(&address).await;
    assert!(matches!(opened.status, 302 | 303), "{}", text(&opened));
    assert!(browser.cookies.contains_key("am_p_demo"));
    let previewed = browser.get("/ssr/owner/demo/examples/cache").await;
    assert_eq!(header(&previewed, "x-am-cache"), None, "the preview keeps nothing");
    // It loads itself again once the website changes : it asks while it is seen, the tabs tell each other.
    assert!(text(&previewed).contains("'/_am/live?v='+seen"), "{}", text(&previewed));
    assert!(text(&previewed).contains("visibilitychange") && text(&previewed).contains("BroadcastChannel"));
    let live = browser.get("/ssr/owner/demo/_am/live?v=-1").await;
    assert!(live.status == 200 && text(&live).contains("\"version\""), "{}", text(&live));
    assert_eq!(header(&live, "cache-control"), Some("no-store"));
    // A website which is off answers 404 to everyone, and the preview still shows it.
    panel_ok(&app, Name::Update, "owner", doc! { "website": &demo_id, "active": false }).await;
    assert_eq!(browser.get("/ssr/owner/demo/examples/cache").await.status, 200, "the preview shows it");
    let mut visitor = Browser::new(&app);
    assert_eq!(visitor.get("/ssr/owner/demo/examples/cache").await.status, 404);
    panel_ok(&app, Name::Update, "owner", doc! { "website": &demo_id, "active": true }).await;
    browser.cookies.remove("am_p_demo");
    // A visitor gets no script, and `/_am/live` says no at once : no page renders for it.
    let page = browser.get("/ssr/owner/demo/examples/cache").await;
    assert!(!text(&page).contains("_am/live"), "{}", text(&page));
    let refused = browser.get("/ssr/owner/demo/_am/live?v=1").await;
    assert_eq!((refused.status, text(&refused)), (403, r#"{"live":false}"#.to_owned()));

    // A file saved : compiled, and answered at once.
    let saved = panel_ok(
        &app,
        Name::SaveFile,
        "owner",
        doc! { "website": &demo_id, "path": "pages/hello.tsx", "content": "export const config = { title: 'Hello' };\nexport default function Hello() { return <h1>Hello from a save</h1>; }" },
    )
    .await;
    assert_eq!(saved.get("error"), Some(&Bson::Null), "{saved}");
    let hello = browser.get("/ssr/owner/demo/hello").await;
    assert!(hello.status == 200 && text(&hello).contains("Hello from a save"), "{}", text(&hello));
    // A file copied, then a folder moved : compiled anew at their paths, and answered there.
    let copied = panel_ok(
        &app,
        Name::CopyFile,
        "owner",
        doc! { "website": &demo_id, "from": "pages/hello.tsx", "to": "pages/greetings/hello.tsx" },
    )
    .await;
    assert_eq!(copied.get_i64("copied").ok(), Some(1), "{copied}");
    assert!(text(&browser.get("/ssr/owner/demo/greetings/hello").await).contains("Hello from a save"));
    assert!(text(&browser.get("/ssr/owner/demo/hello").await).contains("Hello from a save"), "the copied file stays");
    let moved = panel_ok(
        &app,
        Name::MoveFile,
        "owner",
        doc! { "website": &demo_id, "from": "pages/greetings", "to": "pages/welcome" },
    )
    .await;
    assert_eq!(moved.get_i64("moved").ok(), Some(1), "{moved}");
    assert!(text(&browser.get("/ssr/owner/demo/welcome/hello").await).contains("Hello from a save"));
    assert_eq!(browser.get("/ssr/owner/demo/greetings/hello").await.status, 404);
    let inside = doc! { "website": &demo_id, "from": "pages/welcome", "to": "pages/welcome/deeper" };
    assert!(panel(&app, Name::MoveFile, "owner", inside.clone()).await.is_err(), "a folder goes not inside itself");
    assert!(panel(&app, Name::CopyFile, "owner", inside).await.is_err(), "nor its copy");
    let settings = doc! { "website": &demo_id, "from": "site.config.ts", "to": "config/site.config.ts" };
    assert!(panel(&app, Name::MoveFile, "owner", settings).await.is_err(), "the settings stay where they are");
    panel_ok(&app, Name::RemoveFile, "owner", doc! { "website": &demo_id, "path": "pages/welcome" }).await;
    let broken = panel_ok(
        &app,
        Name::SaveFile,
        "owner",
        doc! { "website": &demo_id, "path": "pages/broken.tsx", "content": "export default () => <p>;" },
    )
    .await;
    assert!(broken.get_str("error").is_ok_and(|error| error.contains("pages/broken.tsx")), "{broken}");
    // A page which does not compile : a visitor reads that something went wrong, the preview reads why.
    let failing = browser.get("/ssr/owner/demo/broken").await;
    assert_eq!(failing.status, 500);
    assert!(!text(&failing).contains("does not compile"), "{}", text(&failing));
    let pass = panel_ok(&app, Name::Preview, "owner", doc! { "website": &demo_id, "path": "/broken" }).await;
    let mut previewing = Browser::new(&app);
    let _ = previewing.get(pass.get_str("url").expect("an address")).await;
    let explained = previewing.get("/ssr/owner/demo/broken").await;
    assert!(
        explained.status == 500 && text(&explained).contains("pages/broken.tsx does not compile"),
        "{}",
        text(&explained)
    );
    assert!(text(&explained).contains("_am/live"), "the preview of what fails loads itself again once it is fixed");
    panel_ok(&app, Name::RemoveFile, "owner", doc! { "website": &demo_id, "path": "pages/broken.tsx" }).await;
    // An access which can not be read closes the page : a typo never opens it.
    let typo = panel_ok(
        &app,
        Name::SaveFile,
        "owner",
        doc! { "website": &demo_id, "path": "pages/typo.tsx", "content": "export const config = { access: 'authenticatd' };\nexport default () => <p>secret</p>;" },
    )
    .await;
    assert!(
        typo.get_array("problems").is_ok_and(|problems| problems.iter().any(|problem| problem
            .as_document()
            .is_some_and(|problem| problem.get_str("file").ok() == Some("pages/typo.tsx")))),
        "{typo}"
    );
    let closed = browser.get("/ssr/owner/demo/typo").await;
    assert!(closed.status == 403 && !text(&closed).contains("secret"), "{}", text(&closed));

    // Git : the websites as the files of a repository, and back.
    let account = doc! { "_id": owner.get_str("_id").expect("an id"), "userType": "ADMIN" };
    let mut writer = crate::git::write::Writer {
        app: &app,
        fs: crate::git::memfs::MemFs::new(),
        status: std::collections::HashMap::new(),
        user: account.clone(),
        admin: account.clone(),
        old_admin_user: None,
    };
    super::git::write(&mut writer).await.expect("written");
    let fs = &mut writer.fs;
    for path in
        ["pages/index.tsx", "website.yaml", "tsconfig.json", "am-ssr.d.ts", "public/favicon.svg", "site.config.ts"]
    {
        assert!(fs.exists(&format!("/repo/src/ssr/demo/{path}")), "{path}");
    }
    assert!(fs.read_text("/repo/src/ssr/demo/website.yaml").is_some_and(|yaml| yaml.contains("title: Demo")));
    let status = writer.status.get("/repo/src/ssr/demo/pages/index.tsx").expect("a status");
    assert_eq!(status.get_str("gitSyncTypeMain").ok(), Some("SSR Websites"));
    // The branch changes : a page changed, one added, one gone, the title of the website, a website gone.
    let mut fs = writer.fs.clone();
    fs.write(
        "/repo/src/ssr/demo/pages/about.tsx",
        "export default function About() { return <h1>About, from git</h1>; }",
    );
    fs.write(
        "/repo/src/ssr/demo/pages/from-git.tsx",
        "export default function FromGit() { return <p>Made in a branch</p>; }",
    );
    fs.remove_all("/repo/src/ssr/demo/pages/examples/partials.tsx");
    fs.write("/repo/src/ssr/demo/website.yaml", "name: demo\ntitle: Demo from git\nactive: true\n");
    fs.remove_all("/repo/src/ssr/t-blank");
    let mut reader = crate::git::read::for_pull(&app, fs, &account, false);
    reader.read_kind(crate::git::kinds::SyncType::SsrWebsites).await.expect("read");
    assert!(reader.errors.is_empty(), "{}", reader.errors);
    assert!(text(&browser.get("/ssr/owner/demo/about").await).contains("About, from git"));
    assert!(text(&browser.get("/ssr/owner/demo/from-git").await).contains("Made in a branch"));
    assert_eq!(browser.get("/ssr/owner/demo/examples/partials").await.status, 404);
    let described = panel_ok(&app, Name::Get, "owner", doc! { "website": &demo_id }).await;
    assert_eq!(described.get_str("title").ok(), Some("Demo from git"));
    assert_eq!(browser.get("/ssr/owner/t-blank/").await.status, 404, "a website the branch has not is taken away");

    // A website removed answers no more.
    panel_ok(&app, Name::Remove, "owner", doc! { "website": &demo_id }).await;
    assert_eq!(browser.get("/ssr/owner/demo/").await.status, 404);
}

/// The websites in the folder of the local client : what the panel saves is sent to it, a folder it changed is saved
/// back (a developer of the account sends it too), the files it never reads are kept, a folder it deleted takes its
/// website away, and a website of another account is never touched.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn websites_go_both_ways_with_the_local_client() {
    use futures_util::StreamExt as _;

    let Some((app, _root)) = crate::testing::installation("ssr_local_client").await else { return };
    let owner = crate::testing::person(&app, "ADMIN", "keeper@example.com", "a password of the keeper").await;
    let owner_id = owner.get_str("_id").expect("an id").to_owned();
    crate::testing::person(&app, "ADMIN", "neighbour@example.com", "a password of the neighbour").await;
    let made =
        panel_ok(&app, Name::Create, "keeper", doc! { "name": "lc-shop", "title": "Shop", "template": "blank" }).await;
    let id = made.get_object_id("_id").expect("an id");
    panel_ok(&app, Name::Create, "neighbour", doc! { "name": "lc-neighbour", "template": "blank" }).await;
    // A file the local client never reads : a part of its path starts with a dot.
    let hidden = "public/.well-known/security.txt";
    panel_ok(&app, Name::SaveFile, "keeper", doc! { "website": id, "path": hidden, "content": "Contact: a@b.c" }).await;

    // A local client listens (one of those an account may have, on its own channel) : a file the panel saves comes
    // to it with its website, as the repository has it.
    let prefix = crate::ws::registry::local_clients_prefix(&owner_id);
    let listening = crate::ws::registry::Entry::listed_under(&prefix, "66f0a1b2a1b2c3d4e5000007", "{}".to_owned());
    assert!(crate::ws::registry::keep(&app, &[&listening], 60).await);
    let mut messages = app.events.subscribe(&[listening.key.as_str()]).await.expect("a subscription");
    let page = "export default function Home() { return <h1>From the panel</h1>; }";
    panel_ok(&app, Name::SaveFile, "keeper", doc! { "website": id, "path": "pages/index.tsx", "content": page }).await;
    // The save of the hidden file above is told behind its answer : it may come first, with the website as it was then.
    let mut message = serde_json::Value::Null;
    for _ in 0..3 {
        let next = tokio::time::timeout(std::time::Duration::from_secs(10), messages.next())
            .await
            .expect("a message in time")
            .expect("a message");
        message = serde_json::from_str(&next.get_payload::<String>().expect("a text")).expect("JSON");
        if message.to_string().contains(&am_value::base64::encode(page.as_bytes())) {
            break;
        }
    }
    assert_eq!(message["response"]["eventType"], "LC_DATA_MODIFIED_IN_DATABASE", "{message}");
    // Who saved it, and the folder of the website whole : a file it has no more is taken away from the disk.
    assert_eq!(message["response"]["eventData"]["origin"]["kind"], "panel", "{message}");
    assert_eq!(message["response"]["eventData"]["exact"], true, "{message}");
    let data = &message["response"]["eventData"]["data"];
    let sent = |path: &str| {
        data[format!("/repo/src/ssr/lc-shop/{path}")]["content"]
            .as_str()
            .map(|content| String::from_utf8_lossy(&am_value::base64::decode_like_node(content)).into_owned())
    };
    assert_eq!(sent("pages/index.tsx").as_deref(), Some(page), "{data}");
    assert!(sent("website.yaml").is_some_and(|yaml| yaml.contains("title: Shop")), "{data}");
    assert!(sent("am-ssr.d.ts").is_some_and(|types| types.contains("declare module 'am-ssr'")), "{data}");
    drop(messages);

    // A folder the local client changed, as a developer of the account sends it : every file it has of the website.
    let developer = doc! { "_id": bson::oid::ObjectId::new().to_hex(), "userType": "DEVELOPER", "user": &owner_id };
    let mut folder = Document::new();
    for file in super::store::files_of(&app, id, None).await.expect("the files") {
        let path = file.get_str("path").expect("a path");
        if path == hidden {
            continue;
        }
        let content = if path == "pages/index.tsx" {
            b"export default function Home() { return <h1>From the disk</h1>; }".to_vec()
        } else {
            super::store::content_of(&file)
        };
        folder.insert(
            format!("/repo/src/ssr/lc-shop/{path}"),
            doc! { "encoding": "base64", "content": am_value::base64::encode(&content) },
        );
    }
    let yaml = am_value::base64::encode(b"name: lc-shop\ntitle: Shop from the disk\nactive: true\n");
    folder.insert("/repo/src/ssr/lc-shop/website.yaml", doc! { "encoding": "base64", "content": yaml });
    let asked = doc! { "category": "ssr", "folderChangedOnLocalSystem": folder, "requestId": "r1" };
    let applied = crate::git::local::save_folders(&app, &developer, &asked).await;
    // The website it saved is the one the other local clients of the account get, as the server writes it.
    assert_eq!(applied.saved, [(None, Bson::ObjectId(id))]);
    let told = applied.message.expect("the change is answered");
    assert!(told.get("errors").is_none(), "{told}");
    let mut browser = Browser::new(&app);
    let home = browser.get("/ssr/keeper/lc-shop/").await;
    assert!(home.status == 200 && text(&home).contains("From the disk"), "{}", text(&home));
    let described = panel_ok(&app, Name::Get, "keeper", doc! { "website": id }).await;
    assert_eq!(described.get_str("title").ok(), Some("Shop from the disk"));
    assert!(super::store::file_of(&app, id, hidden).await.expect("read").is_some(), "the file it never sends stays");

    // A folder of the name of a website of another account : a website of this account, the other one is neither
    // saved over nor taken away.
    let ours = doc! { "/repo/src/ssr/lc-neighbour/pages/index.tsx": { "encoding": "base64", "content": am_value::base64::encode(b"export default () => <p>mine</p>;") } };
    let asked = doc! { "category": "ssr", "folderChangedOnLocalSystem": ours, "requestId": "r2" };
    let told = crate::git::local::save_folders(&app, &developer, &asked).await.message.expect("answered");
    assert!(told.get("errors").is_none(), "{told}");
    assert!(text(&browser.get("/ssr/keeper/lc-neighbour/").await).contains("mine"));
    let neighbours = browser.get("/ssr/neighbour/lc-neighbour/").await;
    assert!(neighbours.status == 200 && !text(&neighbours).contains("mine"), "their website is not saved over");
    let asked = doc! { "category": "ssr", "deletedFolders": ["/repo/src/ssr/lc-neighbour"], "requestId": "r3" };
    let told = crate::git::local::delete_folders(&app, &developer, &asked).await.message.expect("answered");
    assert!(told.get("errors").is_none(), "{told}");
    assert_eq!(browser.get("/ssr/keeper/lc-neighbour/").await.status, 404, "the website of the folder goes");
    assert_eq!(browser.get("/ssr/neighbour/lc-neighbour/").await.status, 200, "their website stays");

    // A folder the local client deleted : its website goes, with its files.
    let asked = doc! { "category": "ssr", "deletedFolders": ["/repo/src/ssr/lc-shop"], "requestId": "r4" };
    let applied = crate::git::local::delete_folders(&app, &developer, &asked).await;
    assert!(applied.everything, "the local client gets everything again");
    assert!(applied.message.expect("answered").get("errors").is_none());
    assert_eq!(browser.get("/ssr/keeper/lc-shop/").await.status, 404);
    assert!(super::store::files_of(&app, id, None).await.expect("read").is_empty());
    crate::ws::registry::forget(&app, &[&listening]).await;
}

/// What a reverse proxy adds to a request when it shows a website at the root of an address of its own.
const SHOWN_ON_A_DOMAIN: &[(&str, &str)] = &[("x-am-ssr-host", "shop.example.com"), ("x-am-ssr-proto", "https")];
const SHOWN_ON_A_PORT: &[(&str, &str)] = &[("x-am-ssr-host", "203.0.113.7:8090"), ("x-am-ssr-proto", "http")];

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_reverse_proxy_shows_a_website_as_a_website_of_its_own() {
    let Some((app, _root)) = crate::testing::installation("ssr_shown_at_root").await else { return };
    crate::testing::person(&app, "ADMIN", "owner@example.com", "a password of the owner").await;
    let made =
        panel_ok(&app, Name::Create, "owner", doc! { "name": "demo", "title": "Demo", "template": "starter" }).await;
    let id = made.get_object_id("_id").expect("an id").to_hex();
    let mut browser = Browser::new(&app);
    let get = Bson::Undefined;

    // On a domain : every address of the page is at its root, and nothing of `site.config.ts` had to change.
    let home = browser.send("GET", "/ssr/owner/demo/", get.clone(), SHOWN_ON_A_DOMAIN).await;
    let page = text(&home);
    assert_eq!(home.status, 200, "{page}");
    assert!(page.contains("href=\"/examples\""), "{page}");
    assert!(!page.contains("/ssr/owner/demo"), "nothing tells where it comes from : {page}");
    assert!(page.contains("window.__AM_SSR__={\"base\":\"\","), "{page}");
    assert!(!page.contains('\0'), "every marker is written");
    // Its cookies are those of a website over HTTPS, at the root.
    let cookie = header(&home, "set-cookie").expect("the CSRF secret");
    assert!(cookie.contains("Path=/;") && cookie.contains("Secure"), "{cookie}");
    assert!(header(&home, "strict-transport-security").is_some(), "over HTTPS");

    // On a port of the address of a server, over plain HTTP : the same, and no `Secure` a browser would refuse.
    browser.cookies.clear();
    let port = browser.send("GET", "/ssr/owner/demo/about", get.clone(), SHOWN_ON_A_PORT).await;
    assert_eq!(port.status, 200, "{}", text(&port));
    assert!(!text(&port).contains("/ssr/owner/demo"), "{}", text(&port));
    let cookie = header(&port, "set-cookie").expect("the CSRF secret");
    assert!(cookie.contains("Path=/;") && !cookie.contains("Secure"), "{cookie}");
    assert!(header(&port, "strict-transport-security").is_none());

    // The address on the server keeps working, as it was.
    browser.cookies.clear();
    let direct = browser.get("/ssr/owner/demo/").await;
    assert!(text(&direct).contains("href=\"/ssr/owner/demo/examples\""), "{}", text(&direct));
    assert!(header(&direct, "set-cookie").is_some_and(|cookie| cookie.contains("Path=/ssr/owner/demo;")));

    // The whole addresses a page makes have the address of the visitor.
    let sitemap = text(&browser.send("GET", "/ssr/owner/demo/sitemap.xml", get.clone(), SHOWN_ON_A_DOMAIN).await);
    assert!(sitemap.contains("<loc>https://shop.example.com/about</loc>"), "{sitemap}");
    let sitemap = text(&browser.send("GET", "/ssr/owner/demo/sitemap.xml", get.clone(), SHOWN_ON_A_PORT).await);
    assert!(sitemap.contains("<loc>http://203.0.113.7:8090/about</loc>"), "{sitemap}");
    let robots = text(&browser.send("GET", "/ssr/owner/demo/robots.txt", get.clone(), SHOWN_ON_A_DOMAIN).await);
    assert!(robots.contains("Sitemap: https://shop.example.com/sitemap.xml"), "{robots}");

    // The files of `public/`.
    let file = browser.send("GET", "/ssr/owner/demo/styles.css", get.clone(), SHOWN_ON_A_DOMAIN).await;
    assert_eq!(file.status, 200);
    assert!(header(&file, "content-type").is_some_and(|kind| kind.starts_with("text/css")));

    // A form : its CSRF token, then its redirect at the root.
    browser.cookies.clear();
    let form = text(&browser.send("GET", "/ssr/owner/demo/examples/form", get.clone(), SHOWN_ON_A_DOMAIN).await);
    let token = after(&form, "name=\"_csrf\"", "value");
    let form_kind = ("content-type", "application/x-www-form-urlencoded");
    let shown_form = [SHOWN_ON_A_DOMAIN[0], SHOWN_ON_A_DOMAIN[1], form_kind];
    let refused = browser
        .send("POST", "/ssr/owner/demo/examples/form", Bson::Document(doc! { "name": "Ann" }), &shown_form)
        .await;
    assert_eq!(refused.status, 403, "{}", text(&refused));
    let sent = browser
        .send(
            "POST",
            "/ssr/owner/demo/examples/form",
            Bson::Document(
                doc! { "_csrf": &token, "name": "Ann", "email": "ann@example.com", "topic": "question", "message": "A question of mine." },
            ),
            &shown_form,
        )
        .await;
    assert!(matches!(sent.status, 302 | 303), "{} : {}", sent.status, text(&sent));
    let location = header(&sent, "location").expect("a redirect");
    assert!(location.starts_with('/') && !location.contains("/ssr/"), "{location}");

    // A page which is not found, and an endpoint.
    let lost = browser.send("GET", "/ssr/owner/demo/not-here", get.clone(), SHOWN_ON_A_DOMAIN).await;
    assert_eq!(lost.status, 404);
    assert!(!text(&lost).contains("/ssr/owner/demo"), "{}", text(&lost));
    let hello = browser.send("GET", "/ssr/owner/demo/api/hello?name=x", get.clone(), SHOWN_ON_A_DOMAIN).await;
    assert_eq!(hello.status, 200, "{}", text(&hello));

    // A link people kept with the address on the server : the proxy puts its prefix in front of it again, and the
    // visitor lands on the page, at the root. Its query stays ; a form is not sent away.
    let kept = browser.send("GET", "/ssr/owner/demo/ssr/owner/demo/about?a=1", get.clone(), SHOWN_ON_A_DOMAIN).await;
    assert_eq!((kept.status, header(&kept, "location")), (308, Some("/about?a=1")));
    let kept = browser.send("GET", "/ssr/owner/demo/ssr/owner/demo", get.clone(), SHOWN_ON_A_DOMAIN).await;
    assert_eq!((kept.status, header(&kept, "location")), (308, Some("/")));
    let kept = browser.send("GET", "/ssr/owner/demo/ssr/owner/demox", get.clone(), SHOWN_ON_A_DOMAIN).await;
    assert_eq!(kept.status, 404, "another word is no old address");
    let posted = browser.send("POST", "/ssr/owner/demo/ssr/owner/demo/about", get.clone(), &shown_form).await;
    assert_ne!(posted.status, 308);
    // Without the proxy, a path like it is a path of the website.
    assert_eq!(browser.get("/ssr/owner/demo/ssr/owner/demo/about").await.status, 404);

    // A redirect never leaves for another host : two slashes at the root are not one.
    for address in [
        "/ssr/owner/demo/ssr/owner/demo//evil.example",
        "/ssr/owner/demo/ssr/owner/demo/\\evil.example",
        "/ssr/owner/demo//ssr/owner/demo//evil.example",
    ] {
        let answer = browser.send("GET", address, get.clone(), SHOWN_ON_A_DOMAIN).await;
        if let Some(location) = header(&answer, "location") {
            assert!(!location.starts_with("//") && !location.starts_with("/\\"), "{address} : {location}");
        }
    }
    panel_ok(
        &app,
        Name::SaveFile,
        "owner",
        doc! {
            "website": &id,
            "path": "site.config.ts",
            "content": "export default defineSite({ title: 'Demo', trailingSlash: 'never' });\n",
        },
    )
    .await;
    for address in ["/ssr/owner/demo//evil.example/", "/ssr/owner/demo/\\evil.example/"] {
        let answer = browser.send("GET", address, get.clone(), SHOWN_ON_A_DOMAIN).await;
        let location = header(&answer, "location").unwrap_or_default();
        assert!(!location.starts_with("//") && !location.starts_with("/\\"), "{address} : {location}");
    }
    let preview =
        browser.send("GET", "/ssr/owner/demo//evil.example?__am_preview=x", get.clone(), SHOWN_ON_A_DOMAIN).await;
    assert_eq!(header(&preview, "location"), Some("/evil.example"));

    // What a page shows of its address is kept for that address : a page kept for one is not given to another.
    let cached = "/ssr/owner/demo/examples/cache";
    let (mut one, mut two) = (Browser::new(&app), Browser::new(&app));
    let first = one.send("GET", cached, get.clone(), SHOWN_ON_A_DOMAIN).await;
    assert_eq!(header(&first, "x-am-cache"), Some("MISS"), "{}", text(&first));
    let again = two.send("GET", cached, get.clone(), SHOWN_ON_A_DOMAIN).await;
    assert_eq!(header(&again, "x-am-cache"), Some("HIT"));
    assert!(!text(&again).contains("/ssr/owner/demo"), "{}", text(&again));
    let elsewhere = two.send("GET", cached, get.clone(), SHOWN_ON_A_PORT).await;
    assert_eq!(header(&elsewhere, "x-am-cache"), Some("MISS"), "another address has its own");
    let direct = two.get(cached).await;
    assert_eq!(header(&direct, "x-am-cache"), Some("MISS"));
    assert!(text(&direct).contains("/ssr/owner/demo"), "{}", text(&direct));

    // A page does not see these headers, and a host which is none shows the address on the server.
    let odd = browser
        .send(
            "GET",
            "/ssr/owner/demo/",
            get.clone(),
            &[("x-am-ssr-host", "evil.example/\"><script>"), ("x-am-ssr-proto", "https")],
        )
        .await;
    assert!(text(&odd).contains("href=\"/ssr/owner/demo/examples\""), "{}", text(&odd));
    assert!(!text(&odd).contains("evil.example"), "{}", text(&odd));
}
