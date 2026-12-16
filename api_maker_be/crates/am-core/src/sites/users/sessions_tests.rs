//! The sessions of the panel, on a store of their own (the embedded store, or the scratch MongoDB `AM_TEST_STORE`
//! names) : a sign in starts one which its tokens name, a refresh renews it, the page lists what the asker sees, and a
//! session which ends refuses its tokens at once, before they run out.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use bson::{Bson, Document, doc};

use super::*;
use crate::app::App;
use crate::request::ApiRequest;
use crate::sites::PersonRefused;
use crate::sites::users::{self, Name};
use crate::testing::{DB_KEY, app_on_store_with, person};
use crate::ws::server::tests::{client_for, connect, disconnect};
use crate::ws::server::{Client, Kind};

const CHROME_MAC: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const CHROME_MAC_OLDER: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36";
const FIREFOX_WINDOWS: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:133.0) Gecko/20100101 Firefox/133.0";
const SAFARI_IPHONE: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_4 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.4 Mobile/15E148 Safari/604.1";

/// The access token of the server of a test.
const ACCESS_TOKEN: &str = "abcd_6666666666";

/// A store of the test's own, with a key of the right length for the passwords.
async fn store(name: &str) -> (Arc<App>, tempfile::TempDir) {
    let more = [("am__passDBEncryptDecrypt", DB_KEY), ("--ACCESS_TOKEN", ACCESS_TOKEN)];
    app_on_store_with(name, &more).await.expect("a store")
}

/// A request of a browser : its `user-agent` and its address, inside the encrypted channel of the panel.
fn from(agent: &str, address: &str) -> ApiRequest {
    ApiRequest {
        method: "POST".to_owned(),
        headers: doc! { "user-agent": agent },
        remote_ip: address.to_owned(),
        secure: true,
        ..ApiRequest::default()
    }
}

/// A request of the page with a body.
fn asking(body: Document) -> ApiRequest {
    ApiRequest { method: "POST".to_owned(), body: Bson::Document(body), secure: true, ..ApiRequest::default() }
}

/// What a sign in gave.
struct Signed {
    access: String,
    refresh: String,
    session: String,
}

/// The person as the store keeps them, their password with them : what a sign in is handed.
async fn kept_person(app: &App, person: &Document) -> Document {
    let id = Bson::String(person.get_str("_id").expect("an id").to_owned());
    users::user_by_id_from_database(app, &id, true).await.expect("read").expect("the person")
}

/// A sign in of a person whose password was right, from a browser somewhere.
async fn signs_in(app: &App, person: &Document, agent: &str, address: &str) -> Signed {
    let kept = kept_person(app, person).await;
    let answer = users::signed_in_from(app, &kept, &from(agent, address), PASSWORD, false).await.expect("signed in");
    let text = |key: &str| answer.get_str(key).unwrap_or_else(|_| panic!("{key} in {answer}")).to_owned();
    Signed { access: text("accessToken"), refresh: text("refreshToken"), session: text(CLAIM) }
}

/// What the token of a sign in says, as the routes of the panel are handed it.
async fn claims(app: &App, access: &str) -> Document {
    crate::sites::person_of_token(app, access).await.expect("a token which stands")
}

/// A refresh of a refresh token, from the browser of the sign in.
async fn renewal(app: &Arc<App>, refresh: &str) -> Result<Signed, Thrown> {
    let mut request = from(CHROME_MAC, "8.8.4.4");
    request.body = Bson::Document(doc! { "refreshToken": refresh });
    let answer = users::handle(app, &request, Name::RefreshToken, None).await?;
    let answer = answer.as_document().expect("tokens").clone();
    let access = answer.get_str("accessToken").expect("a token").to_owned();
    let session = claims(app, &access).await.get_str(CLAIM).expect("a session").to_owned();
    Ok(Signed { access, refresh: answer.get_str("refreshToken").expect("a refresh token").to_owned(), session })
}

/// What a page answered.
async fn page(app: &Arc<App>, name: Name, body: Document, person: Option<&Document>) -> Result<Document, Thrown> {
    let answer = users::handle(app, &asking(body), name, person).await?;
    Ok(answer.as_document().cloned().expect("an object"))
}

/// The errors of what was thrown : each with its code (0 when it has none) and its message.
fn errors(thrown: Thrown) -> Vec<(i32, String)> {
    match thrown {
        Thrown::Errors(errors) => errors
            .iter()
            .map(|error| (error.get_i32("code").unwrap_or(0), error.get_str("message").unwrap_or_default().to_owned()))
            .collect(),
        Thrown::Exception(exception) => vec![(0, exception.message.clone())],
        Thrown::NotDone(what) => vec![(0, what.to_owned())],
    }
}

/// The ids of the sessions of a list of the page.
fn ids(list: &Document, tab: &str) -> Vec<String> {
    let mut ids: Vec<String> = list
        .get_array(tab)
        .unwrap_or_else(|_| panic!("{tab} in {list}"))
        .iter()
        .filter_map(Bson::as_document)
        .map(|session| session.get_str("id").expect("an id").to_owned())
        .collect();
    ids.sort();
    ids
}

fn sorted(mut ids: Vec<&str>) -> Vec<String> {
    ids.sort_unstable();
    ids.into_iter().map(str::to_owned).collect()
}

/// One session of a list of the page.
fn one<'a>(list: &'a Document, tab: &str, id: &str) -> &'a Document {
    list.get_array(tab)
        .expect("a list")
        .iter()
        .filter_map(Bson::as_document)
        .find(|session| session.get_str("id").ok() == Some(id))
        .unwrap_or_else(|| panic!("{id} in {tab} of {list}"))
}

