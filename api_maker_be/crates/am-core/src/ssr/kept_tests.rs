//! The kept pages of the websites, end to end : whom a page is kept for, which question it answers, and what drops it, on
//! every server of an installation. They run when `AM_TEST_MONGODB` and `AM_TEST_REDIS` name a scratch database and a Redis ;
//! no sandbox is started.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU16, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use bson::{Bson, Document, doc};

use super::routes::Name;
use super::serve::Response;
use super::tests::{Browser, header, panel_ok, text};
use crate::app::{App, collection};

/// What the pages of a test show : a server which answers with a text. It can hold its answers, and refuse to give any.
struct Stock {
    port: u16,
    says: parking_lot::Mutex<String>,
    status: AtomicU16,
    asked: AtomicUsize,
    is_open: tokio::sync::watch::Sender<bool>,
}

impl Stock {
    async fn start(says: &str) -> Arc<Self> {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let stock = Arc::new(Self {
            port: listener.local_addr().expect("an address").port(),
            says: parking_lot::Mutex::new(says.to_owned()),
            status: AtomicU16::new(200),
            asked: AtomicUsize::new(0),
            is_open: tokio::sync::watch::channel(true).0,
        });
        let here = Arc::clone(&stock);
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let here = Arc::clone(&here);
                tokio::spawn(async move {
                    let mut sent = Vec::new();
                    while !sent.windows(4).any(|end| end == b"\r\n\r\n") {
                        let mut some = [0; 1024];
                        match stream.read(&mut some).await {
                            Ok(read) if read > 0 => sent.extend_from_slice(&some[..read]),
                            _ => return,
                        }
                    }
                    // What it says is what is there when it is asked, however long the answer is on its way.
                    let (says, status) = (here.says.lock().clone(), here.status.load(Ordering::SeqCst));
                    here.asked.fetch_add(1, Ordering::SeqCst);
                    let _ = here.is_open.subscribe().wait_for(|is_open| *is_open).await;
                    let answer = format!(
                        "HTTP/1.1 {status} It\r\ncontent-type: text/plain\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{says}",
                        says.len()
                    );
                    let _ = stream.write_all(answer.as_bytes()).await;
                });
            }
        });
        stock
    }

    fn say(&self, says: &str) {
        says.clone_into(&mut self.says.lock());
    }

    fn hold(&self) {
        self.is_open.send_replace(false);
    }

    fn give(&self) {
        self.is_open.send_replace(true);
    }

    /// Waits until it was asked so many times in all.
    async fn was_asked(&self, times: usize) {
        for _ in 0..1_000 {
            if self.asked.load(Ordering::SeqCst) >= times {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the stock was asked {} times, not {times}", self.asked.load(Ordering::SeqCst));
    }
}

/// The page which shows the stock, kept as `cache` says.
fn page_of(port: u16, cache: &str) -> String {
    format!(
        "import type {{ PageContext }} from 'am-ssr';\nexport const config = {{ cache: {cache} }};\nexport async function loader(ctx: PageContext) {{\n    const answer = await ctx.fetch('http://127.0.0.1:{port}/');\n    if (answer.status === 404) ctx.notFound();\n    if (answer.status !== 200) throw new Error('the stock is not known');\n    return {{ said: answer.body, page: ctx.query.page, tags: ([] as string[]).concat(ctx.query.tag || []) }};\n}}\nexport default function Stock({{ data }}: {{ data: {{ said: string, page?: string, tags: string[] }} }}) {{\n    return <p>stock [{{data.said}}] page [{{data.page || 'first'}}] tags [{{data.tags.join('+')}}]</p>;\n}}\n"
    )
}

/// An endpoint which drops the pages of a tag, as one does which wrote what they show.
const DROPS: &str = "import type { PageContext } from 'am-ssr';\nexport async function GET(ctx: PageContext) { await ctx.revalidate(String(ctx.query.tag)); return { dropped: true }; }\n";

/// A website of the account `owner` with these files : its id.
pub(crate) async fn website(app: &Arc<App>, settings: &str, files: &[(&str, &str)]) -> String {
    crate::testing::person(app, "ADMIN", "owner@example.com", "a password of the owner").await;
    let made =
        panel_ok(app, Name::Create, "owner", doc! { "name": "demo", "title": "Demo", "template": "blank" }).await;
    let id = made.get_object_id("_id").expect("an id").to_hex();
    let settings = format!(
        "import {{ defineSite }} from 'am-ssr';\nexport default defineSite({{ title: 'Demo', {settings} }});\n"
    );
    for (path, content) in [("site.config.ts", settings.as_str())].iter().chain(files) {
        save(app, &id, path, content).await;
    }
    id
}

/// Saves a file of this website.
async fn save(app: &Arc<App>, id: &str, path: &str, content: &str) {
    let file = doc! { "website": id, "path": path, "content": content };
    let saved = panel_ok(app, Name::SaveFile, "owner", file).await;
    assert_eq!(saved.get("error"), Some(&Bson::Null), "{path} : {saved}");
    assert_eq!(saved.get_array("problems").map_or(0, Vec::len), 0, "{path} : {saved}");
}

/// What a page says of the stock, and whether it was kept.
fn said(response: &Response) -> (u16, String, Option<&str>) {
    let page = text(response);
    let stock = page.split("stock [").nth(1).and_then(|rest| rest.split(']').next()).unwrap_or_default().to_owned();
    (response.status, stock, header(response, "x-am-cache"))
}

const FETCHES: &str = "data: { fetch: ['127.0.0.1'] }";

/// A page is made while what it shows changes, and the code which changed it drops the pages which show it : the page which
/// was being made holds what was there before. Who opens it next reads what is there now.
#[test]
fn a_page_which_was_being_made_when_its_tag_was_dropped_is_not_kept() {
    crate::testing::on_a_worker_stack(async || {
        let Some((app, _root)) = crate::testing::installation("ssr_kept_race").await else { return };
        let stock = Stock::start("one").await;
        let page = page_of(stock.port, "{ maxAge: 600, scope: 'public', tags: ['stock'] }");
        let id = website(&app, FETCHES, &[("pages/stock.tsx", &page), ("pages/api/changed.ts", DROPS)]).await;
        let (mut first, mut second) = (Browser::new(&app), Browser::new(&app));
        for (tag, now) in [("stock", "two"), ("another", "one")] {
            app.ssr.pages.revalidate(&id, &["stock".to_owned()]);
            stock.say("one");
            stock.hold();
            let asked = stock.asked.load(Ordering::SeqCst);
            let (made, ()) = tokio::join!(first.get("/ssr/owner/demo/stock"), async {
                stock.was_asked(asked + 1).await;
                stock.say("two");
                let dropped = second.get(&format!("/ssr/owner/demo/api/changed?tag={tag}")).await;
                assert_eq!(dropped.status, 200, "{}", text(&dropped));
                stock.give();
            });
            assert_eq!(said(&made).1, "one", "{tag} : {}", text(&made));
            let next = second.get("/ssr/owner/demo/stock").await;
            assert_eq!(said(&next).1, now, "{tag} : {:?}", said(&next));
        }
    });
}

/// A page which is too old is sent once more while one request makes it anew. When that fails, the next request tries again : a
/// page never stays old because what it shows could not be read once. When the page is not there any more, nobody is shown the
/// one of before.
#[test]
fn a_page_which_could_not_be_made_anew_is_made_anew_by_the_next_who_asks() {
    crate::testing::on_a_worker_stack(async || {
        let Some((app, _root)) = crate::testing::installation("ssr_kept_failure").await else { return };
        let stock = Stock::start("one").await;
        let page = page_of(stock.port, "{ maxAge: 1, staleWhileRevalidate: 600, scope: 'public', tags: ['stock'] }");
        website(&app, FETCHES, &[("pages/stock.tsx", &page)]).await;
        let mut visitor = Browser::new(&app);
        let mut open = async || {
            let answer = visitor.get("/ssr/owner/demo/stock").await;
            let (status, says, kept) = said(&answer);
            (status, says, kept.map(str::to_owned))
        };
        let too_old = async || tokio::time::sleep(Duration::from_millis(1_100)).await;
        let is = |said: (u16, String, Option<String>), wanted: (u16, &str, Option<&str>), says: &str| {
            assert_eq!((said.0, said.1.as_str(), said.2.as_deref()), wanted, "{says}");
        };
        is(open().await, (200, "one", Some("MISS")), "the first visitor");
        is(open().await, (200, "one", Some("HIT")), "the second one");
        too_old().await;
        stock.say("two");
        stock.status.store(503, Ordering::SeqCst);
        // (What it shows can not be read : the one of before is better than an error.)
        is(open().await, (200, "one", Some("HIT")), "what it shows can not be read");
        stock.status.store(200, Ordering::SeqCst);
        is(open().await, (200, "two", Some("MISS")), "it can be read again");
        is(open().await, (200, "two", Some("HIT")), "the page which was made anew");
        too_old().await;
        stock.status.store(404, Ordering::SeqCst);
        is(open().await, (404, "", None), "the page is not there any more");
        is(open().await, (404, "", None), "nor for the next one");
    });
}

/// The code of a page runs on one server, and the visitors of the others read what it changed too.
#[test]
fn a_tag_is_dropped_on_every_server() {
    crate::testing::on_a_worker_stack(async || {
        let name = "ssr_kept_servers";
        let settings = [("am__uniqueServerId", "one")];
        let Some((app, _root)) = crate::testing::installation_with(name, &settings).await else { return };
        let (other, _other_root) = crate::testing::another_server(&app, &[("am__uniqueServerId", "two")]).await;
        // (The pages which are kept go with a flush of another test, which every server on this Redis hears.)
        let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
        let redis = std::env::var("AM_TEST_REDIS").expect("a Redis");
        let (host, port) = redis.split_once(':').expect("a host and a port");
        let mut hear = Vec::new();
        for server in [&app, &other] {
            let client = am_meta::events::client(host, port.parse().expect("a port"), "").expect("a client");
            let cache = Arc::clone(server.meta.cache());
            let own = server.settings.identity.unique_process_id.clone();
            cache.set_enabled(false);
            hear.push(tokio::spawn(am_meta::events::listen(client, Arc::clone(&cache), own)));
            while !cache.is_enabled() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }
        let stock = Stock::start("one").await;
        let page = page_of(stock.port, "{ maxAge: 600, scope: 'public', tags: ['stock'] }");
        website(&app, FETCHES, &[("pages/stock.tsx", &page), ("pages/api/changed.ts", DROPS)]).await;
        let (mut here, mut there) = (Browser::new(&app), Browser::new(&other));
        // (The other server hears a moment later of the website, and of what is dropped.)
        let says = async |browser: &mut Browser<'_>, wanted: (&str, &str), what: &str| {
            let mut last = None;
            for _ in 0..200 {
                let answer = browser.get("/ssr/owner/demo/stock").await;
                let (status, stock, kept) = said(&answer);
                if (status, stock.as_str(), kept) == (200, wanted.0, Some(wanted.1)) {
                    return;
                }
                last = Some((status, stock, kept.map(str::to_owned)));
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!("{what} : {last:?}, not {wanted:?}");
        };
        for browser in [&mut here, &mut there] {
            says(browser, ("one", "HIT"), "both servers keep the page").await;
        }
        stock.say("two");
        assert_eq!(here.get("/ssr/owner/demo/api/changed?tag=another").await.status, 200);
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(
            said(&there.get("/ssr/owner/demo/stock").await),
            (200, "one".to_owned(), Some("HIT")),
            "another tag"
        );
        assert_eq!(here.get("/ssr/owner/demo/api/changed?tag=stock").await.status, 200);
        assert_eq!(said(&here.get("/ssr/owner/demo/stock").await), (200, "two".to_owned(), Some("MISS")));
        says(&mut there, ("two", "HIT"), "the other server").await;
        // What a server told is not done twice there : the page which was made since is kept.
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(said(&here.get("/ssr/owner/demo/stock").await), (200, "two".to_owned(), Some("HIT")));

        // This server can not reach the others for a while. They are told once it can, whatever the tags were.
        app.meta.cache().set_enabled(false);
        stock.say("three");
        let began = Instant::now();
        assert_eq!(here.get("/ssr/owner/demo/api/changed?tag=stock").await.status, 200);
        assert!(began.elapsed() < Duration::from_secs(2), "nobody waits for a Redis which is away");
        app.ssr.tell_untold(&app).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(said(&there.get("/ssr/owner/demo/stock").await), (200, "two".to_owned(), Some("HIT")), "still away");
        app.meta.cache().set_enabled(true);
        app.ssr.tell_untold(&app).await;
        says(&mut there, ("three", "HIT"), "what the other server was not told").await;
        app.ssr.tell_untold(&app).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(
            said(&there.get("/ssr/owner/demo/stock").await),
            (200, "three".to_owned(), Some("HIT")),
            "told once"
        );
        // Everything is dropped (a person asked for it, or the events of the others could not be heard for a while).
        stock.say("four");
        other.meta.cache().invalidate_all();
        says(&mut there, ("four", "HIT"), "everything was dropped").await;
        hear.iter().for_each(tokio::task::JoinHandle::abort);
    });
}

/// A page which names the parts of its query which make another page (`query: ['page', 'tag']`) is asked by them, however they
/// are written.
#[test]
fn a_page_of_a_query_is_kept_for_that_query() {
    crate::testing::on_a_worker_stack(async || {
        let Some((app, _root)) = crate::testing::installation("ssr_kept_query").await else { return };
        let stock = Stock::start("one").await;
        let page = page_of(stock.port, "{ maxAge: 600, scope: 'public', query: ['page', 'tag'] }");
        website(&app, FETCHES, &[("pages/stock.tsx", &page)]).await;
        let mut visitor = Browser::new(&app);
        for (query, shows, is_kept) in [
            ("p%61ge=2", "page [2] tags []", false),
            ("", "page [first] tags []", false),
            // (Written in another way it is asked once more. It is never the page of another query.)
            ("page=2", "page [2] tags []", false),
            ("page=2&from=a", "page [2] tags []", true),
            ("tag=a&tag=b", "page [first] tags [a+b]", false),
            ("tag=b&tag=a", "page [first] tags [b+a]", false),
            ("tag=a&page=2&tag=b", "page [2] tags [a+b]", false),
            ("page=2&tag=a&tag=b", "page [2] tags [a+b]", true),
        ] {
            let answer = visitor.get(&format!("/ssr/owner/demo/stock?{query}")).await;
            assert!(text(&answer).contains(shows), "{query} : {}", text(&answer));
            let wanted = if is_kept { "HIT" } else { "MISS" };
            assert_eq!(header(&answer, "x-am-cache"), Some(wanted), "{query}");
        }
    });
}

/// An endpoint which signs a visitor in, and one which signs it out.
pub(super) const SIGNS_IN: &str = "import type { PageContext } from 'am-ssr';\nexport async function GET(ctx: PageContext) { await ctx.auth.login({ provider: String(ctx.query.provider), username: String(ctx.query.name), password: 'a password' }); return { is: 'in' }; }\n";
const SIGNS_OUT: &str = "import type { PageContext } from 'am-ssr';\nexport async function GET(ctx: PageContext) { await ctx.auth.logout(); return { is: 'out' }; }\n";
/// Its visitors are the people of two tables.
pub(super) const PEOPLE: &str =
    "auth: { providers: ['customers', 'staff'], loginPath: '/in' }, data: { fetch: ['127.0.0.1'] }";

/// Two tables of people in a MongoDB of their own, `customers` with ann and `staff` with bob, each the first of its table, and
/// the providers they sign in with.
pub(super) async fn people(app: &Arc<App>, name: &str) -> mongodb::Database {
    let server = std::env::var("AM_TEST_MONGODB").expect("a MongoDB");
    let owner = app.find_one(collection::USERS, doc! { "apiPath": "owner" }).await.expect("read").expect("the owner");
    let owner = owner.get_object_id("_id").expect("an id");
    let database = format!("am_{name}_{}", std::process::id());
    let rows = crate::testing::mongodb_of_instances().await.database(&database);
    rows.drop().await.expect("it starts empty");
    let store = async |collection: &str, document: Document| {
        app.meta.database().collection::<Document>(collection).insert_one(document).await.expect("stored");
        app.meta.cache().invalidate(collection);
    };
    let keys = am_crypto::fixed_iv::encrypt("{}", crate::testing::DB_KEY).expect("a key");
    let secret = doc! { "user": owner, "name": "Default", "isDefault": true, "active": true, "keys": keys };
    store(collection::SECRETS, secret).await;
    let instance = doc! {
        "user": owner, "active": true, "name": "mongo", "type": "MONGO_DB", "connectionStringForTesting": server,
    };
    store(collection::INSTANCES, instance).await;
    for (table, name) in [("customers", "ann"), ("staff", "bob")] {
        let text = doc! { "__type": "string" };
        let schema = doc! {
            "user": owner, "active": true, "instanceName": "mongo", "databaseName": &database, "collectionName": table,
            "properties": {
                "_id": { "__type": "number", "isPrimaryKey": true }, "id": { "__type": "number" }, "email": text.clone(),
                "password": text.clone(), "groups": [text],
            },
            "calculated": { "primaryKey": "_id" },
        };
        store(collection::SCHEMAS, schema).await;
        let provider = doc! {
            "user": owner, "active": true, "name": table, "generatorType": "DB_TOKEN_GENERATOR", "instance": "mongo",
            "database": &database, "collection": table, "usernameColumn": "email", "passwordColumn": "password",
            "groupsColumn": "groups", "expiresInSeconds": 3600,
        };
        store(collection::AUTH_PROVIDERS, provider).await;
        let row = doc! {
            "_id": 1, "id": 1, "email": format!("{name}@example.com"), "password": "a password", "groups": ["all"],
        };
        rows.collection::<Document>(table).insert_one(row).await.expect("a user");
    }
    rows
}

/// Signs somebody of these tables in.
pub(super) async fn sign_in(browser: &mut Browser<'_>, provider: &str, name: &str) {
    let signed_in = browser.get(&format!("/ssr/owner/demo/api/in?provider={provider}&name={name}@example.com")).await;
    assert_eq!(signed_in.status, 200, "{name} : {}", text(&signed_in));
}

/// A page of a visitor : who it is, and the stock.
fn page_of_a_visitor(port: u16, cache: &str) -> String {
    format!(
        "import type {{ PageContext }} from 'am-ssr';\nexport const config = {{ access: 'authenticated', cache: {cache} }};\nexport async function loader(ctx: PageContext) {{\n    const answer = await ctx.fetch('http://127.0.0.1:{port}/');\n    return {{ name: ctx.user!.email, groups: ctx.user!.groups, said: answer.body }};\n}}\nexport default function Mine({{ data }}: {{ data: {{ name: string, groups: string[], said: string }} }}) {{\n    return <p>stock [{{data.name}} {{data.groups.join('+')}} {{data.said}}]</p>;\n}}\n"
    )
}

/// A page kept for each visitor (`scope: 'user'`) is for that one : the first user of one table is not the first user of
/// another.
#[test]
fn a_page_of_a_visitor_is_kept_for_no_other_one() {
    crate::testing::on_a_worker_stack(async || {
        let Some((app, _root)) = crate::testing::installation("ssr_kept_visitor").await else { return };
        let stock = Stock::start("one").await;
        let mine = page_of_a_visitor(stock.port, "{ maxAge: 600, scope: 'user' }");
        website(&app, PEOPLE, &[("pages/mine.tsx", &mine), ("pages/api/in.ts", SIGNS_IN)]).await;
        let rows = people(&app, "ssr_kept_visitor").await;
        let (mut ann, mut bob, mut ann_again) = (Browser::new(&app), Browser::new(&app), Browser::new(&app));
        sign_in(&mut ann, "customers", "ann").await;
        sign_in(&mut bob, "staff", "bob").await;
        sign_in(&mut ann_again, "customers", "ann").await;
        let of = async |browser: &mut Browser<'_>| {
            let answer = browser.get("/ssr/owner/demo/mine").await;
            let (status, says, kept) = said(&answer);
            assert_eq!(status, 200, "{}", text(&answer));
            (says, kept == Some("HIT"))
        };
        assert_eq!(of(&mut ann).await, ("ann@example.com all one".to_owned(), false));
        assert_eq!(of(&mut bob).await, ("bob@example.com all one".to_owned(), false), "the page of ann is not for bob");
        assert_eq!(of(&mut ann).await, ("ann@example.com all one".to_owned(), true));
        assert_eq!(of(&mut ann_again).await, ("ann@example.com all one".to_owned(), true), "ann, on another device");
        // Ann leaves the group : what a page shows its members is not for her any more.
        let changed = doc! { "$set": { "groups": ["few"] } };
        rows.collection::<Document>("customers").update_one(doc! { "_id": 1 }, changed).await.expect("changed");
        app.db_tokens.clear();
        assert_eq!(of(&mut ann).await, ("ann@example.com few one".to_owned(), false));
        rows.drop().await.expect("removed");
    });
}

