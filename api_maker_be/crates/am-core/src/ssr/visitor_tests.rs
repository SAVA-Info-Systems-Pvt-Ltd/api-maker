//! The visitors of the websites while what says who they are can not be read, end to end : a database which is away for a
//! moment signs nobody out. The tests run when `AM_TEST_MONGODB` names a scratch database ; no sandbox is started.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use bson::{Document, doc};

use super::kept_tests::{PEOPLE, SIGNS_IN, people, sign_in, website};
use super::serve::Response;
use super::tests::{Browser, header, text};
use crate::app::{App, collection};

/// A page which needs a visitor, as its settings say, and one as its own check says.
const MINE: &str = "import type { PageContext } from 'am-ssr';\nexport const config = { access: 'authenticated' };\nexport function loader(ctx: PageContext) { return { name: ctx.user!.email }; }\nexport default function Mine({ data }: { data: { name: string } }) { return <p>of [{data.name}]</p>; }\n";
const CHECKED: &str = "import type { PageContext } from 'am-ssr';\nexport const config = { access: { check: (ctx: PageContext) => ctx.user != null } };\nexport function loader(ctx: PageContext) { return { name: ctx.user!.email }; }\nexport default function Checked({ data }: { data: { name: string } }) { return <p>of [{data.name}]</p>; }\n";
/// A page for everybody, which says whom it sees.
const OPEN: &str = "import type { PageContext } from 'am-ssr';\nexport function loader(ctx: PageContext) { return { name: ctx.user ? ctx.user.email : 'nobody' }; }\nexport default function Open({ data }: { data: { name: string } }) { return <p>of [{data.name}]</p>; }\n";
/// An endpoint which needs a visitor, and one which keeps a token the visitor got elsewhere.
const ME: &str = "import type { PageContext } from 'am-ssr';\nexport const config = { access: 'authenticated' };\nexport function GET(ctx: PageContext) { return { name: ctx.user!.email }; }\n";
const TAKES: &str = "import type { PageContext } from 'am-ssr';\nexport async function GET(ctx: PageContext) { await ctx.auth.setToken('custom', String(ctx.query.token)); return { is: 'in' }; }\n";

/// The servers of a table of users which are not there : nothing listens on that port.
const AWAY: [(&str, &str); 4] = [
    ("MONGO_DB", "mongodb://127.0.0.1:1/?serverSelectionTimeoutMS=300&directConnection=true"),
    ("MYSQL_DB", "mysql://root:secret@127.0.0.1:1/store"),
    ("MARIA_DB", "mysql://root:secret@127.0.0.1:1/store"),
    ("POSTGRE_SQL_DB", "postgresql://postgres:secret@127.0.0.1:1/store"),
];

/// The table of the users is on this server from now on, and nothing is remembered of them.
async fn reach(app: &Arc<App>, kind: &str, address: &str) {
    let table = match kind {
        "POSTGRE_SQL_DB" => "public.customers",
        _ => "customers",
    };
    for (stored, name, named, change) in [
        (collection::INSTANCES, "name", "mongo", doc! { "type": kind, "connectionStringForTesting": address }),
        (collection::SCHEMAS, "properties.email.__type", "string", doc! { "collectionName": table }),
        (collection::AUTH_PROVIDERS, "generatorType", "DB_TOKEN_GENERATOR", doc! { "collection": table }),
    ] {
        let documents = app.meta.database().collection::<Document>(stored);
        // (The first one of each is the one of the customers.)
        documents.update_one(doc! { name: named }, doc! { "$set": change }).await.expect("stored");
        app.meta.cache().invalidate(stored);
    }
    app.db_tokens.clear();
}

/// The status of a page, and whom it says it is of.
fn of(response: &Response) -> (u16, String) {
    let page = text(response);
    let name = page.split("of [").nth(1).and_then(|rest| rest.split(']').next()).unwrap_or_default().to_owned();
    (response.status, name)
}

/// The cookie a browser keeps its session in.
fn session(browser: &Browser<'_>) -> Option<String> {
    browser.cookies().split("; ").find(|cookie| cookie.starts_with("am_s_demo=")).map(str::to_owned)
}