/// The session as the store keeps it.
async fn stored(app: &App, id: &str) -> Document {
    kept(app, doc! { "_id": id }).await.pop().unwrap_or_else(|| panic!("the session {id}"))
}

fn date(session: &Document, key: &str) -> i64 {
    session.get_datetime(key).map(|date| date.timestamp_millis()).unwrap_or_else(|_| panic!("{key} in {session}"))
}

/// A tab of the panel open with a token (`claims` : what it says) : its web socket, connected to the server of `app`.
fn opens_tab(app: &App, claims: &Document) -> Arc<Client> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let account = doc! { "_id": bson::oid::ObjectId::new(), "apiPath": "shop" };
    let (tab, _frames) = client_for(number, Kind::Browser, account, claims.clone());
    connect(app, &tab);
    tab
}

/// How many tabs a session of a list of the page has open.
fn tabs_of(list: &Document, tab: &str, id: &str) -> i64 {
    one(list, tab, id).get_i64("tabs").unwrap_or_else(|_| panic!("tabs in {list}"))
}

/// Gives a developer to an account, behind the routes.
async fn developer_of(app: &App, developer: &Document, admin: &Document) {
    let (developer, admin) = (id_of(developer.get("_id")).expect("an id"), id_of(admin.get("_id")).expect("an id"));
    let users = app.meta.database().collection::<Document>(collection::USERS);
    users.update_one(doc! { "_id": developer }, doc! { "$set": { "user": admin } }).await.expect("changed");
    app.meta.cache().invalidate(collection::USERS);
}

#[tokio::test]
async fn a_sign_in_starts_a_session_its_tokens_name_and_a_refresh_renews_it() {
    let (app, _root) = store("sessions_start").await;
    let ada = person(&app, "ADMIN", "ada@example.com", "the password of ada").await;
    let before = DateTime::now().timestamp_millis();
    let first = signs_in(&app, &ada, CHROME_MAC, "8.8.8.8").await;
    assert_eq!(first.session.len(), 32);
    assert!(first.session.bytes().all(|byte| byte.is_ascii_hexdigit()), "{}", first.session);
    // Both tokens name it.
    assert_eq!(claims(&app, &first.access).await.get_str(CLAIM).ok(), Some(first.session.as_str()));
    let refresh = am_crypto::jwt::payload_of(&first.refresh).expect("a token");
    assert_eq!(refresh.get(CLAIM).and_then(serde_json::Value::as_str), Some(first.session.as_str()));

    // What it keeps of the sign in.
    let session = stored(&app, &first.session).await;
    let text = |key: &str| session.get_str(key).unwrap_or_else(|_| panic!("{key} in {session}")).to_owned();
    assert_eq!(
        (text("browser"), text("os"), text("device"), text("ip"), text("lastIp"), text("method"), text("userType")),
        (
            "Chrome 131".to_owned(),
            "macOS".to_owned(),
            "Desktop".to_owned(),
            "8.8.8.8".to_owned(),
            "8.8.8.8".to_owned(),
            "PASSWORD".to_owned(),
            "ADMIN".to_owned()
        )
    );
    assert_eq!(text("userAgent"), CHROME_MAC);
    assert_eq!(text("email"), "ada@example.com");
    assert_eq!(id_of(session.get("user")), id_of(ada.get("_id")));
    assert_eq!(id_of(session.get("account")), id_of(ada.get("_id")), "an admin works in its own account");
    assert!(!text("passwordStamp").is_empty());
    assert!(!format!("{session}").contains("the password of ada"));
    for flag in ["trusted", "newDevice", "newIp"] {
        assert_eq!(session.get_bool(flag).ok(), Some(false), "{flag} : the first sign in of all is no news");
    }
    // It lasts as long as its refresh token, and the store removes it some days after.
    let valid_until = date(&session, "validUntil");
    let lives = (259_200 + 900) * 1000;
    assert!(valid_until >= before + lives && valid_until <= DateTime::now().timestamp_millis() + lives, "{session}");
    assert_eq!(date(&session, "expireAt"), valid_until + KEPT_DAYS * DAY);

    // Another browser from elsewhere is a new device and a new address ; the same browser updated, from an address it
    // came from before, is neither.
    let firefox = signs_in(&app, &ada, FIREFOX_WINDOWS, "9.9.9.9").await;
    let firefox_session = stored(&app, &firefox.session).await;
    assert_eq!(
        (firefox_session.get_bool("newDevice").ok(), firefox_session.get_bool("newIp").ok()),
        (Some(true), Some(true)),
        "{firefox_session}"
    );
    let again = stored(&app, &signs_in(&app, &ada, CHROME_MAC_OLDER, "9.9.9.9").await.session).await;
    assert_eq!((again.get_bool("newDevice").ok(), again.get_bool("newIp").ok()), (Some(false), Some(false)), "{again}");

    // A refresh renews the session its tokens name : the new tokens name it too, and it lasts longer.
    tokio::time::sleep(Duration::from_millis(20)).await;
    let renewed = renewal(&app, &first.refresh).await.expect("renewed");
    assert_eq!(renewed.session, first.session);
    let session = stored(&app, &first.session).await;
    assert_eq!(session.get_i32("refreshes").ok(), Some(1));
    assert_eq!(session.get_str("lastIp").ok(), Some("8.8.4.4"), "where the renewal came from");
    assert_eq!(session.get_str("ip").ok(), Some("8.8.8.8"), "where the sign in came from");
    assert!(date(&session, "validUntil") > valid_until);
    assert!(date(&session, "refreshedAt") > 0);
    assert_eq!(date(&session, "expireAt"), date(&session, "validUntil") + KEPT_DAYS * DAY);
    assert_eq!(kept(&app, doc! {}).await.len(), 3, "a renewal starts no session");
    crate::testing::drop_database(&app).await;
}