/// What a browser keeps by itself : an answer for as long as it says it is fresh (`max-age`, less the `age` it came with), and
/// for the cookies it was asked with when it says that it goes by them (`vary: cookie`).
struct Keeping<'a> {
    browser: Browser<'a>,
    kept: HashMap<String, (String, Instant, Duration, Response)>,
}

impl<'a> Keeping<'a> {
    fn new(app: &'a Arc<App>) -> Self {
        Self { browser: Browser::new(app), kept: HashMap::new() }
    }

    /// The page of an address, and whether the server was asked for it.
    async fn open(&mut self, address: &str) -> (Response, bool) {
        let cookies = self.browser.cookies();
        if let Some((with, at, fresh, answer)) = self.kept.get(address)
            && at.elapsed() < *fresh
            && (*with == cookies || !header(answer, "vary").is_some_and(|vary| vary.contains("cookie")))
        {
            return (answer.clone(), false);
        }
        let answer = self.browser.get(address).await;
        let seconds = |name: &str, after: &str| -> Option<u64> {
            header(&answer, name)?.split(after).last()?.split(',').next()?.trim().parse().ok()
        };
        let most = seconds("cache-control", "max-age=").unwrap_or_default();
        let fresh = Duration::from_secs(most.saturating_sub(seconds("age", " ").unwrap_or_default()));
        self.kept.insert(address.to_owned(), (cookies, Instant::now(), fresh, answer.clone()));
        (answer, true)
    }
}