/// Every visitor of a website was signed out when the database of its users was away for a moment.
#[test]
fn a_visitor_stays_signed_in_while_the_table_of_its_user_can_not_be_read() {
    crate::testing::on_a_worker_stack(async || {
        let Some((app, _root)) = crate::testing::installation("ssr_visitor_away").await else { return };
        let files = [
            ("pages/mine.tsx", MINE),
            ("pages/checked.tsx", CHECKED),
            ("pages/open.tsx", OPEN),
            ("pages/api/me.ts", ME),
            ("pages/api/in.ts", SIGNS_IN),
        ];
        let id = website(&app, PEOPLE, &files).await;
        let id = bson::oid::ObjectId::parse_str(&id).expect("an id");
        let rows = people(&app, "ssr_visitor_away").await;
        let there = std::env::var("AM_TEST_MONGODB").expect("a MongoDB");
        let mut ann = Browser::new(&app);
        sign_in(&mut ann, "customers", "ann").await;
        let signed_in = session(&ann);
        assert!(signed_in.is_some(), "{}", ann.cookies());
        for page in ["mine", "checked", "open"] {
            let answer = ann.get(&format!("/ssr/owner/demo/{page}")).await;
            assert_eq!(of(&answer), (200, "ann@example.com".to_owned()), "{page} : {}", text(&answer));
        }
        for (kind, address) in AWAY {
            reach(&app, kind, address).await;
            if kind == "MONGO_DB" {
                // (Its driver waits for half a minute : somebody did, a moment ago.)
                app.ssr.away.waited((id, "db"), "a token", Instant::now());
            }
            // What needs a visitor says that it can not tell, not that she has to sign in.
            for page in ["mine", "checked", "api/me"] {
                let refused = ann.get(&format!("/ssr/owner/demo/{page}")).await;
                assert_eq!(refused.status, 503, "{kind}, {page} : {}", text(&refused));
                assert_eq!(header(&refused, "location"), None, "{kind}, {page}");
            }
            let open = ann.get("/ssr/owner/demo/open").await;
            assert_eq!(of(&open), (200, "nobody".to_owned()), "{kind} : {}", text(&open));
            assert_eq!(session(&ann), signed_in, "{kind} : she is still signed in");
            // Who has no session is asked to sign in, as always.
            let nobody = Browser::new(&app).get("/ssr/owner/demo/mine").await;
            assert_eq!(nobody.status, 302, "{kind} : {}", text(&nobody));
            let asked = header(&nobody, "location").unwrap_or_default().to_owned();
            assert!(asked.contains("/in?next="), "{kind} : {asked}");

            reach(&app, "MONGO_DB", &there).await;
            let back = ann.get("/ssr/owner/demo/mine").await;
            assert_eq!(of(&back), (200, "ann@example.com".to_owned()), "after {kind} : {}", text(&back));
        }
        // A user who is not there any more is no visitor : its token leaves the session.
        rows.collection::<Document>("customers").delete_one(doc! { "_id": 1 }).await.expect("removed");
        app.db_tokens.clear();
        let gone = ann.get("/ssr/owner/demo/mine").await;
        assert_eq!(gone.status, 302, "{}", text(&gone));
        let open = ann.get("/ssr/owner/demo/open").await;
        assert_eq!(of(&open), (200, "nobody".to_owned()), "{}", text(&open));
        assert_eq!(session(&ann), None);
        rows.drop().await.expect("removed");
    });
}