#[tokio::test]
async fn the_sign_in_of_the_route_starts_a_session_and_says_when_it_was_made_by_a_program() {
    let (app, _root) = store("sessions_login").await;
    person(&app, "ADMIN", "ada@example.com", "the password of ada").await;
    // The access token of the server in place of the captcha : what a test suite or a program does.
    let mut request = from("PostmanRuntime/7.42.0", "127.0.0.1");
    request.body = Bson::Document(doc! {
        "email": "ada@example.com", "password": "the password of ada", "captchaKey": "", "captcha": ACCESS_TOKEN,
    });
    let answer = users::handle(&app, &request, Name::Login, None).await.expect("signed in");
    let answer = answer.as_document().expect("the person and the tokens");
    let session = answer.get_str(CLAIM).expect("the session of the sign in");
    let access = answer.get_str("accessToken").expect("a token");
    assert_eq!(claims(&app, access).await.get_str(CLAIM).ok(), Some(session));
    let session = stored(&app, session).await;
    assert_eq!(session.get_bool("trusted").ok(), Some(true));
    assert_eq!((session.get_str("browser").ok(), session.get_str("device").ok()), (Some("Postman 7"), Some("Program")));
    assert_eq!(session.get_str("method").ok(), Some("PASSWORD"));
    // A wrong password starts nothing.
    request.body = Bson::Document(doc! {
        "email": "ada@example.com", "password": "a wrong password", "captchaKey": "", "captcha": ACCESS_TOKEN,
    });
    assert_eq!(users::handle(&app, &request, Name::Login, None).await.expect("answered"), Bson::Null);
    assert_eq!(kept(&app, doc! {}).await.len(), 1);
    crate::testing::drop_database(&app).await;
}

#[tokio::test]
async fn a_session_which_ends_refuses_its_tokens_at_once() {
    let (app, _root) = store("sessions_end").await;
    let ada = person(&app, "ADMIN", "ada@example.com", "the password of ada").await;
    let phone = signs_in(&app, &ada, SAFARI_IPHONE, "9.9.9.9").await;
    let laptop = signs_in(&app, &ada, CHROME_MAC, "8.8.8.8").await;
    let on_laptop = claims(&app, &laptop.access).await;

    // From the laptop, the person ends the session of the phone : its token and its refresh token are refused, the
    // ones of the laptop stand.
    let ended = page(&app, Name::EndSession, doc! { "id": &phone.session }, Some(&on_laptop)).await.expect("ended");
    assert_eq!((ended.get_i64("ended").ok(), ended.get_bool("current").ok()), (Some(1), Some(false)));
    assert_eq!(crate::sites::person_of_token(&app, &phone.access).await.err(), Some(PersonRefused::Text(ENDED)));
    let refused = renewal(&app, &phone.refresh).await.err().expect("refused");
    assert_eq!(errors(refused), [(401, ENDED.to_owned())]);
    assert!(crate::sites::person_of_token(&app, &laptop.access).await.is_ok());
    // A session ends once.
    let again = page(&app, Name::EndSession, doc! { "id": &phone.session }, Some(&on_laptop)).await.expect("answered");
    assert_eq!(again.get_i64("ended").ok(), Some(0));
    for nothing in [doc! { "id": "no such session" }, doc! { "id": { "$ne": "" } }, doc! {}] {
        let refused = page(&app, Name::EndSession, nothing.clone(), Some(&on_laptop)).await.expect_err("refused");
        assert_eq!(errors(refused), [(404, "This session is not there any more.".to_owned())], "{nothing}");
    }

    // The person signs out of the laptop : its refresh token says which session ends, whether or not its access token
    // ran out.
    let mut out = from(CHROME_MAC, "8.8.8.8");
    out.body = Bson::Document(doc! { "refreshToken": &laptop.refresh });
    let signed_out = users::handle(&app, &out, Name::Logout, None).await.expect("signed out");
    assert_eq!(signed_out, Bson::Document(doc! { "signedOut": true }));
    assert_eq!(crate::sites::person_of_token(&app, &laptop.access).await.err(), Some(PersonRefused::Text(ENDED)));
    assert_eq!(
        users::handle(&app, &out, Name::Logout, None).await.expect("answered"),
        Bson::Document(doc! { "signedOut": false })
    );
    for nothing in [doc! { "refreshToken": "not a token" }, doc! {}] {
        let mut out = asking(nothing);
        out.headers = doc! { "authorization": ACCESS_TOKEN };
        assert_eq!(
            users::handle(&app, &out, Name::Logout, None).await.expect("answered"),
            Bson::Document(doc! { "signedOut": false })
        );
    }
    // An access token says its session too.
    let tablet = signs_in(&app, &ada, FIREFOX_WINDOWS, "8.8.8.8").await;
    let mut out = asking(doc! {});
    out.headers = doc! { "authorization": &tablet.access };
    assert_eq!(
        users::handle(&app, &out, Name::Logout, None).await.expect("answered"),
        Bson::Document(doc! { "signedOut": true })
    );

    // What the sessions keep : when they ended, why, and who ended them ; the store removes them some days after.
    let phone_kept = stored(&app, &phone.session).await;
    assert_eq!(phone_kept.get_str("endReason").ok(), Some(reason::ENDED));
    let by = phone_kept.get_document("endedBy").expect("who ended it");
    assert_eq!((by.get_str("_id").ok(), by.get_str("userType").ok()), (ada.get_str("_id").ok(), Some("ADMIN")));
    assert_eq!(date(&phone_kept, "expireAt"), date(&phone_kept, "endedAt") + KEPT_DAYS * DAY);
    assert_eq!(stored(&app, &laptop.session).await.get_str("endReason").ok(), Some(reason::SIGNED_OUT));

    // An agent of a sandbox, which asks its server about a token, is told the same refusal.
    assert_eq!(PersonRefused::of_said(&PersonRefused::Text(ENDED).said()), Some(PersonRefused::Text(ENDED)));
    crate::testing::drop_database(&app).await;
}