/// Browsers keep the page of a visitor too (`private, max-age=…`). It is not for who signs in there next, and what the visitor
/// just did is in it.
#[test]
fn a_browser_shows_its_visitor_what_is_there_now() {
    crate::testing::on_a_worker_stack(async || {
        let Some((app, _root)) = crate::testing::installation("ssr_kept_browser").await else { return };
        let stock = Stock::start("one").await;
        let mine = page_of_a_visitor(stock.port, "{ maxAge: 600, scope: 'user', tags: ['stock'] }");
        let files = [
            ("pages/mine.tsx", mine.as_str()),
            ("pages/api/in.ts", SIGNS_IN),
            ("pages/api/out.ts", SIGNS_OUT),
            ("pages/api/changed.ts", DROPS),
        ];
        website(&app, PEOPLE, &files).await;
        let rows = people(&app, "ssr_kept_browser").await;
        let mut browser = Keeping::new(&app);
        let of = async |browser: &mut Keeping<'_>| {
            let (answer, was_asked) = browser.open("/ssr/owner/demo/mine").await;
            assert_eq!(answer.status, 200, "{}", text(&answer));
            (said(&answer).1, was_asked)
        };
        sign_in(&mut browser.browser, "customers", "ann").await;
        assert_eq!(of(&mut browser).await, ("ann@example.com all one".to_owned(), true));
        for _ in 0..3 {
            assert_eq!(of(&mut browser).await, ("ann@example.com all one".to_owned(), false), "the browser has it");
        }
        // Another visitor changes what it shows : the browser of ann hears nothing of it, its page goes by its time.
        let mut another = Browser::new(&app);
        sign_in(&mut another, "staff", "bob").await;
        stock.say("two");
        assert_eq!(another.get("/ssr/owner/demo/api/changed?tag=stock").await.status, 200);
        assert_eq!(of(&mut browser).await, ("ann@example.com all one".to_owned(), false));
        // Ann does : what she opens next shows it.
        let dropped = browser.browser.get("/ssr/owner/demo/api/changed?tag=stock").await;
        assert_eq!(dropped.status, 200);
        assert!(header(&dropped, "set-cookie").is_some_and(|set| set.starts_with("am_d_demo=")), "{dropped:?}");
        assert_eq!(of(&mut browser).await, ("ann@example.com all two".to_owned(), true));
        assert_eq!(of(&mut browser).await, ("ann@example.com all two".to_owned(), false));
        // She signs out, and bob signs in on the same machine.
        assert_eq!(browser.browser.get("/ssr/owner/demo/api/out").await.status, 200);
        sign_in(&mut browser.browser, "staff", "bob").await;
        assert_eq!(of(&mut browser).await, ("bob@example.com all two".to_owned(), true));
        // Nothing is kept by the browser of a visitor who is not signed in : it needs no cookie for it.
        let mut nobody = Browser::new(&app);
        let dropped = nobody.get("/ssr/owner/demo/api/changed?tag=stock").await;
        assert!(!nobody.cookies().contains("am_d_demo"), "{dropped:?}");
        rows.drop().await.expect("removed");
    });
}