/// A server which takes connections and says nothing is waited for once. The pages after that one go on after a moment, until
/// it is back.
#[test]
fn a_page_does_not_wait_long_for_a_table_which_was_waited_for_in_vain() {
    crate::testing::on_a_worker_stack(async || {
        let Some((app, _root)) = crate::testing::installation("ssr_visitor_silent").await else { return };
        let files = [("pages/mine.tsx", MINE), ("pages/open.tsx", OPEN), ("pages/api/in.ts", SIGNS_IN)];
        let id = website(&app, PEOPLE, &files).await;
        let id = bson::oid::ObjectId::parse_str(&id).expect("an id");
        let rows = people(&app, "ssr_visitor_silent").await;
        let there = std::env::var("AM_TEST_MONGODB").expect("a MongoDB");
        let mut ann = Browser::new(&app);
        sign_in(&mut ann, "customers", "ann").await;

        // It closes its first connections after a while, and none of the later ones.
        let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let address = format!("mysql://root:secret@{}/store", silent.local_addr().expect("its address"));
        let holds = Arc::new(AtomicBool::new(false));
        let says = Arc::clone(&holds);
        let server = tokio::spawn(async move {
            while let Ok((connection, _)) = silent.accept().await {
                let holds = says.load(Ordering::SeqCst);
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(if holds { 600_000 } else { 1_300 })).await;
                    drop(connection);
                });
            }
        });
        reach(&app, "MYSQL_DB", &address).await;
        let waited = ann.get("/ssr/owner/demo/mine").await;
        assert_eq!(waited.status, 503, "{}", text(&waited));
        assert_eq!(format!("{:?}", app.ssr.away), "Away(1)");
        holds.store(true, Ordering::SeqCst);
        let both = async {
            let mine = ann.get("/ssr/owner/demo/mine").await;
            assert_eq!(mine.status, 503, "{}", text(&mine));
            ann.get("/ssr/owner/demo/open").await
        };
        let open = tokio::time::timeout(Duration::from_secs(60), both).await.expect("nobody waits for that server");
        assert_eq!(of(&open), (200, "nobody".to_owned()), "{}", text(&open));

        // It is back : who opens a page is known again, and somebody finds out for everybody that it is waited for again.
        reach(&app, "MONGO_DB", &there).await;
        let back = ann.get("/ssr/owner/demo/mine").await;
        assert_eq!(of(&back), (200, "ann@example.com".to_owned()), "{}", text(&back));
        assert_eq!(format!("{:?}", app.ssr.away), "Away(1)");
        let a_while_ago = Instant::now().checked_sub(Duration::from_secs(6)).expect("this machine runs for longer");
        app.ssr.away.waited((id, "db"), "a token", a_while_ago);
        let back = ann.get("/ssr/owner/demo/mine").await;
        assert_eq!(of(&back), (200, "ann@example.com".to_owned()), "{}", text(&back));
        for _ in 0..100 {
            if format!("{:?}", app.ssr.away) == "Away(0)" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert_eq!(format!("{:?}", app.ssr.away), "Away(0)");
        server.abort();
        rows.drop().await.expect("removed");
    });
}