#[tokio::test]
async fn the_root_user_sees_every_session_an_admin_its_account_and_a_developer_its_own() {
    let (app, _root) = store("sessions_scopes").await;
    let root = person(&app, "ROOT", "root@example.com", "the password of root").await;
    let ada = person(&app, "ADMIN", "ada@example.com", "the password of ada").await;
    let dev = person(&app, "DEVELOPER", "dev@example.com", "the password of dev").await;
    let bob = person(&app, "ADMIN", "bob@example.com", "the password of bob").await;
    developer_of(&app, &dev, &ada).await;
    let as_root = signs_in(&app, &root, CHROME_MAC, "10.0.0.1").await;
    let as_ada = signs_in(&app, &ada, CHROME_MAC, "8.8.8.8").await;
    let as_dev = signs_in(&app, &dev, FIREFOX_WINDOWS, "9.9.9.9").await;
    let as_bob = signs_in(&app, &bob, SAFARI_IPHONE, "1.1.1.1").await;
    let (root_claims, ada_claims, dev_claims, bob_claims) = (
        claims(&app, &as_root.access).await,
        claims(&app, &as_ada.access).await,
        claims(&app, &as_dev.access).await,
        claims(&app, &as_bob.access).await,
    );
    for claims in [&root_claims, &ada_claims, &dev_claims, &bob_claims] {
        opens_tab(&app, claims);
    }
    let list = |person: Option<Document>, body: Document| {
        let app = Arc::clone(&app);
        async move { page(&app, Name::Sessions, body, person.as_ref()).await.expect("the sessions") }
    };

    // The root user : every session, and every person.
    let seen = list(Some(root_claims.clone()), doc! {}).await;
    assert_eq!(seen.get_str("scope").ok(), Some("all"));
    assert_eq!(ids(&seen, "active"), sorted(vec![&as_root.session, &as_ada.session, &as_dev.session, &as_bob.session]));
    assert_eq!(seen.get_array("people").expect("people").len(), 4);
    let developer = one(&seen, "active", &as_dev.session);
    assert_eq!(
        (developer.get_str("name").ok(), developer.get_str("userType").ok(), developer.get_str("account").ok()),
        (Some("dev"), Some("DEVELOPER"), Some("ada")),
        "a developer works in the account of its admin"
    );
    assert_eq!(one(&seen, "active", &as_root.session).get_bool("current").ok(), Some(true));
    assert_eq!(one(&seen, "active", &as_ada.session).get_bool("current").ok(), Some(false));
    assert_eq!(one(&seen, "active", &as_root.session).get_str("ipNetwork").ok(), Some("private"));
    assert_eq!(one(&seen, "active", &as_ada.session).get_str("ipNetwork").ok(), Some("public"));
    // One person.
    let bob_id = bob.get_str("_id").expect("an id");
    let of_bob = list(Some(root_claims.clone()), doc! { "person": bob_id }).await;
    assert_eq!(ids(&of_bob, "active"), std::slice::from_ref(&as_bob.session));

    // An admin : its own sessions and the ones of its developers, never another account's, whoever it asks for.
    let seen = list(Some(ada_claims.clone()), doc! {}).await;
    assert_eq!(seen.get_str("scope").ok(), Some("account"));
    assert_eq!(ids(&seen, "active"), sorted(vec![&as_ada.session, &as_dev.session]));
    let people: Vec<&str> = seen
        .get_array("people")
        .expect("people")
        .iter()
        .filter_map(|person| person.as_document()?.get_str("name").ok())
        .collect();
    assert_eq!(people, ["ada", "dev"], "the asker first");
    let of_bob = list(Some(ada_claims.clone()), doc! { "person": bob_id }).await;
    assert_eq!(ids(&of_bob, "active"), Vec::<String>::new());

    // Another admin : its own account only.
    let seen = list(Some(bob_claims.clone()), doc! {}).await;
    assert_eq!(ids(&seen, "active"), std::slice::from_ref(&as_bob.session));

    // A developer : its own.
    let seen = list(Some(dev_claims.clone()), doc! {}).await;
    assert_eq!(seen.get_str("scope").ok(), Some("own"));
    assert_eq!(ids(&seen, "active"), std::slice::from_ref(&as_dev.session));

    // What they may end : a developer nothing of its admin, an admin its developer but nobody of another account.
    let refused = page(&app, Name::EndSession, doc! { "id": &as_ada.session }, Some(&dev_claims)).await.err();
    assert_eq!(errors(refused.expect("refused")), [(404, "This session is not there any more.".to_owned())]);
    let refused = page(&app, Name::EndSession, doc! { "id": &as_bob.session }, Some(&ada_claims)).await.err();
    assert_eq!(errors(refused.expect("refused"))[0].0, 404);
    let refused = page(&app, Name::EndPersonSessions, doc! { "person": bob_id }, Some(&ada_claims)).await.err();
    assert_eq!(errors(refused.expect("refused")), [(403, "This person is not of your account.".to_owned())]);
    let refused =
        page(&app, Name::EndPersonSessions, doc! { "person": ada.get_str("_id").expect("an id") }, Some(&dev_claims))
            .await
            .err();
    assert_eq!(errors(refused.expect("refused"))[0].0, 403);
    let refused = page(&app, Name::EndPersonSessions, doc! {}, Some(&ada_claims)).await.err();
    assert_eq!(errors(refused.expect("refused")), [(400, "Please choose a person.".to_owned())]);
    assert!(crate::sites::person_of_token(&app, &as_bob.access).await.is_ok());
    let ended =
        page(&app, Name::EndPersonSessions, doc! { "person": dev.get_str("_id").expect("an id") }, Some(&ada_claims))
            .await
            .expect("ended");
    assert_eq!((ended.get_i64("ended").ok(), ended.get_bool("current").ok()), (Some(1), Some(false)));
    assert_eq!(crate::sites::person_of_token(&app, &as_dev.access).await.err(), Some(PersonRefused::Text(ENDED)));

    // The root user ends every session of another admin ; the access token of the server ends anything.
    let ended =
        page(&app, Name::EndPersonSessions, doc! { "person": bob_id }, Some(&root_claims)).await.expect("ended");
    assert_eq!(ended.get_i64("ended").ok(), Some(1));
    assert_eq!(crate::sites::person_of_token(&app, &as_bob.access).await.err(), Some(PersonRefused::Text(ENDED)));
    // A moment apart : the list below is in the order they ended.
    tokio::time::sleep(Duration::from_millis(5)).await;
    let by_server = page(&app, Name::EndSession, doc! { "id": &as_ada.session }, None).await.expect("ended");
    assert_eq!(by_server.get_i64("ended").ok(), Some(1));
    assert_eq!(
        stored(&app, &as_ada.session).await.get_document("endedBy").ok().and_then(|by| by.get_str("userType").ok()),
        Some("PROCESS")
    );
    let refused = page(&app, Name::EndOtherSessions, doc! {}, None).await.err();
    assert_eq!(errors(refused.expect("refused"))[0].0, 400, "the server has no sessions of its own");

    // What ended is listed apart, the last one first, with why and by whom.
    let seen = list(Some(root_claims.clone()), doc! {}).await;
    assert_eq!(ids(&seen, "active"), std::slice::from_ref(&as_root.session));
    let over = seen.get_array("inactive").expect("the ended ones");
    let first = over.first().and_then(Bson::as_document).expect("one");
    assert_eq!(first.get_str("id").ok(), Some(as_ada.session.as_str()), "the last one which ended first");
    let bob_session = one(&seen, "inactive", &as_bob.session);
    assert_eq!((bob_session.get_str("state").ok(), bob_session.get_str("reason").ok()), (Some("ended"), Some("ended")));
    assert_eq!(
        bob_session.get_document("endedBy").ok().and_then(|by| by.get_str("name").ok()),
        Some("root"),
        "{bob_session}"
    );
    crate::testing::drop_database(&app).await;
}