/// A session can hold a token which names no visitor to the pages (the one of a user of Supabase, or one whose user can not be
/// read right now). The calls of a page carry it all the same, so what is made for this visitor is not for everybody.
#[test]
fn a_page_made_with_the_tokens_of_a_visitor_is_not_kept_for_everyone() {
    crate::testing::on_a_worker_stack(async || {
        const SECRET: &str = "a-jwt-secret-of-the-project-with-enough-letters";
        let settings = [("am__secretsFromEnvironment", "SB_*"), ("SB_JWT_SECRET", SECRET)];
        let found = crate::testing::installation_with("ssr_kept_nameless", &settings).await;
        let Some((app, _root)) = found else { return };
        let stock = Stock::start("one").await;
        let page = page_of(stock.port, "{ maxAge: 600, scope: 'public' }");
        let signs_in = "import type { PageContext } from 'am-ssr';\nexport async function GET(ctx: PageContext) { await (ctx.auth as any).setToken('supabase', String(ctx.query.token)); return { is: 'in' }; }\n";
        let config = "auth: { providers: ['project'] }, data: { fetch: ['127.0.0.1'] }";
        let id = website(&app, config, &[("pages/stock.tsx", &page), ("pages/api/in.ts", signs_in)]).await;
        let owner =
            app.find_one(collection::USERS, doc! { "apiPath": "owner" }).await.expect("read").expect("the owner");
        let provider = doc! {
            "user": owner.get_object_id("_id").expect("an id"), "active": true, "name": "project",
            "generatorType": "SUPABASE", "secretName": "SB_JWT_SECRET",
        };
        let providers = app.meta.database().collection::<Document>(collection::AUTH_PROVIDERS);
        providers.insert_one(provider).await.expect("stored");
        app.meta.cache().invalidate(collection::AUTH_PROVIDERS);
        let claims = serde_json::json!({ "sub": "u1", "role": "authenticated", "exp": 4_000_000_000_u64 });
        let token = am_crypto::jws::sign_hs256(claims.as_object().expect("claims"), SECRET.as_bytes());
        let mut ann = Browser::new(&app);
        let signed_in = ann.get(&format!("/ssr/owner/demo/api/in?token={token}")).await;
        assert_eq!(text(&signed_in), r#"{"is":"in"}"#);
        for says in ["one", "two"] {
            stock.say(says);
            assert_eq!(said(&ann.get("/ssr/owner/demo/stock").await), (200, says.to_owned(), None));
            assert!(ann.cookies().contains("am_s_demo="), "she is still signed in : {}", ann.cookies());
        }
        let mut nobody = Browser::new(&app);
        for kept in ["MISS", "HIT"] {
            assert_eq!(said(&nobody.get("/ssr/owner/demo/stock").await), (200, "two".to_owned(), Some(kept)));
        }
        stock.say("three");
        assert_eq!(said(&ann.get("/ssr/owner/demo/stock").await), (200, "three".to_owned(), None));
        // And a page for each visitor is kept for nobody when nothing says who it is.
        let mine = page.replace("scope: 'public'", "scope: 'user'");
        save(&app, &id, "pages/stock.tsx", &mine).await;
        for says in ["four", "five"] {
            stock.say(says);
            assert_eq!(said(&ann.get("/ssr/owner/demo/stock").await), (200, says.to_owned(), None));
        }
    });
}

/// The code of a page can sign somebody in and out again while it is made. Its session says nothing of it then, and what it
/// read meanwhile is for this request alone.
#[test]
fn a_page_which_signs_somebody_in_is_kept_for_nobody() {
    crate::testing::on_a_worker_stack(async || {
        let Some((app, _root)) = crate::testing::installation("ssr_kept_signs_in").await else { return };
        let page = "import type { PageContext } from 'am-ssr';\nexport const config = { cache: { maxAge: 600, scope: 'public', query: ['page'] } };\nexport async function loader(ctx: PageContext) {\n    await ctx.auth.login({ provider: String(ctx.query.provider), username: String(ctx.query.name), password: 'a password' });\n    const name = ctx.user!.email;\n    await ctx.auth.logout();\n    return { name };\n}\nexport default function Who({ data }: { data: { name: string } }) {\n    return <p>stock [{data.name}]</p>;\n}\n";
        website(&app, PEOPLE, &[("pages/who.tsx", page)]).await;
        let rows = people(&app, "ssr_kept_signs_in").await;
        for (provider, name) in [("customers", "ann"), ("staff", "bob"), ("customers", "ann")] {
            let address = format!("/ssr/owner/demo/who?provider={provider}&name={name}@example.com");
            let answer = Browser::new(&app).get(&address).await;
            let (status, says, kept) = said(&answer);
            assert_eq!((status, says), (200, format!("{name}@example.com")), "{}", text(&answer));
            assert_ne!(kept, Some("HIT"), "{name}");
        }
        rows.drop().await.expect("removed");
    });
}

/// An answer which anybody on the way may keep says how old it is, and holds nothing of who it was made for. And an endpoint
/// which answers `HEAD` itself answers a `GET` with something else.
#[test]
fn an_answer_for_everybody_says_its_age_and_no_secret() {
    crate::testing::on_a_worker_stack(async || {
        let Some((app, _root)) = crate::testing::installation("ssr_kept_public").await else { return };
        let list = "import type { PageContext } from 'am-ssr';\nexport const config = { cache: { maxAge: 600, scope: 'public' } };\nexport function GET(ctx: PageContext) { return { rows: ['a', 'b'] }; }\nexport function HEAD(ctx: PageContext) { ctx.setHeader('x-rows', '2'); return ctx.text(''); }\n";
        let own = "import type { PageContext } from 'am-ssr';\nexport function GET(ctx: PageContext) { ctx.setHeader('cache-control', 'public, max-age=60'); return { rows: [] }; }\n";
        let page = "export const config = { cache: { maxAge: 600, scope: 'public' } };\nexport default function Home() { return <form method=\"post\"><button>Send</button></form>; }\n";
        let files = [("pages/api/list.ts", list), ("pages/api/own.ts", own), ("pages/form.tsx", page)];
        website(&app, FETCHES, &files).await;
        for wanted in ["MISS", "HIT"] {
            let asked = Browser::new(&app).send("HEAD", "/ssr/owner/demo/api/list", Bson::Undefined, &[]).await;
            assert_eq!((header(&asked, "x-rows"), header(&asked, "x-am-cache")), (Some("2"), Some(wanted)));
        }
        for (wanted, age) in [("MISS", None), ("HIT", Some("1"))] {
            let mut browser = Browser::new(&app);
            let answer = browser.get("/ssr/owner/demo/api/list").await;
            assert_eq!(text(&answer), r#"{"rows":["a","b"]}"#, "{answer:?}");
            assert_eq!(header(&answer, "x-am-cache"), Some(wanted));
            assert_eq!(header(&answer, "cache-control"), Some("public, max-age=600, stale-while-revalidate=0"));
            assert_eq!(header(&answer, "age"), age);
            assert_eq!(header(&answer, "set-cookie"), None, "{answer:?}");
            tokio::time::sleep(Duration::from_millis(1_050)).await;
        }
        assert_eq!(header(&Browser::new(&app).get("/ssr/owner/demo/api/own").await, "set-cookie"), None);
        // A page holds the token of its forms : its visitor gets the secret, from a kept page too.
        for wanted in ["MISS", "HIT"] {
            let mut browser = Browser::new(&app);
            let page = browser.get("/ssr/owner/demo/form").await;
            assert_eq!((header(&page, "x-am-cache"), header(&page, "age")), (Some(wanted), None));
            assert!(browser.cookies().starts_with("am_c_demo="), "{page:?}");
        }
    });
}

/// A kept page comes with the policy it was made with : what its page chose of the libraries, or the one its page wrote.
#[test]
fn a_kept_page_has_the_policy_it_was_made_with() {
    crate::testing::on_a_worker_stack(async || {
        let Some((app, _root)) = crate::testing::installation("ssr_kept_policy").await else { return };
        let page = |more: &str, code: &str| {
            format!(
                "import type {{ PageContext }} from 'am-ssr';\nexport const config = {{ cache: {{ maxAge: 600, scope: 'public' }}{more} }};\nexport function loader(ctx: PageContext) {{ {code} return {{}}; }}\nexport default function Page() {{ return <p>a page</p>; }}\n"
            )
        };
        let libraries =
            r#"{ "libraries": [{ "url": "https://libraries.example/one.js", "type": "js", "enabled": true }] }"#;
        let (all, none) = (page("", ""), page(", libraries: []", ""));
        let own = page("", "ctx.setHeader('content-security-policy', \"default-src 'none'\");");
        let files = [
            ("libraries.json", libraries),
            ("pages/all.tsx", all.as_str()),
            ("pages/none.tsx", none.as_str()),
            ("pages/own.tsx", own.as_str()),
        ];
        let policies = async |path: &str| {
            let mut policies = Vec::new();
            for wanted in ["MISS", "HIT"] {
                let answer = Browser::new(&app).get(&format!("/ssr/owner/demo/{path}")).await;
                assert_eq!(header(&answer, "x-am-cache"), Some(wanted), "{path} : {}", text(&answer));
                let said: Vec<_> =
                    answer.headers.iter().filter(|(name, _)| name == "content-security-policy").collect();
                assert!(said.len() < 2, "{path} : {said:?}");
                policies.push(said.first().map(|(_, policy)| policy.clone()));
            }
            assert_eq!(policies[0], policies[1], "{path}");
            policies.remove(0)
        };
        let id = website(&app, FETCHES, &files).await;
        assert!(policies("all").await.is_some_and(|policy| policy.contains("libraries.example")));
        assert!(policies("none").await.is_some_and(|policy| !policy.contains("libraries.example")));
        // The website leaves the policy to its pages.
        let settings = "import { defineSite } from 'am-ssr';\nexport default defineSite({ title: 'Demo', security: { csp: 'off' } });\n";
        save(&app, &id, "site.config.ts", settings).await;
        assert_eq!(policies("all").await, None);
        assert_eq!(policies("own").await.as_deref(), Some("default-src 'none'"));
    });
}

/// `ctx.cache.getOrSet` makes what it does not find. When the key is set or removed meanwhile, what it made can be what was
/// there before, and it is not kept.
#[test]
fn a_value_which_a_write_overtook_is_not_kept() {
    crate::testing::on_a_worker_stack(async || {
        let Some((app, _root)) = crate::testing::installation("ssr_kept_values").await else { return };
        let stock = Stock::start("one").await;
        let reads = format!(
            "import type {{ PageContext }} from 'am-ssr';\nexport async function GET(ctx: PageContext) {{\n    return {{ said: await ctx.cache.getOrSet('stock', 600, async () => (await ctx.fetch('http://127.0.0.1:{}/')).body) }};\n}}\n",
            stock.port
        );
        let writes = "import type { PageContext } from 'am-ssr';\nexport async function GET(ctx: PageContext) {\n    if (ctx.query.does === 'remove') await ctx.cache.remove('stock');\n    if (ctx.query.does === 'set') await ctx.cache.set('stock', 'as set', 600);\n    if (ctx.query.does === 'another') await ctx.cache.remove('another');\n    return { is: 'done' };\n}\n";
        website(&app, FETCHES, &[("pages/api/reads.ts", &reads), ("pages/api/writes.ts", writes)]).await;
        let (mut first, mut second) = (Browser::new(&app), Browser::new(&app));
        for (does, then) in [("remove", "two"), ("set", "as set"), ("another", "one"), ("nothing", "one")] {
            assert_eq!(second.get("/ssr/owner/demo/api/writes?does=remove").await.status, 200);
            stock.say("one");
            stock.hold();
            let asked = stock.asked.load(Ordering::SeqCst);
            let (made, ()) = tokio::join!(first.get("/ssr/owner/demo/api/reads"), async {
                stock.was_asked(asked + 1).await;
                stock.say("two");
                assert_eq!(second.get(&format!("/ssr/owner/demo/api/writes?does={does}")).await.status, 200);
                stock.give();
            });
            assert_eq!(text(&made), r#"{"said":"one"}"#, "{does} : who made it has it");
            for _ in 0..2 {
                let next = second.get("/ssr/owner/demo/api/reads").await;
                assert_eq!(text(&next), format!(r#"{{"said":"{then}"}}"#), "{does}");
            }
            let was_kept = usize::from(does == "remove") + 1;
            assert_eq!(stock.asked.load(Ordering::SeqCst), asked + was_kept, "{does} : what is kept is not made again");
        }
    });
}