/// A session can hold a token of more than one kind. One whose user can not be read right now stays, and the others are looked
/// at all the same.
#[test]
fn a_token_which_can_not_be_read_right_now_is_not_in_the_way_of_the_others() {
    crate::testing::on_a_worker_stack(async || {
        // (The code of a provider of the account runs in its sandbox.)
        let here = crate::testing::code_runs_here();
        let Some((app, _root)) = crate::testing::installation_with("ssr_visitor_two", here).await else { return };
        let settings = PEOPLE.replace("'customers'", "'customers', 'own'");
        let files = [("pages/mine.tsx", MINE), ("pages/api/in.ts", SIGNS_IN), ("pages/api/takes.ts", TAKES)];
        website(&app, &settings, &files).await;
        let rows = people(&app, "ssr_visitor_two").await;
        let owner =
            app.find_one(collection::USERS, doc! { "apiPath": "owner" }).await.expect("read").expect("the owner");
        let providers = app.meta.database().collection::<Document>(collection::AUTH_PROVIDERS);
        let checks = |good: &str| {
            format!(
                "async function main(g) {{ if (g.req.body.token !== '{good}') throw new Error('not one of mine'); return {{ id: 'c1', email: 'carl@example.com', groups: ['all'] }}; }}\nmodule.exports = main;\n"
            )
        };
        let own = doc! {
            "user": owner.get_object_id("_id").expect("an id"), "active": true, "name": "own",
            "generatorType": "CUSTOM_TOKEN_GENERATOR", "customTokenValidatorFunJS": checks("good"),
        };
        providers.insert_one(own).await.expect("stored");
        app.meta.cache().invalidate(collection::AUTH_PROVIDERS);

        let there = std::env::var("AM_TEST_MONGODB").expect("a MongoDB");
        let mut both = Browser::new(&app);
        sign_in(&mut both, "customers", "ann").await;
        let taken = both.get("/ssr/owner/demo/api/takes?token=good").await;
        assert_eq!(taken.status, 200, "{}", text(&taken));
        let opened = both.get("/ssr/owner/demo/mine").await;
        assert_eq!(of(&opened), (200, "ann@example.com".to_owned()), "{}", text(&opened));
        let (away, address) = AWAY[1];
        reach(&app, away, address).await;
        let with_both = session(&both);
        let opened = both.get("/ssr/owner/demo/mine").await;
        assert_eq!(of(&opened), (200, "carl@example.com".to_owned()), "{}", text(&opened));
        assert_eq!(session(&both), with_both, "both are still there");
        // The code of the provider takes that token no more : it goes, the other one does not.
        let set = doc! { "$set": { "customTokenValidatorFunJS": checks("better") } };
        providers.update_one(doc! { "name": "own" }, set).await.expect("changed");
        app.meta.cache().invalidate(collection::AUTH_PROVIDERS);
        let refused = both.get("/ssr/owner/demo/mine").await;
        assert_eq!(refused.status, 503, "{}", text(&refused));
        assert!(session(&both).is_some() && session(&both) != with_both, "one of them went");
        reach(&app, "MONGO_DB", &there).await;
        let opened = both.get("/ssr/owner/demo/mine").await;
        assert_eq!(of(&opened), (200, "ann@example.com".to_owned()), "{}", text(&opened));

        // Code which reads its users somewhere says so when that is away. Whatever else it throws refuses the token.
        let mut carl = Browser::new(&app);
        let taken = carl.get("/ssr/owner/demo/api/takes?token=better").await;
        assert_eq!(taken.status, 200, "{}", text(&taken));
        let signed_in = session(&carl);
        for (code, status) in [("503", 503), ("500", 302)] {
            let throws = format!(
                "async function main(g) {{ throw [{{ code: {code}, message: 'no' }}]; }}\nmodule.exports = main;\n"
            );
            let set = doc! { "$set": { "customTokenValidatorFunJS": throws } };
            providers.update_one(doc! { "name": "own" }, set).await.expect("changed");
            app.meta.cache().invalidate(collection::AUTH_PROVIDERS);
            let refused = carl.get("/ssr/owner/demo/mine").await;
            assert_eq!(refused.status, status, "{code} : {}", text(&refused));
            assert_eq!(session(&carl), signed_in, "{code}");
        }
        app.sandboxes.remove_account(&owner.get_object_id("_id").expect("an id").to_hex()).await;
        rows.drop().await.expect("removed");
    });
}

/// A token of AWS, Google or Azure is checked with the keys its issuer publishes. Without them nothing is known of it.
#[tokio::test]
async fn a_token_is_not_judged_without_the_keys_of_its_issuer() {
    let Some((app, _root)) = crate::testing::installation("ssr_visitor_keys").await else { return };
    let account = Arc::new(doc! { "_id": bson::oid::ObjectId::new(), "apiPath": "owner" });
    // (The address of the keys starts with the region : this one is a port of this machine nothing listens on.)
    let pool = |name: &str, region: &str, token_use: &str| {
        doc! {
            "user": account.get_object_id("_id").expect("an id"), "active": true, "name": name, "generatorType": "AWS",
            "region": region, "cognitoUserPoolId": "pool", "tokenUse": token_use,
        }
    };
    let providers = app.meta.database().collection::<Document>(collection::AUTH_PROVIDERS);
    let made = [pool("away", "x@127.0.0.1:1/", "id"), pool("wrong", "us-east-1", "both")];
    providers.insert_many(made).await.expect("stored");
    app.meta.cache().invalidate(collection::AUTH_PROVIDERS);
    let visitor = async |names: &[&str]| {
        let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        let token = "eyJhbGciOiJSUzI1NiJ9.e30.e30";
        crate::instance::providers::visitor(&app, Arc::clone(&account), None, &names, "aws", token).await
    };
    for names in [&["away"][..], &["wrong", "away"], &["away", "wrong"]] {
        let said = visitor(names).await;
        assert!(said.is_err(), "{names:?} : {said:?}");
    }
    // A provider which refuses the token by itself needs no key for it.
    assert_eq!(visitor(&["wrong"]).await, Ok(None));
}