#[tokio::test]
async fn every_other_session_ends_and_the_one_it_is_asked_from_stays() {
    let (app, _root) = store("sessions_others").await;
    let ada = person(&app, "ADMIN", "ada@example.com", "the password of ada").await;
    let here = signs_in(&app, &ada, CHROME_MAC, "8.8.8.8").await;
    let there = signs_in(&app, &ada, FIREFOX_WINDOWS, "9.9.9.9").await;
    let phone = signs_in(&app, &ada, SAFARI_IPHONE, "9.9.9.9").await;
    let on_here = claims(&app, &here.access).await;
    let ended = page(&app, Name::EndOtherSessions, doc! {}, Some(&on_here)).await.expect("ended");
    assert_eq!(ended.get_i64("ended").ok(), Some(2));
    assert!(crate::sites::person_of_token(&app, &here.access).await.is_ok());
    for gone in [&there, &phone] {
        assert_eq!(crate::sites::person_of_token(&app, &gone.access).await.err(), Some(PersonRefused::Text(ENDED)));
    }
    // A new sign in after it is a session like any other.
    let later = signs_in(&app, &ada, FIREFOX_WINDOWS, "9.9.9.9").await;
    assert!(crate::sites::person_of_token(&app, &later.access).await.is_ok());
    // Every session of the person, the one it asks from too : the page is told so, to sign out.
    let ended =
        page(&app, Name::EndPersonSessions, doc! { "person": ada.get_str("_id").expect("an id") }, Some(&on_here))
            .await
            .expect("ended");
    assert_eq!((ended.get_i64("ended").ok(), ended.get_bool("current").ok()), (Some(2), Some(true)));
    assert_eq!(crate::sites::person_of_token(&app, &here.access).await.err(), Some(PersonRefused::Text(ENDED)));
    crate::testing::drop_database(&app).await;
}

#[tokio::test]
async fn a_token_from_before_sessions_is_given_one_and_refused_once_every_session_ends() {
    let (app, _root) = store("sessions_adopted").await;
    let ada = person(&app, "ADMIN", "ada@example.com", "the password of ada").await;
    let kept_ada = kept_person(&app, &ada).await;
    // Tokens as a server before this one made them : they name no session.
    let older = users::signed_in(&app, &kept_ada, None).await.expect("signed");
    let (access, refresh) = (
        older.get_str("accessToken").expect("a token").to_owned(),
        older.get_str("refreshToken").expect("a token").to_owned(),
    );
    assert!(!older.contains_key(CLAIM));
    assert!(claims(&app, &access).await.get(CLAIM).is_none(), "it stands as before");
    assert!(kept(&app, doc! {}).await.is_empty());

    // Its refresh gives it a session, the same one each time : two tabs which renew it at once share it.
    let renewed = renewal(&app, &refresh).await.expect("renewed");
    let again = renewal(&app, &refresh).await.expect("renewed");
    assert_eq!(renewed.session, again.session);
    assert_eq!(renewed.session, adopted_id(&refresh));
    let sessions = kept(&app, doc! {}).await;
    assert_eq!(sessions.len(), 1);
    assert_eq!((sessions[0].get_bool("legacy").ok(), sessions[0].get_str("method").ok()), (Some(true), Some(RENEWED)));
    assert_eq!(sessions[0].get_i32("refreshes").ok(), Some(1), "the second renewal renewed it");
    assert_eq!(sessions[0].get_bool("newDevice").ok(), Some(false), "a token of before is no news");
    // The page lists it as any other.
    let on_renewed = claims(&app, &renewed.access).await;
    opens_tab(&app, &on_renewed);
    let seen = page(&app, Name::Sessions, doc! {}, Some(&on_renewed)).await.expect("listed");
    assert_eq!(one(&seen, "active", &renewed.session).get_bool("legacy").ok(), Some(true));

    // The person ends every other session : the tokens without a session signed before are refused, its refresh token
    // gives nothing more, and the session it asks from stays.
    let ended = page(&app, Name::EndOtherSessions, doc! {}, Some(&on_renewed)).await.expect("ended");
    assert_eq!(ended.get_i64("ended").ok(), Some(0), "no other session : the token of before is refused all the same");
    assert_eq!(crate::sites::person_of_token(&app, &access).await.err(), Some(PersonRefused::Text(ENDED)));
    assert_eq!(errors(renewal(&app, &refresh).await.err().expect("refused")), [(401, ENDED.to_owned())]);
    assert!(crate::sites::person_of_token(&app, &renewed.access).await.is_ok());
    // A token without a session the engine makes for itself after it stands : the cut-off is by the moment.
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    let made_later = users::person_token(&app, &kept_ada).await.expect("a token");
    assert!(crate::sites::person_of_token(&app, &made_later).await.is_ok());
    // The cut-off is no session : the page does not list it.
    let seen = page(&app, Name::Sessions, doc! {}, Some(&on_renewed)).await.expect("listed");
    assert_eq!(ids(&seen, "active").len() + ids(&seen, "inactive").len(), 1);
    crate::testing::drop_database(&app).await;
}

#[tokio::test]
async fn a_session_follows_what_becomes_of_its_person() {
    let (app, _root) = store("sessions_person").await;
    let root = person(&app, "ROOT", "root@example.com", "the password of root").await;
    let ada = person(&app, "ADMIN", "ada@example.com", "the password of ada").await;
    let dev = person(&app, "DEVELOPER", "dev@example.com", "the password of dev").await;
    let eve = person(&app, "ADMIN", "eve@example.com", "the password of eve").await;
    developer_of(&app, &dev, &ada).await;
    let as_root = claims(&app, &signs_in(&app, &root, CHROME_MAC, "8.8.8.8").await.access).await;
    let ada_session = signs_in(&app, &ada, CHROME_MAC, "8.8.8.8").await;
    let dev_session = signs_in(&app, &dev, CHROME_MAC, "8.8.8.8").await;
    let eve_session = signs_in(&app, &eve, CHROME_MAC, "8.8.8.8").await;
    let users = app.meta.database().collection::<Document>(collection::USERS);
    let id = |person: &Document| id_of(person.get("_id")).expect("an id");

    // A password changed by another way than the page (a pull, a program) : its sessions are over, as its tokens are.
    let old_eve = kept_person(&app, &eve).await;
    let new_password = am_crypto::fixed_iv::encrypt("another password", DB_KEY).expect("encrypted");
    users.update_one(doc! { "_id": id(&eve) }, doc! { "$set": { "password": &new_password } }).await.expect("changed");
    app.meta.cache().invalidate(collection::USERS);
    assert_eq!(
        crate::sites::person_of_token(&app, &eve_session.access).await.err(),
        Some(PersonRefused::Text("Password changed."))
    );
    let seen = page(&app, Name::Sessions, doc! {}, Some(&as_root)).await.expect("listed");
    let eve_shown = one(&seen, "inactive", &eve_session.session);
    assert_eq!(
        (eve_shown.get_str("state").ok(), eve_shown.get_str("reason").ok()),
        (Some("ended"), Some(reason::PASSWORD_CHANGED))
    );
    // Saved through the page : its sessions end then, with why and by whom.
    after_person_saved(&app, &old_eve, &Bson::ObjectId(id(&eve)), Some(&as_root)).await;
    let eve_kept = stored(&app, &eve_session.session).await;
    assert_eq!(eve_kept.get_str("endReason").ok(), Some(reason::PASSWORD_CHANGED));
    assert_eq!(eve_kept.get_document("endedBy").ok().and_then(|by| by.get_str("userType").ok()), Some("ROOT"));
    // A save which changes neither ends nothing.
    let unchanged = kept_person(&app, &ada).await;
    after_person_saved(&app, &unchanged, &Bson::ObjectId(id(&ada)), Some(&as_root)).await;
    assert!(crate::sites::person_of_token(&app, &ada_session.access).await.is_ok());

    // A developer deactivated : its sessions end, and stay ended when it is active again.
    let old_dev = kept_person(&app, &dev).await;
    users.update_one(doc! { "_id": id(&dev) }, doc! { "$set": { "active": false } }).await.expect("changed");
    app.meta.cache().invalidate(collection::USERS);
    after_person_saved(&app, &old_dev, &Bson::ObjectId(id(&dev)), Some(&as_root)).await;
    users.update_one(doc! { "_id": id(&dev) }, doc! { "$set": { "active": true } }).await.expect("changed");
    app.meta.cache().invalidate(collection::USERS);
    assert_eq!(crate::sites::person_of_token(&app, &dev_session.access).await.err(), Some(PersonRefused::Text(ENDED)));
    assert_eq!(stored(&app, &dev_session.session).await.get_str("endReason").ok(), Some(reason::DEACTIVATED));

    // An account removed : its sessions end, and the ones of its developers.
    let again = signs_in(&app, &dev, FIREFOX_WINDOWS, "9.9.9.9").await;
    users.delete_one(doc! { "_id": id(&ada) }).await.expect("removed");
    app.meta.cache().invalidate(collection::USERS);
    let seen = page(&app, Name::Sessions, doc! {}, Some(&as_root)).await.expect("listed");
    assert_eq!(one(&seen, "inactive", &ada_session.session).get_str("reason").ok(), Some(reason::REMOVED));
    assert_eq!(one(&seen, "inactive", &ada_session.session).get_str("name").ok(), Some("ada"), "named as it signed in");
    after_person_removed(&app, &doc! { "_id": id(&ada) }, Some(&as_root)).await;
    assert_eq!(stored(&app, &ada_session.session).await.get_str("endReason").ok(), Some(reason::REMOVED));
    assert_eq!(stored(&app, &again.session).await.get_str("endReason").ok(), Some(reason::REMOVED));
    crate::testing::drop_database(&app).await;
}

#[tokio::test]
async fn a_session_is_active_while_a_tab_is_open_with_it_and_idle_once_every_tab_closed() {
    let (app, _root) = store("sessions_tabs").await;
    let ada = person(&app, "ADMIN", "ada@example.com", "the password of ada").await;
    let here = signs_in(&app, &ada, CHROME_MAC, "8.8.8.8").await;
    let there = signs_in(&app, &ada, FIREFOX_WINDOWS, "9.9.9.9").await;
    let (on_here, on_there) = (claims(&app, &here.access).await, claims(&app, &there.access).await);
    let list = || page(&app, Name::Sessions, doc! {}, Some(&on_here));

    // Two tabs with one session, none with the other : the other stands, idle, with the inactive ones.
    let first = opens_tab(&app, &on_here);
    let second = opens_tab(&app, &on_here);
    let seen = list().await.expect("listed");
    assert_eq!(ids(&seen, "active"), std::slice::from_ref(&here.session));
    assert_eq!(tabs_of(&seen, "active", &here.session), 2);
    let idle = one(&seen, "inactive", &there.session);
    assert_eq!((idle.get_str("state").ok(), idle.get_str("reason").ok()), (Some("idle"), Some("")));
    assert_eq!(tabs_of(&seen, "inactive", &there.session), 0);
    assert_eq!(seen.get_i64("silentServers").ok(), Some(0));
    let ada_shown = seen.get_array("people").expect("people")[0].as_document().expect("a person").clone();
    assert_eq!(ada_shown.get_i64("sessions").ok(), Some(1), "the sessions with a tab open");
    // An idle session still stands : its tokens work until it is signed out.
    assert!(crate::sites::person_of_token(&app, &there.access).await.is_ok());

    // What every server is asked.
    let here_now = tabs_here(&app);
    assert_eq!(here_now.get_i64(&here.session).ok(), Some(2));
    assert!(!here_now.contains_key(&there.session));
    let answer = crate::server_ops::run_here(&app, &Bson::Document(doc! { "operationType": TABS_OPERATION })).await;
    assert_eq!(answer.get_document("tabs").ok(), Some(&here_now));

    // A tab closes : one is left. The last one closes : the session is idle.
    disconnect(&app, &first);
    assert_eq!(tabs_of(&list().await.expect("listed"), "active", &here.session), 1);
    disconnect(&app, &second);
    let seen = list().await.expect("listed");
    assert!(ids(&seen, "active").is_empty());
    assert_eq!(one(&seen, "inactive", &here.session).get_str("state").ok(), Some("idle"));

    // A tab of a session which ended counts for nothing : its server closes it.
    let there_tab = opens_tab(&app, &on_there);
    page(&app, Name::EndSession, doc! { "id": &there.session }, Some(&on_here)).await.expect("ended");
    let seen = list().await.expect("listed");
    let ended = one(&seen, "inactive", &there.session);
    assert_eq!((ended.get_str("state").ok(), ended.get_i64("tabs").ok()), (Some("ended"), Some(0)));
    disconnect(&app, &there_tab);

    // A tab with a token made before sessions were kept names none : it is not counted.
    let older = users::signed_in(&app, &kept_person(&app, &ada).await, None).await.expect("signed");
    opens_tab(&app, &claims(&app, older.get_str("accessToken").expect("a token")).await);
    assert_eq!(tabs_here(&app), doc! {});
    crate::testing::drop_database(&app).await;
}

#[tokio::test]
async fn a_session_which_ran_out_is_listed_with_the_ended_ones() {
    let (app, _root) = store("sessions_expired").await;
    let ada = person(&app, "ADMIN", "ada@example.com", "the password of ada").await;
    let kept_ada = kept_person(&app, &ada).await;
    let short = start(&app, &kept_ada, &from(CHROME_MAC, "8.8.8.8"), PASSWORD, false, 0.05).await.expect("a session");
    let lasting = signs_in(&app, &ada, CHROME_MAC, "8.8.8.8").await;
    tokio::time::sleep(Duration::from_millis(120)).await;
    let on_lasting = claims(&app, &lasting.access).await;
    opens_tab(&app, &on_lasting);
    let seen = page(&app, Name::Sessions, doc! {}, Some(&on_lasting)).await.expect("listed");
    assert_eq!(ids(&seen, "active"), std::slice::from_ref(&lasting.session));
    let expired = one(&seen, "inactive", &short);
    assert_eq!(
        (expired.get_str("state").ok(), expired.get_str("reason").ok()),
        (Some("expired"), Some(reason::EXPIRED))
    );
    assert_eq!(seen.get_i64("keptDays").ok(), Some(KEPT_DAYS));
    crate::testing::drop_database(&app).await;
}

#[test]
fn a_session_used_is_written_once_a_minute_and_from_another_address_at_once() {
    let seen = Seen::default();
    assert!(seen.due("a", "1.1.1.1"));
    assert!(!seen.due("a", "1.1.1.1"), "within the minute");
    assert!(seen.due("a", "2.2.2.2"), "another address");
    assert!(!seen.due("a", "2.2.2.2"));
    assert!(seen.due("b", "2.2.2.2"), "another session");
    // Past the most it remembers, it forgets them all.
    for at in 0..MOST_SEEN {
        seen.due(&format!("s{at}"), "");
    }
    assert!(seen.last.lock().len() <= MOST_SEEN);
    assert!(seen.due("a", "2.2.2.2"), "forgotten");
}

#[test]
fn what_became_of_a_session_is_read_from_it_and_from_its_person() {
    let now = DateTime::now().timestamp_millis();
    let known = |active: bool, stamp: &str| Known {
        name: "ada".to_owned(),
        email: String::new(),
        user_type: "ADMIN".to_owned(),
        api_path: "ada".to_owned(),
        active,
        stamp: stamp.to_owned(),
        admin: None,
    };
    let session = |more: Document| {
        let mut session = doc! { "validUntil": DateTime::from_millis(now + 60_000), "passwordStamp": "s1" };
        session.extend(more);
        session
    };
    let state = |session: &Document, known: Option<&Known>| {
        let (state, why, _) = state_of(session, known, now);
        (state, why)
    };
    let fine = known(true, "s1");
    assert_eq!(state(&session(doc! {}), Some(&fine)), ("active", String::new()));
    let ended = session(doc! { "endedAt": DateTime::from_millis(now - 5), "endReason": reason::SIGNED_OUT });
    assert_eq!(state(&ended, Some(&fine)), ("ended", reason::SIGNED_OUT.to_owned()));
    assert_eq!(state_of(&ended, Some(&fine), now).2, now - 5);
    assert_eq!(state(&session(doc! {}), None), ("ended", reason::REMOVED.to_owned()));
    assert_eq!(state(&session(doc! {}), Some(&known(false, "s1"))), ("ended", reason::DEACTIVATED.to_owned()));
    assert_eq!(state(&session(doc! {}), Some(&known(true, "s2"))), ("ended", reason::PASSWORD_CHANGED.to_owned()));
    // A session kept without a stamp (a person without a password) is not over for it.
    assert_eq!(state(&session(doc! { "passwordStamp": "" }), Some(&known(true, "s2"))), ("active", String::new()));
    let ran_out = session(doc! { "validUntil": DateTime::from_millis(now - 1) });
    assert_eq!(state(&ran_out, Some(&fine)), ("expired", reason::EXPIRED.to_owned()));
    // What ended says why, before what became of its person.
    let ended_then_removed = session(doc! { "endedAt": DateTime::from_millis(now - 5), "endReason": reason::ENDED });
    assert_eq!(state(&ended_then_removed, None), ("ended", reason::ENDED.to_owned()));
}

#[test]
fn the_store_removes_the_sessions_by_themselves_and_finds_them_by_person_and_account() {
    let declared: serde_json::Value =
        serde_json::from_str(include_str!("../../../assets/model_indexes.json")).expect("JSON");
    let indexes = declared[COLLECTION]["indexes"].as_array().expect("the indexes of the sessions");
    let first_keys: Vec<String> = indexes
        .iter()
        .filter_map(|index| index["key"].as_object().and_then(|key| key.keys().next().cloned()))
        .collect();
    for key in ["user", "account", "lastSeenAt"] {
        assert!(first_keys.iter().any(|first| first == key), "{key} : {first_keys:?}");
    }
    assert!(
        indexes.iter().any(|index| index["key"]["expireAt"] == 1 && index["options"]["expireAfterSeconds"] == 0),
        "the store removes them at expireAt"
    );
    assert_eq!(declared[COLLECTION]["databases"], serde_json::json!(["main"]));
    // Nothing of a session goes to git.
    assert!(crate::sites::models::Model::of_collection(COLLECTION).is_none());
}

#[test]
fn an_id_of_a_session_is_random_and_the_one_of_a_token_of_before_is_its_own() {
    let (first, second) = (new_id(), new_id());
    assert_ne!(first, second);
    assert_eq!(first.len(), 32);
    assert_eq!(adopted_id("a token"), adopted_id("a token"));
    assert_ne!(adopted_id("a token"), adopted_id("another token"));
    assert_eq!(adopted_id("a token").len(), 32);
    assert!(cutoff_id(bson::oid::ObjectId::new()).starts_with("cutoff:"));
    assert_eq!(cut("a\nb\u{7}c", 10), "abc");
    assert_eq!(cut("abcdef", 3), "abc");
}
