//! What only an installation of its own can be asked : the settings of the root user, the sign in, the second
//! factors and their mails. They run when `AM_TEST_MONGODB` and `AM_TEST_REDIS` name a scratch database and a Redis
//! (`crate::testing::installation`), and do nothing otherwise.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use super::settings::{self, ONLY_ROOT};
use super::users::{self, captcha, totp};
use crate::app::{App, collection};
use crate::error::Thrown;
use crate::request::ApiRequest;
use crate::testing::{installation, installation_with, person};

/// What a secret is sent as : encrypted for the way, with the `passCommunication` of the test installation.
fn for_the_way(plain: &str) -> String {
    am_crypto::passphrase::encrypt(am_crypto::passphrase::Cipher::Aes, plain, "communication").expect("encrypted")
}

fn from_the_way(sent: &str) -> String {
    am_crypto::passphrase::decrypt(am_crypto::passphrase::Cipher::Aes, sent, "communication").expect("decrypted")
}

fn request(method: &str, body: Bson) -> ApiRequest {
    ApiRequest { method: method.to_owned(), body, ..ApiRequest::default() }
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

async fn root_settings(app: &App) -> Document {
    app.meta.cache().invalidate(collection::ROOT_USER_SETTINGS);
    app.meta
        .database()
        .collection::<Document>(collection::ROOT_USER_SETTINGS)
        .find_one(doc! { "active": true })
        .await
        .expect("read")
        .expect("the settings")
}

#[tokio::test]
async fn the_root_user_reads_checks_and_saves_the_settings_of_the_installation() {
    let Some((app, _root)) = installation("root_settings").await else { return };
    let root = person(&app, "ROOT", "root@example.com", "the root password").await;
    let admin = person(&app, "ADMIN", "admin@example.com", "the admin password").await;
    let ask = |name: settings::Name, method: &'static str, body: Bson| {
        let (app, root) = (Arc::clone(&app), root.clone());
        async move { settings::handle(&app, &request(method, body), name, Some(&root)).await }
    };

    // Read : the secret the tokens of the API users are signed with was made with the settings, and travels encrypted.
    let read = ask(settings::Name::Get, "GET", Bson::Undefined).await.expect("the settings");
    let read = read.as_document().expect("the settings");
    let stored = root_settings(&app).await;
    let plain =
        am_crypto::fixed_iv::decrypt(stored.get_str("passJWTOfAPIUsers").expect("stored"), crate::testing::DB_KEY)
            .expect("decrypted");
    assert_eq!(plain.len(), 35);
    assert_eq!(from_the_way(read.get_str("passJWTOfAPIUsers").expect("sent")), plain);
    assert_eq!(read.get_i32("jwtTokenExpiresInSeconds").ok(), Some(259_200));

    // Checked : nothing is saved, every message is empty when all is well.
    let checked =
        |body: Document| async { ask(settings::Name::Verify, "POST", Bson::Document(body)).await.expect("checked") };
    let messages = |checked: &Bson| {
        let checked = checked.as_document().expect("an object");
        ["logDatabaseConnectionMessage", "externalRedisSettingsJsonMessage", "logRemoveSchedulerIntervalMessage"]
            .map(|key| checked.get_str(key).unwrap_or("?").to_owned())
    };
    assert_eq!(messages(&checked(doc! {}).await), ["", "", ""]);
    assert_eq!(messages(&checked(doc! { "logRemoveSchedulerInterval": "0 0 3 * * *" }).await), ["", "", ""]);
    let bad_cron = checked(doc! { "logRemoveSchedulerInterval": "every night" }).await;
    assert_eq!(messages(&bad_cron)[2], "Please provide valid cron expression. It supports 6 items upto seconds.");
    assert_eq!(
        messages(&checked(doc! { "logRemoveSchedulerInterval": 5 }).await)[2],
        "Please provide valid cron expression. It supports 6 items upto seconds."
    );
    // The database of the logs : a connection string which is none, and the one of this installation.
    let no_scheme = checked(doc! { "logDatabaseConnectionString": for_the_way("http://127.0.0.1/logs") }).await;
    assert_eq!(
        messages(&no_scheme)[0],
        r#"Invalid scheme, expected connection string to start with "mongodb://" or "mongodb+srv://""#
    );
    assert_eq!(
        no_scheme.as_document().and_then(|checked| checked.get_str("logDatabaseConnectionString").ok()),
        Some("http://127.0.0.1/logs"),
        "the secrets of the check come back plain"
    );
    // The Redis of the answers : what is no JSON, a server which is not there, and the Redis of this installation.
    let no_json = checked(doc! { "externalRedisSettingsJsonString": for_the_way("{ nodes: [") }).await;
    assert!(!messages(&no_json)[1].is_empty());
    let node = &app.settings.am.redis_internal.nodes[0];
    let there = format!(r#"{{ "nodes": [{{ "host": "{}", "port": {}, "pass": "" }}] }}"#, node.host, node.port);
    assert_eq!(messages(&checked(doc! { "externalRedisSettingsJsonString": for_the_way(&there) }).await)[1], "");
    let nowhere = checked(doc! { "externalRedisSettingsJsonString": for_the_way(r#"{ "nodes": [{ "host": "127.0.0.1", "port": 1, "pass": "" }] }"#) }).await;
    assert!(!messages(&nowhere)[1].is_empty(), "a Redis which is not there is said");
    // What is no object.
    assert_eq!(
        ask(settings::Name::Verify, "POST", Bson::Array(vec![Bson::Int32(1)])).await.expect("a list comes back"),
        Bson::Array(vec![Bson::Int32(1)])
    );
    for (body, said) in [
        (Bson::Null, "Cannot set properties of null (setting 'logDatabaseConnectionMessage')"),
        (Bson::Undefined, "Cannot set properties of undefined (setting 'logDatabaseConnectionMessage')"),
        (Bson::String("text".to_owned()), "Cannot create property 'logDatabaseConnectionMessage' on string 'text'"),
        (Bson::Boolean(true), "Cannot create property 'logDatabaseConnectionMessage' on boolean 'true'"),
        (Bson::Int32(5), "Cannot create property 'logDatabaseConnectionMessage' on number '5'"),
    ] {
        assert_eq!(
            errors(ask(settings::Name::Verify, "POST", body).await.expect_err("thrown")),
            [(0, said.to_owned())]
        );
    }

    // Saved : the secrets are encrypted for the database, the rest is as it was sent.
    let saved = ask(
        settings::Name::Set,
        "PUT",
        Bson::Document(doc! {
            "maxLogsCount": 5000, "jwtTokenExpiresInSeconds": 3600, "universalLoginCaptcha": for_the_way("always"),
            "rootUserCommunicationToken": for_the_way("the token of another program"), "operateUsingApi": true,
        }),
    )
    .await
    .expect("saved");
    assert_eq!(saved.as_document().and_then(|saved| saved.get_bool("acknowledged").ok()), Some(true));
    let stored = root_settings(&app).await;
    assert_eq!(
        (stored.get_i32("maxLogsCount").ok(), stored.get_i32("jwtTokenExpiresInSeconds").ok()),
        (Some(5000), Some(3600))
    );
    let plain_of = |stored: &Document, field: &str| {
        am_crypto::fixed_iv::decrypt(stored.get_str(field).unwrap_or_default(), crate::testing::DB_KEY)
            .unwrap_or_default()
    };
    assert_eq!(plain_of(&stored, "universalLoginCaptcha"), "always");
    assert_eq!(plain_of(&stored, "rootUserCommunicationToken"), "the token of another program");
    // Settings which are not well are not saved.
    let refused = ask(
        settings::Name::Set,
        "PUT",
        Bson::Document(doc! { "logRemoveSchedulerInterval": "never", "maxLogsCount": 1 }),
    )
    .await
    .expect_err("refused");
    assert_eq!(errors(refused), [(400, "Please provide valid settings.".to_owned())]);
    assert_eq!(root_settings(&app).await.get_i32("maxLogsCount").ok(), Some(5000));
    for body in [Bson::Null, Bson::Undefined] {
        assert_eq!(
            errors(ask(settings::Name::Set, "PUT", body).await.expect_err("refused")),
            [(400, "Please provide the settings.".to_owned())]
        );
    }
    // Nothing to set : nothing is written.
    let nothing = ask(settings::Name::Set, "PUT", Bson::Document(doc! {})).await.expect("answered");
    assert_eq!(nothing.as_document().and_then(|answer| answer.get_bool("acknowledged").ok()), Some(false));
    // The settings as they are read now : every secret encrypted for the way.
    let read = ask(settings::Name::Get, "GET", Bson::Undefined).await.expect("the settings");
    let read = read.as_document().expect("the settings");
    assert_eq!(from_the_way(read.get_str("universalLoginCaptcha").expect("sent")), "always");

    // The administrator reads, checks and saves nothing of it.
    for (name, method) in [(settings::Name::Get, "GET"), (settings::Name::Set, "PUT"), (settings::Name::Verify, "POST")]
    {
        let refused =
            settings::handle(&app, &request(method, Bson::Document(doc! { "maxLogsCount": 1 })), name, Some(&admin))
                .await
                .expect_err("refused");
        assert_eq!(errors(refused), [(403, ONLY_ROOT.to_owned())]);
    }
    assert_eq!(root_settings(&app).await.get_i32("maxLogsCount").ok(), Some(5000));
    crate::testing::drop_database(&app).await;
}

/// The text of the captcha a key stands for, as the sign in looks it up.
async fn captcha_text(app: &App, key: &str) -> String {
    let kept = crate::kv::get(app, &captcha::key_of(key)).await.expect("the captcha is kept");
    serde_json::from_str::<serde_json::Value>(&kept)
        .ok()
        .and_then(|kept| kept["text"].as_str().map(str::to_owned))
        .expect("its text")
}

/// A sign in with a new captcha : what the route answers.
async fn sign_in(app: &Arc<App>, email: &str, password: &str) -> Result<Bson, Thrown> {
    let drawn =
        users::handle(app, &request("POST", Bson::Undefined), users::Name::Captcha, None).await.expect("a captcha");
    let drawn = drawn.as_document().expect("a captcha");
    assert!(drawn.get_str("data").is_ok_and(|picture| picture.contains("<svg")), "the captcha is a picture");
    let key = drawn.get_str("key").expect("a key").to_owned();
    let body = doc! { "email": email, "password": for_the_way(password), "captchaKey": key.as_str(), "captcha": captcha_text(app, &key).await };
    // From an address of this run : the sign ins which fail are counted by address, for a quarter of an hour.
    static HERE: std::sync::LazyLock<String> = std::sync::LazyLock::new(address);
    let mut asked = request("POST", Bson::Document(body));
    asked.remote_ip.clone_from(&HERE);
    users::handle(app, &asked, users::Name::Login, None).await
}

fn field<'a>(answer: &'a Bson, path: &[&str]) -> Option<&'a Bson> {
    path.iter().try_fold(answer, |value, key| value.as_document()?.get(*key))
}

#[tokio::test]
async fn a_person_signs_in_with_a_captcha_a_password_and_the_second_factors_the_root_user_asks_for() {
    let Some((app, _root)) = installation("sign_in").await else { return };
    let root = person(&app, "ROOT", "root@example.com", "the root password").await;
    let admin = person(&app, "ADMIN", "maria@example.com", "the admin password").await;
    let admin_id = admin.get_str("_id").expect("an id").to_owned();
    let mfa_route = |name: users::Name, body: Document, person: Option<Document>| {
        let app = Arc::clone(&app);
        async move { users::handle(&app, &request("POST", Bson::Document(body)), name, person.as_ref()).await }
    };
    // No other test flushes the captchas and the challenges of the shared Redis while they are used.
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;

    // The captcha and the password.
    let no_captcha = doc! { "email": "maria@example.com", "password": for_the_way("the admin password"), "captchaKey": "no-such-key", "captcha": "x" };
    let refused = users::handle(&app, &request("POST", Bson::Document(no_captcha)), users::Name::Login, None)
        .await
        .expect_err("refused");
    assert_eq!(errors(refused), [(400, "Captcha expired.".to_owned())]);
    let drawn =
        users::handle(&app, &request("POST", Bson::Undefined), users::Name::Captcha, None).await.expect("a captcha");
    let key = drawn.as_document().and_then(|drawn| drawn.get_str("key").ok()).expect("a key").to_owned();
    let wrong = doc! { "email": "maria@example.com", "password": for_the_way("the admin password"), "captchaKey": key.as_str(), "captcha": "not the text" };
    let refused = users::handle(&app, &request("POST", Bson::Document(wrong)), users::Name::Login, None)
        .await
        .expect_err("refused");
    assert_eq!(errors(refused), [(400, "You have entered an invalid captcha.".to_owned())]);
    assert_eq!(
        sign_in(&app, "maria@example.com", "a wrong password").await.expect("answered"),
        Bson::Null,
        "a wrong password says nothing"
    );
    assert_eq!(
        sign_in(&app, &email_of("nobody"), "the admin password").await.expect("answered"),
        Bson::Null,
        "neither does a person who is not there"
    );
    let signed = sign_in(&app, "maria@example.com", "the admin password").await.expect("signed in");
    let access = field(&signed, &["accessToken"]).and_then(Bson::as_str).expect("a token").to_owned();
    let refresh = field(&signed, &["refreshToken"]).and_then(Bson::as_str).expect("a refresh token").to_owned();
    assert_eq!(field(&signed, &["userType"]).and_then(Bson::as_str), Some("ADMIN"));
    // The token is the one of a person of the panel.
    let claims = super::person_of_token(&app, &access).await.expect("a token of the panel");
    assert_eq!(claims.get_str("email").ok(), Some("maria@example.com"));
    assert_eq!(super::person_of_token(&app, &refresh).await.err(), Some(super::PersonRefused::Refresh));
    assert!(
        super::person_of_token(&app, "").await.is_err() && super::person_of_token(&app, "not.a.token").await.is_err()
    );
    // A new pair of tokens for the refresh token; an access token is no refresh token.
    let renewed =
        mfa_route(users::Name::RefreshToken, doc! { "refreshToken": refresh.as_str() }, None).await.expect("renewed");
    let renewed_access = field(&renewed, &["accessToken"]).and_then(Bson::as_str).expect("a new token").to_owned();
    assert!(super::person_of_token(&app, &renewed_access).await.is_ok(), "the new token is one of the panel");
    let refused = mfa_route(users::Name::RefreshToken, doc! { "refreshToken": access.as_str() }, None)
        .await
        .expect_err("refused");
    assert_eq!(errors(refused)[0].0, 400);
    assert!(mfa_route(users::Name::RefreshToken, doc! { "refreshToken": "junk" }, None).await.is_err());
    // Who is signed in, encrypted for the browser.
    let mut asked = request("GET", Bson::Undefined);
    asked.query = Bson::Document(doc! { "id": admin_id.as_str() });
    let info = users::handle(&app, &asked, users::Name::UserInfo, Some(&admin)).await.expect("the person");
    let info = from_the_way(info.as_str().expect("encrypted"));
    assert!(info.contains("maria@example.com") && !info.contains("totpSecret"), "{info}");

    // No second factor is asked for yet.
    let status = users::handle(&app, &request("GET", Bson::Undefined), users::Name::MfaStatus, Some(&admin))
        .await
        .expect("the factors");
    assert_eq!(field(&status, &["totpEnabled"]), Some(&Bson::Boolean(false)), "{status}");
    let nobody =
        users::handle(&app, &request("GET", Bson::Undefined), users::Name::MfaStatus, None).await.expect_err("refused");
    assert_eq!(errors(nobody), [(401, "Unable to identify the signed in user.".to_owned())]);

    // The root user asks for an authenticator app : a person without one links it at the sign in, with a code of it.
    settings::handle(
        &app,
        &request("PUT", Bson::Document(doc! { "totpLoginEnabled": true })),
        settings::Name::Set,
        Some(&root),
    )
    .await
    .expect("saved");
    let challenged = sign_in(&app, "maria@example.com", "the admin password").await.expect("a challenge");
    let challenge = field(&challenged, &["mfaChallenge"])
        .and_then(Bson::as_document)
        .cloned()
        .unwrap_or_else(|| panic!("a second step : {challenged}"));
    let token = challenge.get_str("mfaToken").expect("a token").to_owned();
    assert_eq!(challenge.get_str("stage").ok(), Some("ENROLL_TOTP"), "{challenge}");
    assert_eq!(challenge.get_array("availableMethods").ok(), Some(&vec![Bson::from("TOTP")]), "{challenge}");
    let secret = challenge.get_str("totpSecret").expect("the secret of the app").replace(' ', "");
    let now = || bson::DateTime::now().timestamp_millis();
    let code = || totp::code_at(&secret, now()).expect("a code");
    // A wrong code counts ; a challenge nobody made is over.
    let right = code();
    let wrong = if right == "000000" { "111111" } else { "000000" };
    let refused =
        mfa_route(users::Name::MfaVerify, doc! { "mfaToken": token.as_str(), "method": "TOTP", "code": wrong }, None)
            .await
            .expect_err("refused");
    assert!(errors(refused)[0].1.to_lowercase().contains("code"), "a wrong code is said");
    let refused = mfa_route(
        users::Name::MfaVerify,
        doc! { "mfaToken": "no-such-challenge", "method": "TOTP", "code": code() },
        None,
    )
    .await
    .expect_err("refused");
    assert_eq!(errors(refused), [(401, "Your verification session has expired. Please sign in again.".to_owned())]);
    let signed =
        mfa_route(users::Name::MfaVerify, doc! { "mfaToken": token.as_str(), "method": "TOTP", "code": code() }, None)
            .await
            .expect("signed in");
    assert!(field(&signed, &["accessToken"]).is_some(), "{signed}");
    // Its session says the second factor it was proven with ; the sign in with the password alone said the password.
    let session = field(&signed, &[users::sessions::CLAIM]).and_then(Bson::as_str).expect("a session").to_owned();
    let kept = users::sessions::kept(&app, doc! { "_id": session.as_str() }).await;
    assert_eq!(kept.first().and_then(|kept| kept.get_str("method").ok()), Some("TOTP"));
    let first = users::sessions::kept(&app, doc! { "method": "PASSWORD" }).await;
    assert!(!first.is_empty(), "the sign in before the second factors were asked for");
    // The first time a person proves a second factor it gets its recovery codes, once.
    let codes: Vec<String> = field(&signed, &["recoveryCodes"])
        .and_then(Bson::as_array)
        .map(|codes| codes.iter().filter_map(|code| code.as_str().map(str::to_owned)).collect())
        .unwrap_or_default();
    assert_eq!(codes.len(), 10, "{signed}");
    // The challenge is spent.
    assert!(
        mfa_route(users::Name::MfaVerify, doc! { "mfaToken": token.as_str(), "method": "TOTP", "code": code() }, None)
            .await
            .is_err()
    );
    let status = users::handle(&app, &request("GET", Bson::Undefined), users::Name::MfaStatus, Some(&admin))
        .await
        .expect("the factors");
    assert_eq!(field(&status, &["totpEnabled"]), Some(&Bson::Boolean(true)), "{status}");
    // The sign in asks for the app now.
    let challenged = sign_in(&app, "maria@example.com", "the admin password").await.expect("a challenge");
    assert_eq!(field(&challenged, &["mfaChallenge", "stage"]).and_then(Bson::as_str), Some("VERIFY"));
    let token = field(&challenged, &["mfaChallenge", "mfaToken"]).and_then(Bson::as_str).expect("a token").to_owned();
    let signed =
        mfa_route(users::Name::MfaVerify, doc! { "mfaToken": token.as_str(), "method": "TOTP", "code": code() }, None)
            .await
            .expect("signed in");
    assert!(field(&signed, &["accessToken"]).is_some());
    // A recovery code passes once.
    let challenged = sign_in(&app, "maria@example.com", "the admin password").await.expect("a challenge");
    let token = field(&challenged, &["mfaChallenge", "mfaToken"]).and_then(Bson::as_str).expect("a token").to_owned();
    mfa_route(
        users::Name::MfaVerify,
        doc! { "mfaToken": token.as_str(), "method": "RECOVERY_CODE", "code": codes[0].as_str() },
        None,
    )
    .await
    .expect("signed in with a recovery code");
    let challenged = sign_in(&app, "maria@example.com", "the admin password").await.expect("a challenge");
    let token = field(&challenged, &["mfaChallenge", "mfaToken"]).and_then(Bson::as_str).expect("a token").to_owned();
    assert!(
        mfa_route(
            users::Name::MfaVerify,
            doc! { "mfaToken": token.as_str(), "method": "RECOVERY_CODE", "code": codes[0].as_str() },
            None
        )
        .await
        .is_err(),
        "a spent code"
    );
    // New recovery codes; the app is unlinked with a code of it.
    let again =
        mfa_route(users::Name::MfaRegenerateRecoveryCodes, doc! {}, Some(admin.clone())).await.expect("new codes");
    assert_eq!(field(&again, &["recoveryCodes"]).and_then(Bson::as_array).map(Vec::len), Some(10));
    // While the root user asks for the app it can not be unlinked; after, it is, with a code of it.
    let required = mfa_route(users::Name::MfaDisableTotp, doc! { "code": code() }, Some(admin.clone()))
        .await
        .expect_err("refused");
    assert_eq!(
        errors(required),
        [(403, "Your administrator requires an authenticator app, so it cannot be removed.".to_owned())]
    );
    settings::handle(
        &app,
        &request("PUT", Bson::Document(doc! { "totpLoginEnabled": false })),
        settings::Name::Set,
        Some(&root),
    )
    .await
    .expect("saved");
    if code() != "000000" {
        let wrong = mfa_route(users::Name::MfaDisableTotp, doc! { "code": "000000" }, Some(admin.clone()))
            .await
            .expect_err("refused");
        assert_eq!(errors(wrong), [(400, "That code is not correct. Enter a current code to confirm.".to_owned())]);
    }
    let off =
        mfa_route(users::Name::MfaDisableTotp, doc! { "code": code() }, Some(admin.clone())).await.expect("unlinked");
    assert_eq!(field(&off, &["totpEnabled"]), Some(&Bson::Boolean(false)));
    let none = mfa_route(users::Name::MfaDisableTotp, doc! { "code": code() }, Some(admin.clone()))
        .await
        .expect_err("refused");
    assert_eq!(errors(none), [(400, "No authenticator app is linked to this account.".to_owned())]);
    // Linked again from the page of the person : a new secret, confirmed with a code of it. The person has its recovery
    // codes already.
    let setup = mfa_route(users::Name::MfaSetupTotp, doc! {}, Some(admin.clone())).await.expect("a secret");
    let secret =
        field(&setup, &["secret"]).and_then(Bson::as_str).unwrap_or_else(|| panic!("a secret : {setup}")).to_owned();
    let confirmed = mfa_route(
        users::Name::MfaConfirmTotp,
        doc! { "secret": secret.as_str(), "code": totp::code_at(&secret, now()).expect("a code") },
        Some(admin.clone()),
    )
    .await
    .expect("confirmed");
    assert_eq!(
        field(&confirmed, &["recoveryCodes"]).and_then(Bson::as_array).map(Vec::len),
        Some(0),
        "the person has its recovery codes already : {confirmed}"
    );
    crate::testing::drop_database(&app).await;
}

const CAPTCHA_EXPIRED: &str = "Captcha expired.";
const CAPTCHA_INVALID: &str = "You have entered an invalid captcha.";
const TOO_MANY_SIGN_INS: &str = "Too many failed sign in attempts. Please wait a few minutes and try again.";
const TOO_MANY_CODES: &str = "Too many failed verification attempts. Please wait a few minutes and try again.";
const CHALLENGE_EXPIRED: &str = "Your verification session has expired. Please sign in again.";

/// A captcha kept as the route of the captchas keeps one, without its picture : for the tests which sign in often.
/// Gives its key and what a person would type.
async fn kept_captcha(app: &App) -> (String, String) {
    let key = captcha::new_key();
    assert!(crate::kv::set(app, &captcha::key_of(&key), r#"{"text":"AbC234"}"#, 180).await, "the captcha is kept");
    (key, "abc234".to_owned())
}

/// Who a request comes from : the other end of its connection, and what a proxy says it saw (empty for none).
#[derive(Debug, Clone, Copy, Default)]
struct From<'a> {
    peer: &'a str,
    forwarded: &'a str,
}

/// Some random letters : what is counted in the Redis of the tests (the tries at an email, the sign ins which
/// failed from an address) is counted for a quarter of an hour, over every test and every run of them. An email and
/// an address of their own keep a test from the counts of the others, and a run from the ones before it.
fn some_letters() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

/// An email nobody else signs in with.
fn email_of(name: &str) -> String {
    format!("{name}.{}@example.com", some_letters())
}

/// An address nobody else comes from (of the addresses kept for examples, `2001:db8::/32`).
fn address() -> String {
    let letters = some_letters();
    format!(
        "2001:db8:{}:{}:{}:{}:{}:{}",
        &letters[..4],
        &letters[4..8],
        &letters[8..12],
        &letters[12..16],
        &letters[16..20],
        &letters[20..24]
    )
}

/// A sign in with what it sends : the email as it is, its password, the key and the text of its captcha.
async fn sign_in_as(
    app: &Arc<App>,
    email: Bson,
    password: &str,
    captcha: (&str, &str),
    from: From<'_>,
) -> Result<Bson, Thrown> {
    let body =
        doc! { "email": email, "password": for_the_way(password), "captchaKey": captcha.0, "captcha": captcha.1 };
    let mut asked = request("POST", Bson::Document(body));
    asked.remote_ip = from.peer.to_owned();
    if !from.forwarded.is_empty() {
        asked.headers = doc! { "x-forwarded-for": from.forwarded };
    }
    users::handle(app, &asked, users::Name::Login, None).await
}

/// A sign in with a captcha which is kept, from an address.
async fn try_as(app: &Arc<App>, email: &str, password: &str, peer: &str) -> Result<Bson, Thrown> {
    let (key, text) = kept_captcha(app).await;
    sign_in_as(app, Bson::String(email.to_owned()), password, (&key, &text), From { peer, forwarded: "" }).await
}

fn is_signed_in(answer: &Bson) -> bool {
    field(answer, &["accessToken"]).and_then(Bson::as_str).is_some_and(|token| !token.is_empty())
}

/// A captcha stayed valid after a wrong password : whoever read it once could try every password with it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_captcha_is_good_for_one_sign_in_whatever_comes_of_it() {
    let Some((app, _root)) = installation("captcha_once").await else { return };
    let email = email_of("maria");
    person(&app, "ADMIN", &email, "the admin password").await;
    let maria = || Bson::String(email.clone());
    let expired = [(400, CAPTCHA_EXPIRED.to_owned())];
    let here = address();
    let from = From { peer: &here, forwarded: "" };
    // No other test flushes the captchas of the shared Redis while they are used.
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;

    // A wrong password spends the captcha : with the right password, the same captcha is no captcha any more.
    let (key, text) = kept_captcha(&app).await;
    let wrong = sign_in_as(&app, maria(), "a wrong password", (&key, &text), from).await.expect("answered");
    assert_eq!(wrong, Bson::Null);
    assert_eq!(crate::kv::get(&app, &captcha::key_of(&key)).await, None, "the captcha is gone");
    let again = sign_in_as(&app, maria(), "the admin password", (&key, &text), from).await.expect_err("refused");
    assert_eq!(errors(again), expired);

    // So does a text which is not the one of the picture : a picture is read once.
    let (key, text) = kept_captcha(&app).await;
    let misread = sign_in_as(&app, maria(), "the admin password", (&key, "not it"), from).await.expect_err("refused");
    assert_eq!(errors(misread), [(400, CAPTCHA_INVALID.to_owned())]);
    let again = sign_in_as(&app, maria(), "the admin password", (&key, &text), from).await.expect_err("refused");
    assert_eq!(errors(again), expired);

    // And a sign in which goes through : nobody signs in a second time with its captcha.
    let (key, text) = kept_captcha(&app).await;
    let signed = sign_in_as(&app, maria(), "the admin password", (&key, &text), from).await.expect("signed in");
    assert!(is_signed_in(&signed), "{signed}");
    let again = sign_in_as(&app, maria(), "the admin password", (&key, &text), from).await.expect_err("refused");
    assert_eq!(errors(again), expired);

    // A captcha which was drawn is spent the same way.
    let drawn =
        users::handle(&app, &request("POST", Bson::Undefined), users::Name::Captcha, None).await.expect("drawn");
    let key = field(&drawn, &["key"]).and_then(Bson::as_str).expect("a key").to_owned();
    let text = captcha_text(&app, &key).await;
    let wrong = sign_in_as(&app, maria(), "a wrong password", (&key, &text), from).await.expect("answered");
    assert_eq!(wrong, Bson::Null);
    let again = sign_in_as(&app, maria(), "the admin password", (&key, &text), from).await.expect_err("refused");
    assert_eq!(errors(again), expired);

    // Of the sign ins which bring one captcha at the same moment, one is looked at.
    let (key, text) = kept_captcha(&app).await;
    let together: Vec<_> = (0..20)
        .map(|_| {
            let (app, key, text, email, here) = (Arc::clone(&app), key.clone(), text.clone(), maria(), here.clone());
            tokio::spawn(async move {
                let from = From { peer: &here, forwarded: "" };
                sign_in_as(&app, email, "the admin password", (&key, &text), from).await
            })
        })
        .collect();
    let (mut signed, mut refused) = (0, 0);
    for one in together {
        match one.await.expect("answered") {
            Ok(answer) => {
                assert!(is_signed_in(&answer), "{answer}");
                signed += 1;
            }
            Err(thrown) => {
                assert_eq!(errors(thrown), expired);
                refused += 1;
            }
        }
    }
    assert_eq!((signed, refused), (1, 19));

    // What can be the key of no captcha is not asked of Redis, and is no captcha.
    for key in ["7".repeat(65), "1 2".to_owned(), "captcha:*".to_owned(), String::new()] {
        let nowhere =
            sign_in_as(&app, maria(), "the admin password", (&key, "abc234"), from).await.expect_err("refused");
        assert_eq!(errors(nowhere), expired, "{key}");
    }
    crate::testing::drop_database(&app).await;
}

/// The password of a person could be tried without end : nothing counted the tries.
#[tokio::test]
async fn the_passwords_tried_at_a_person_are_counted_and_then_refused() {
    let token = ("--ACCESS_TOKEN", "the token of the process");
    let Some((app, _root)) = installation_with("password_tries", &[token]).await else { return };
    let (maria, ada, grace, nobody) = (email_of("maria"), email_of("ada"), email_of("grace"), email_of("nobody"));
    for (email, password) in
        [(&maria, "the admin password"), (&ada, "the password of ada"), (&grace, "the password of grace")]
    {
        person(&app, "ADMIN", email, password).await;
    }
    let too_many = [(401, TOO_MANY_SIGN_INS.to_owned())];
    let (office, elsewhere) = (address(), address());
    // No other test flushes the counts of the shared Redis, or the captcha of a sign in, until this one ends.
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;

    // Ten tries in a quarter of an hour are looked at : a wrong password is answered with nothing, as ever.
    for _ in 0..10 {
        assert_eq!(try_as(&app, &maria, "a wrong password", &office).await.expect("answered"), Bson::Null);
    }
    // The eleventh is refused before its password is looked at : the right one too, from anywhere, and however the
    // email is written.
    let refused = try_as(&app, &maria, "the admin password", &office).await.expect_err("refused");
    assert_eq!(errors(refused), too_many);
    let shouted = format!("  {} ", maria.to_uppercase());
    let refused = try_as(&app, &shouted, "the admin password", &elsewhere).await.expect_err("refused");
    assert_eq!(errors(refused), too_many);

    // A person who is not there is counted the same way : what is refused tells nothing about who has an account.
    for _ in 0..10 {
        assert_eq!(try_as(&app, &nobody, "a password", &office).await.expect("answered"), Bson::Null);
    }
    let refused = try_as(&app, &nobody, "a password", &office).await.expect_err("refused");
    assert_eq!(errors(refused), too_many);

    // Another person signs in meanwhile.
    let signed = try_as(&app, &ada, "the password of ada", &office).await.expect("signed in");
    assert!(is_signed_in(&signed), "{signed}");

    // A right password forgets the tries before it : nine wrong ones, twice, are no ten.
    for _ in 0..2 {
        for _ in 0..9 {
            assert_eq!(try_as(&app, &grace, "a wrong password", &office).await.expect("answered"), Bson::Null);
        }
        let signed = try_as(&app, &grace, "the password of grace", &office).await.expect("signed in");
        assert!(is_signed_in(&signed), "{signed}");
    }

    // The quarter of an hour began with the first try, and ends by itself.
    let counted_as = am_crypto::hash::sha256_hex(maria.as_bytes());
    let key = format!("AM:temp:internal:login-throttle:account:{}", &counted_as[..32]);
    assert_eq!(crate::kv::get(&app, &key).await.as_deref(), Some("12"), "every try was counted, also the refused");
    let mut asked = redis::cmd("TTL");
    asked.arg(&key);
    let mut connection = app.events.connection().await.expect("a connection");
    let left: i64 = asked.query_async(&mut connection).await.expect("answered");
    assert!((1..=900).contains(&left), "{left}");

    // Who holds the access token of the process needs no captcha and is not counted : it may do everything already.
    let trusted = |password: &'static str| {
        let (app, email) = (Arc::clone(&app), maria.clone());
        async move {
            let body =
                doc! { "email": email, "password": for_the_way(password), "captcha": "the token of the process" };
            users::handle(&app, &request("POST", Bson::Document(body)), users::Name::Login, None).await
        }
    };
    for _ in 0..15 {
        assert_eq!(trusted("a wrong password").await.expect("answered"), Bson::Null);
    }
    let signed = trusted("the admin password").await.expect("signed in");
    assert!(is_signed_in(&signed), "{signed}");
    assert_eq!(crate::kv::get(&app, &key).await.as_deref(), Some("12"), "and its tries leave the count as it is");

    // Once the quarter of an hour is over, the person signs in again.
    crate::kv::remove(&app, &[&key]).await;
    let signed = try_as(&app, &maria, "the admin password", &office).await.expect("signed in");
    assert!(is_signed_in(&signed), "{signed}");
    crate::testing::drop_database(&app).await;
}

/// A few passwords tried on many people : no count of one person sees it, the count of the address does.
#[tokio::test]
async fn the_sign_ins_which_fail_from_one_address_are_counted_and_then_refused() {
    let Some((app, _root)) = installation("sign_ins_of_an_address").await else { return };
    let email = email_of("maria");
    person(&app, "ADMIN", &email, "the admin password").await;
    let too_many = [(401, TOO_MANY_SIGN_INS.to_owned())];
    let (sprayer, elsewhere) = (address(), address());
    // No other test flushes the count of the shared Redis, or the captcha of a sign in, until this one ends.
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;

    // A hundred sign ins fail from one address, each for another person.
    for at in 0..100 {
        let failed = try_as(&app, &email_of("somebody"), "Spring2026!", &sprayer).await.expect("answered");
        assert_eq!(failed, Bson::Null, "{at}");
    }
    // Every sign in from that address is refused then : also one with the right password.
    let refused = try_as(&app, &email, "the admin password", &sprayer).await.expect_err("refused");
    assert_eq!(errors(refused), too_many);
    // The address is the one a proxy of this machine saw, whatever its caller said before it.
    let (key, text) = kept_captcha(&app).await;
    let said = format!("198.51.100.200, {sprayer}");
    let behind = From { peer: "127.0.0.1", forwarded: &said };
    let maria = || Bson::String(email.clone());
    let refused = sign_in_as(&app, maria(), "the admin password", (&key, &text), behind).await.expect_err("refused");
    assert_eq!(errors(refused), too_many);

    // From another address the person signs in : and a caller which reaches the server itself is not believed
    // when it says it is somebody else.
    let signed = try_as(&app, &email, "the admin password", &elsewhere).await.expect("signed in");
    assert!(is_signed_in(&signed), "{signed}");
    let (key, text) = kept_captcha(&app).await;
    let says = From { peer: &elsewhere, forwarded: &sprayer };
    let signed = sign_in_as(&app, maria(), "the admin password", (&key, &text), says).await.expect("signed in");
    assert!(is_signed_in(&signed), "{signed}");
    crate::testing::drop_database(&app).await;
}

/// An email which was an object was a condition for the database : `{ "$regex": "^m" }` signed in « the first
/// person whose email begins with m », with a password to guess.
#[tokio::test]
async fn who_signs_in_is_named_by_a_text() {
    let Some((app, _root)) = installation("email_is_a_text").await else { return };
    let email = email_of("maria");
    person(&app, "ADMIN", &email, "the admin password").await;
    let invalid = [(400, "Please provide a valid email.".to_owned())];
    let here = address();
    let from = From { peer: &here, forwarded: "" };
    // No other test flushes the captchas of the shared Redis while they are used.
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    for email in [
        bson::bson!({ "$regex": "^m" }),
        bson::bson!({ "$ne": null }),
        bson::bson!({ "$gt": "" }),
        bson::bson!({ "$in": [email.as_str()] }),
        bson::bson!([email.as_str()]),
        Bson::Int32(5),
        Bson::Boolean(true),
        Bson::Null,
        Bson::Undefined,
        Bson::String(String::new()),
        Bson::String("  \n\t".to_owned()),
        Bson::String(format!("{}@example.com", "m".repeat(320))),
    ] {
        let (key, text) = kept_captcha(&app).await;
        let refused =
            sign_in_as(&app, email.clone(), "the admin password", (&key, &text), from).await.expect_err("refused");
        assert_eq!(errors(refused), invalid, "{email:?}");
    }
    // So is a sign in which names nobody at all.
    let (key, text) = kept_captcha(&app).await;
    let body = doc! { "password": for_the_way("the admin password"), "captchaKey": key, "captcha": text };
    let refused = users::handle(&app, &request("POST", Bson::Document(body)), users::Name::Login, None)
        .await
        .expect_err("refused");
    assert_eq!(errors(refused), invalid);

    // The blanks around an email are no part of it, as the people are stored.
    let (key, text) = kept_captcha(&app).await;
    let spaced = Bson::String(format!("  {email}\n"));
    let signed = sign_in_as(&app, spaced, "the admin password", (&key, &text), from).await.expect("signed in");
    assert!(is_signed_in(&signed), "{signed}");
    // An email is found as it is stored, in its capitals and small letters.
    let other = try_as(&app, &email.to_uppercase(), "the admin password", &here).await.expect("answered");
    assert_eq!(other, Bson::Null);
    crate::testing::drop_database(&app).await;
}

/// A stored captcha of the root user which could not be read let a sign in through which sent no captcha at all.
#[tokio::test]
async fn the_captcha_of_the_root_user_is_taken_only_when_it_is_sent() {
    let Some((app, _root)) = installation("universal_captcha").await else { return };
    let root = person(&app, "ROOT", "root@example.com", "the root password").await;
    let email = email_of("maria");
    person(&app, "ADMIN", &email, "the admin password").await;
    let here = address();
    let set = |captcha: &'static str| {
        let (app, root) = (Arc::clone(&app), root.clone());
        async move {
            let body = doc! { "universalLoginCaptcha": for_the_way(captcha) };
            settings::handle(&app, &request("PUT", Bson::Document(body)), settings::Name::Set, Some(&root))
                .await
                .expect("saved");
        }
    };
    let try_with = |captcha: Option<&'static str>, password: &'static str| {
        let (app, email, here) = (Arc::clone(&app), email.clone(), here.clone());
        async move {
            let mut body = doc! { "email": email, "password": for_the_way(password) };
            if let Some(captcha) = captcha {
                body.insert("captcha", captcha);
            }
            let mut asked = request("POST", Bson::Document(body));
            asked.remote_ip = here;
            users::handle(&app, &asked, users::Name::Login, None).await
        }
    };
    let invalid = [(400, CAPTCHA_INVALID.to_owned())];
    set("always").await;

    // The captcha of the root user signs in, without one which was drawn.
    let signed = try_with(Some("always"), "the admin password").await.expect("signed in");
    assert!(is_signed_in(&signed), "{signed}");
    // Another text does not, and neither does none.
    for captcha in [Some("Always"), Some("always "), Some(""), None] {
        let refused = try_with(captcha, "the admin password").await.expect_err("refused");
        assert_eq!(errors(refused), invalid, "{captcha:?}");
    }

    // A stored captcha nobody can read is no captcha : it is not the same as a captcha which was not sent.
    let settings_of_root = app.meta.database().collection::<Document>(collection::ROOT_USER_SETTINGS);
    settings_of_root
        .update_one(doc! { "active": true }, doc! { "$set": { "universalLoginCaptcha": "not what was encrypted" } })
        .await
        .expect("written");
    app.meta.cache().invalidate(collection::ROOT_USER_SETTINGS);
    for captcha in [None, Some(""), Some("always"), Some("not what was encrypted")] {
        let refused = try_with(captcha, "the admin password").await.expect_err("refused");
        assert_eq!(errors(refused), invalid, "{captcha:?}");
    }

    // It is one captcha for every try : the passwords tried with it are counted like any others.
    set("always").await;
    for _ in 0..10 {
        assert_eq!(try_with(Some("always"), "a wrong password").await.expect("answered"), Bson::Null);
    }
    let refused = try_with(Some("always"), "the admin password").await.expect_err("refused");
    assert_eq!(errors(refused), [(401, TOO_MANY_SIGN_INS.to_owned())]);
    crate::testing::drop_database(&app).await;
}

/// The tries at the codes of a second step were read, then written one higher : the tries which came at the same
/// moment all read the same number, and counted as one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_codes_of_a_second_step_are_counted_one_by_one_however_many_come_together() {
    let Some((app, _root)) = installation("codes_together").await else { return };
    let root = person(&app, "ROOT", "root@example.com", "the root password").await;
    let email = email_of("maria");
    let maria = person(&app, "ADMIN", &email, "the admin password").await;
    let throttle = format!("AM:temp:internal:mfa-login-throttle:{}", maria.get_str("_id").expect("an id"));
    settings::handle(
        &app,
        &request("PUT", Bson::Document(doc! { "totpLoginEnabled": true })),
        settings::Name::Set,
        Some(&root),
    )
    .await
    .expect("saved");
    // The person links an authenticator app : its first recovery codes come with it.
    let linked = |name: users::Name, body: Document| {
        let (app, maria) = (Arc::clone(&app), maria.clone());
        async move { users::handle(&app, &request("POST", Bson::Document(body)), name, Some(&maria)).await }
    };
    let setup = linked(users::Name::MfaSetupTotp, doc! {}).await.expect("a secret");
    let secret = field(&setup, &["secret"]).and_then(Bson::as_str).expect("a secret").to_owned();
    let now = || bson::DateTime::now().timestamp_millis();
    let code_of_app = || totp::code_at(&secret, now()).expect("a code");
    let confirmed = linked(users::Name::MfaConfirmTotp, doc! { "secret": secret.as_str(), "code": code_of_app() })
        .await
        .expect("confirmed");
    let recovery_codes: Vec<String> = field(&confirmed, &["recoveryCodes"])
        .and_then(Bson::as_array)
        .map(|codes| codes.iter().filter_map(Bson::as_str).map(str::to_owned).collect())
        .unwrap_or_default();
    assert_eq!(recovery_codes.len(), 10, "{confirmed}");

    // A sign in up to its second step : the token of its challenge.
    let challenge = || {
        let (app, email) = (Arc::clone(&app), email.clone());
        async move {
            let challenged = sign_in(&app, &email, "the admin password").await.expect("a challenge");
            let token = field(&challenged, &["mfaChallenge", "mfaToken"]).and_then(Bson::as_str);
            token.unwrap_or_else(|| panic!("a second step : {challenged}")).to_owned()
        }
    };
    let verify = |token: &str, method: &'static str, code: &str| {
        let (app, token, code) = (Arc::clone(&app), token.to_owned(), code.to_owned());
        async move {
            let body = doc! { "mfaToken": token, "method": method, "code": code };
            users::handle(&app, &request("POST", Bson::Document(body)), users::Name::MfaVerify, None).await
        }
    };
    let counted = || {
        let (app, throttle) = (Arc::clone(&app), throttle.clone());
        async move { crate::kv::get(&app, &throttle).await.and_then(|count| count.parse::<i64>().ok()).unwrap_or(0) }
    };
    let wrong_for = |code: &str| if code == "000000" { "111111" } else { "000000" };
    // What twenty wrong codes at the same moment are answered.
    let flood = |token: String, wrong: &'static str| {
        let verify = &verify;
        async move {
            let together: Vec<_> = (0..20).map(|_| tokio::spawn(verify(&token, "TOTP", wrong))).collect();
            let mut said = Vec::new();
            for one in together {
                said.push(errors(one.await.expect("answered").expect_err("refused"))[0].1.clone());
            }
            said
        }
    };
    let is_over = |said: &str| said == "Too many incorrect codes. Please sign in again." || said == CHALLENGE_EXPIRED;
    // No other test flushes the challenges and the counts of the shared Redis while they are used.
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;

    // Twenty wrong codes at the same moment : a challenge has five tries, and five are looked at.
    let token = challenge().await;
    let code = code_of_app();
    let said = flood(token.clone(), wrong_for(&code)).await;
    let looked_at = said.iter().filter(|said| said.starts_with("That code is not correct.")).count();
    assert_eq!(looked_at, 4, "four tries were told how many are left, the fifth was the last : {said:?}");
    assert!(said.iter().all(|said| said.starts_with("That code is not correct.") || is_over(said)), "{said:?}");
    assert_eq!(counted().await, 5, "five tries count for the person, not twenty and not one");
    // The challenge is over : its right code signs nobody in.
    let refused = verify(&token, "TOTP", &code_of_app()).await.expect_err("refused");
    assert_eq!(errors(refused), [(401, CHALLENGE_EXPIRED.to_owned())]);

    // A new sign in gives a new challenge, and no new tries past the ten a person has in a quarter of an hour.
    let token = challenge().await;
    let said = flood(token, wrong_for(&code_of_app())).await;
    assert_eq!(said.iter().filter(|said| said.starts_with("That code is not correct.")).count(), 4, "{said:?}");
    assert_eq!(counted().await, 10);
    let token = challenge().await;
    let refused = verify(&token, "TOTP", &code_of_app()).await.expect_err("refused");
    assert_eq!(errors(refused), [(401, TOO_MANY_CODES.to_owned())], "the right code too");
    assert_eq!(counted().await, 10, "what is refused for the person is no try");

    // Once the quarter of an hour is over, a wrong code is counted and the right one forgets it.
    crate::kv::remove(&app, &[&throttle]).await;
    let refused = verify(&token, "TOTP", wrong_for(&code_of_app())).await.expect_err("refused");
    assert_eq!(errors(refused), [(401, "That code is not correct. 4 attempts remaining.".to_owned())]);
    assert_eq!(counted().await, 1);
    // A right code sent three times at the same moment signs in once.
    let code = code_of_app();
    let together: Vec<_> = (0..3).map(|_| tokio::spawn(verify(&token, "TOTP", &code))).collect();
    let mut signed = 0;
    for one in together {
        match one.await.expect("answered") {
            Ok(answer) => {
                assert!(is_signed_in(&answer), "{answer}");
                signed += 1;
            }
            Err(thrown) => assert_eq!(errors(thrown), [(401, CHALLENGE_EXPIRED.to_owned())]),
        }
    }
    assert_eq!(signed, 1);

    // A recovery code is spent by one sign in : of two which bring it at the same moment, one signs in.
    crate::kv::remove(&app, &[&throttle]).await;
    let (first, second) = (challenge().await, challenge().await);
    let spent = &recovery_codes[0];
    let (first, second) = tokio::join!(
        tokio::spawn(verify(&first, "RECOVERY_CODE", spent)),
        tokio::spawn(verify(&second, "RECOVERY_CODE", spent))
    );
    let answers = [first.expect("answered"), second.expect("answered")];
    assert_eq!(answers.iter().filter(|answer| answer.as_ref().is_ok_and(is_signed_in)).count(), 1, "{answers:?}");
    let stored = users::user_by_id_from_database(&app, maria.get("_id").expect("an id"), true).await.expect("read");
    let codes = stored
        .as_ref()
        .and_then(|user| user.get_document("mfa").ok())
        .and_then(|mfa| mfa.get_array("recoveryCodes").ok());
    let used = codes.into_iter().flatten().filter(|code| field(code, &["used"]) == Some(&Bson::Boolean(true))).count();
    assert_eq!(used, 1, "one code of the ten is spent");

    // A token which can be the one of no challenge is not asked of Redis.
    for token in ["x".repeat(129), "a b".to_owned(), "mfa-challenge:*".to_owned(), String::new()] {
        let refused = verify(&token, "TOTP", "123456").await.expect_err("refused");
        assert_eq!(errors(refused), [(401, CHALLENGE_EXPIRED.to_owned())], "{token}");
    }
    crate::testing::drop_database(&app).await;
}

/// What a token says, without checking it.
fn said_by(token: &str) -> serde_json::Map<String, serde_json::Value> {
    match am_crypto::jwt::payload_of(token) {
        Some(serde_json::Value::Object(claims)) => claims,
        other => panic!("a token with claims : {other:?}"),
    }
}

/// The password of a person as the database keeps it.
async fn stored_password(app: &App, email: &str) -> String {
    let users = app.meta.database().collection::<Document>(collection::USERS);
    let person = users.find_one(doc! { "email": email }).await.expect("read").expect("the person");
    person.get_str("password").expect("a password").to_owned()
}

/// Changes a person in the database, as another process would : what this one keeps of the people is dropped.
async fn change_person(app: &App, email: &str, set: Document) {
    let users = app.meta.database().collection::<Document>(collection::USERS);
    users.update_one(doc! { "email": email }, doc! { "$set": set }).await.expect("written");
    app.meta.cache().invalidate(collection::USERS);
}

/// The tokens of a person held its password as the database keeps it, readable by whoever held a token; a refresh
/// token gave new tokens whatever had become of its person, and none at all once tokens had an audience.
#[tokio::test]
async fn the_tokens_of_a_person_say_nothing_of_its_password_and_follow_what_becomes_of_it() {
    let options = [("am__jwtOptions__audience", "the panel"), ("am__jwtOptions__subject", "people")];
    let Some((app, _root)) = installation_with("tokens_of_a_person", &options).await else { return };
    let (email, here) = (email_of("maria"), address());
    let maria = person(&app, "ADMIN", &email, "the admin password").await;
    let refresh_with = |token: String| {
        let app = Arc::clone(&app);
        async move {
            let body = doc! { "refreshToken": token };
            users::handle(&app, &request("POST", Bson::Document(body)), users::Name::RefreshToken, None).await
        }
    };
    let text_of = |answer: &Bson, name: &str| field(answer, &[name]).and_then(Bson::as_str).expect(name).to_owned();
    // No other test flushes the captchas of the shared Redis while they are used.
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;

    // Who signs in gets its tokens : of the password they hold a stamp, and the answer too.
    let signed = try_as(&app, &email, "the admin password", &here).await.expect("signed in");
    let (access, refresh) = (text_of(&signed, "accessToken"), text_of(&signed, "refreshToken"));
    let kept = stored_password(&app, &email).await;
    let stamp = text_of(&signed, "password");
    assert!(stamp.starts_with("amfp1:") && stamp.len() == 6 + 64, "{stamp}");
    assert_eq!(super::password_stamp(&app, Some(&kept)), Some(stamp.clone()));
    for held in
        [am_value::json::to_string(&signed), format!("{:?}", said_by(&access)), format!("{:?}", said_by(&refresh))]
    {
        assert!(!held.contains(&kept), "what the database keeps of the password stays there : {held}");
        assert!(!held.contains("the admin password"));
    }
    let said = said_by(&access);
    assert_eq!(said["password"], serde_json::json!(stamp));
    assert_eq!(
        (&said["aud"], &said["sub"], &said["iss"]),
        (&serde_json::json!("the panel"), &serde_json::json!("people"), &serde_json::json!("AM_JWT"))
    );
    assert!(said.get("exp").and_then(serde_json::Value::as_i64) > said.get("iat").and_then(serde_json::Value::as_i64));
    assert!(!said.contains_key("__isRefreshToken") && !said.contains_key("accessToken"));
    assert_eq!(said_by(&refresh)["accessToken"], serde_json::json!(access), "the refresh token carries its token");
    let claims = super::person_of_token(&app, &access).await.expect("a token of the panel");
    assert_eq!(claims.get_str("email").ok(), Some(email.as_str()));
    assert_eq!(super::person_of_token(&app, &refresh).await.err(), Some(super::PersonRefused::Refresh));

    // A refresh token gives new tokens, also when the tokens are signed with an audience and a subject : the old
    // ones were in the way of the new signing, and no token could be renewed.
    let renewed = refresh_with(refresh.clone()).await.expect("renewed");
    let (new_access, new_refresh) = (text_of(&renewed, "accessToken"), text_of(&renewed, "refreshToken"));
    assert!(super::person_of_token(&app, &new_access).await.is_ok(), "the new token is one of the panel");
    let said = said_by(&new_access);
    assert_eq!(
        (&said["aud"], &said["sub"], &said["password"]),
        (&serde_json::json!("the panel"), &serde_json::json!("people"), &serde_json::json!(stamp))
    );
    assert!(
        !said.contains_key("__isRefreshToken") && !said.contains_key("accessToken"),
        "a token carries no other token"
    );
    assert_eq!(said_by(&new_refresh)["accessToken"], serde_json::json!(new_access));
    assert!(refresh_with(new_refresh).await.is_ok(), "and its refresh token another pair");
    // A token is no refresh token, and what is no token is none.
    assert_eq!(errors(refresh_with(access.clone()).await.expect_err("refused"))[0].0, 400);
    assert!(refresh_with("junk".to_owned()).await.is_err() && refresh_with(String::new()).await.is_err());

    // A token signed with the same secret for another audience is not one of this installation.
    let sign = |claims: serde_json::Value, audience: Option<&str>, lifetime: f64| {
        let serde_json::Value::Object(claims) = claims else { panic!("an object") };
        let mut options = users::sign_options(&app, lifetime);
        options.audience = audience.map(|audience| serde_json::json!(audience));
        let now = bson::DateTime::now().timestamp_millis() / 1000;
        am_crypto::jwt::sign(&claims, b"jwt", &options, now).expect("signed")
    };
    let id = maria.get_str("_id").expect("an id");
    let of_maria = |password: &str| serde_json::json!({ "_id": id, "name": "maria", "userType": "ADMIN", "email": email, "password": password, "active": true, "expiresIn": null });
    for audience in [Some("another panel"), None] {
        let elsewhere = sign(of_maria(&stamp), audience, 3600.0);
        assert!(super::person_of_token(&app, &elsewhere).await.is_err(), "{audience:?}");
        let mut of_refresh = of_maria(&stamp);
        of_refresh["__isRefreshToken"] = serde_json::json!(true);
        let refused = refresh_with(sign(of_refresh, audience, 3600.0)).await.expect_err("refused");
        assert!(am_value::json::to_string(&Bson::Array(errors_as_they_are(refused))).contains("jwt audience invalid"));
    }

    // A token made before tokens carried a stamp holds the password as the database keeps it : who signed in
    // before the server was updated stays signed in, and its refresh token gives tokens of today.
    let older = sign(of_maria(&kept), Some("the panel"), 3600.0);
    assert!(super::person_of_token(&app, &older).await.is_ok());
    let mut older_refresh = of_maria(&kept);
    older_refresh["__isRefreshToken"] = serde_json::json!(true);
    older_refresh["accessToken"] = serde_json::json!(older);
    let renewed = refresh_with(sign(older_refresh.clone(), Some("the panel"), 3600.0)).await.expect("renewed");
    for name in ["accessToken", "refreshToken"] {
        let token = text_of(&renewed, name);
        assert_eq!(said_by(&token)["password"], serde_json::json!(stamp), "{name}");
        assert!(!token.contains(&kept) && !format!("{:?}", said_by(&token)).contains(&kept), "{name}");
    }
    // The stamp of another password, and what is no stamp and no password, are refused.
    for password in
        [format!("amfp1:{}", "0".repeat(64)), "amfp1:short".to_owned(), "not what the database keeps".to_owned()]
    {
        let forged = sign(of_maria(&password), Some("the panel"), 3600.0);
        assert_eq!(
            super::person_of_token(&app, &forged).await.err(),
            Some(super::PersonRefused::Text("Password changed.")),
            "{password}"
        );
    }

    // The email of a token has to be the one of the person it was made for : not of who has the email now.
    let mut of_another = of_maria(&stamp);
    of_another["_id"] = serde_json::json!(bson::oid::ObjectId::new().to_hex());
    let taken = sign(of_another, Some("the panel"), 3600.0);
    assert_eq!(super::person_of_token(&app, &taken).await.err(), Some(super::PersonRefused::Gone));

    // The password changes : the tokens made with the old one are refused, the refresh token too.
    let changed = am_crypto::fixed_iv::encrypt("another password", crate::testing::DB_KEY).expect("encrypted");
    change_person(&app, &email, doc! { "password": changed }).await;
    for token in [&access, &new_access, &older] {
        assert_eq!(
            super::person_of_token(&app, token).await.err(),
            Some(super::PersonRefused::Text("Password changed."))
        );
    }
    let refused = refresh_with(refresh.clone()).await.expect_err("refused");
    assert_eq!(errors(refused), [(401, "Password changed.".to_owned())]);
    let refused = refresh_with(sign(older_refresh, Some("the panel"), 3600.0)).await.expect_err("refused");
    assert_eq!(errors(refused), [(401, "Password changed.".to_owned())]);
    // With the new password the person signs in, and has tokens again.
    let signed = try_as(&app, &email, "another password", &here).await.expect("signed in");
    let (access, refresh) = (text_of(&signed, "accessToken"), text_of(&signed, "refreshToken"));
    assert!(super::person_of_token(&app, &access).await.is_ok());

    // The person is taken out of use : its token is refused, and its refresh token gives no new one.
    change_person(&app, &email, doc! { "active": false }).await;
    assert_eq!(super::person_of_token(&app, &access).await.err(), Some(super::PersonRefused::Gone));
    let refused = refresh_with(refresh).await.expect_err("refused");
    assert_eq!(errors(refused), [(401, "Invalid JWT token provided.".to_owned())]);
    crate::testing::drop_database(&app).await;
}

/// The errors of what was thrown, as the answer carries them.
fn errors_as_they_are(thrown: Thrown) -> Vec<Bson> {
    match thrown {
        Thrown::Errors(errors) => errors.into_iter().map(Bson::Document).collect(),
        Thrown::Exception(exception) => vec![Bson::String(exception.message.clone())],
        Thrown::NotDone(what) => vec![Bson::String(what.to_owned())],
    }
}

/// Any person who was signed in read any other one by its id, of any account : with what the database keeps of its
/// password, its settings, and the variables of its sandboxes.
#[tokio::test]
async fn a_person_reads_the_people_and_the_settings_of_its_own_account() {
    let Some((app, _root)) = installation("people_of_an_account").await else { return };
    let root = person(&app, "ROOT", &email_of("root"), "the root password").await;
    let (maria_email, dev_email, other_email) = (email_of("maria"), email_of("dev"), email_of("other"));
    let maria = person(&app, "ADMIN", &maria_email, "the admin password").await;
    let developer = person(&app, "DEVELOPER", &dev_email, "the password of the developer").await;
    let other = person(&app, "ADMIN", &other_email, "the password of another account").await;
    let id_of = |person: &Document| person.get_str("_id").expect("an id").to_owned();
    // The developer is a person of the account of maria.
    let account = bson::oid::ObjectId::parse_str(id_of(&maria)).expect("an id");
    change_person(&app, &dev_email, doc! { "user": account }).await;
    change_person(&app, &maria_email, doc! { "mfa": { "totpEnabled": true, "totpSecret": "a secret" } }).await;

    let info = |asking: Option<Document>, id: String| {
        let app = Arc::clone(&app);
        async move {
            let mut asked = request("GET", Bson::Undefined);
            asked.query = Bson::Document(doc! { "id": id });
            users::handle(&app, &asked, users::Name::UserInfo, asking.as_ref()).await
        }
    };
    let settings_of = |asking: Option<Document>, id: String| {
        let app = Arc::clone(&app);
        async move {
            let mut asked = request("GET", Bson::Undefined);
            asked.query = Bson::Document(doc! { "adminId": id });
            users::handle(&app, &asked, users::Name::Settings, asking.as_ref()).await
        }
    };
    let other_account = [(403, super::reach::PAGE_OF_OTHER_ACCOUNT.to_owned())];
    let read = |answer: Bson| from_the_way(answer.as_str().expect("encrypted for the way"));

    // A person reads itself : without its password, and without the secrets of its second factors.
    let own = read(info(Some(maria.clone()), id_of(&maria)).await.expect("the person"));
    assert!(own.contains(&maria_email), "{own}");
    assert!(!own.contains("\"password\"") && !own.contains("totpSecret") && !own.contains("a secret"), "{own}");
    assert!(!own.contains(&stored_password(&app, &maria_email).await), "{own}");
    // The people of its account, and a developer the account it is a person of.
    assert!(read(info(Some(maria.clone()), id_of(&developer)).await.expect("its developer")).contains(&dev_email));
    assert!(read(info(Some(developer.clone()), id_of(&developer)).await.expect("itself")).contains(&dev_email));
    assert!(read(info(Some(developer.clone()), id_of(&maria)).await.expect("its account")).contains(&maria_email));
    // Nobody of another account, in either direction.
    for (asking, asked) in [(&maria, &other), (&other, &maria), (&developer, &other), (&other, &developer)] {
        let refused = info(Some(asking.clone()), id_of(asked)).await.expect_err("refused");
        assert_eq!(errors(refused), other_account);
    }
    // The root user and the token of the process read everybody; an id of nobody is nobody for all.
    for asking in [Some(root.clone()), None] {
        for asked in [&maria, &developer, &other] {
            assert!(info(asking.clone(), id_of(asked)).await.is_ok());
        }
    }
    assert_eq!(read(info(Some(maria.clone()), bson::oid::ObjectId::new().to_hex()).await.expect("nobody")), "null");

    // The settings of an account : its own people, and nobody else's.
    for asking in [Some(maria.clone()), Some(developer.clone()), Some(root.clone()), None] {
        let settings = settings_of(asking, id_of(&maria)).await.expect("the settings");
        assert!(field(&settings, &["sandbox", "environments"]).is_some(), "{settings}");
    }
    for (asking, asked) in [(&other, &maria), (&maria, &other), (&developer, &other)] {
        let refused = settings_of(Some(asking.clone()), id_of(asked)).await.expect_err("refused");
        assert_eq!(errors(refused), other_account);
    }
    crate::testing::drop_database(&app).await;
}

/// What is encrypted for the database is sealed where the settings say so. A person whose password was stored as the
/// Node.js backend writes it signs in as before ; one whose password is saved again is stored sealed and signs in
/// the same ; and a sealed value which was changed in the database opens for nobody.
#[tokio::test]
async fn an_installation_which_seals_its_secrets_reads_what_was_there_and_signs_people_in() {
    let options = [("am__sealedSecrets", "true")];
    let Some((app, _root)) = installation_with("sealed_secrets", &options).await else { return };
    let key = app.settings.am.pass_db_encrypt_decrypt.clone();
    // The secret the installation made for itself when it began is sealed, and read as any other.
    let made = root_settings(&app).await;
    let secret = made.get_str("passJWTOfAPIUsers").expect("a secret").to_owned();
    assert!(am_crypto::v2::is(&secret), "{secret}");
    assert_eq!(am_crypto::fixed_iv::decrypt(&secret, &key).map(|plain| plain.len()), Ok(35));

    // A person of before : the password as the Node.js backend keeps it.
    let (email, here) = (email_of("sealed"), address());
    person(&app, "ADMIN", &email, "the admin password").await;
    // No other test flushes the captchas of the shared Redis while they are used.
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    assert!(!am_crypto::v2::is(&stored_password(&app, &email).await));
    let signed = try_as(&app, &email, "the admin password", &here).await.expect("signed in");
    assert!(is_signed_in(&signed));
    let token = |answer: &Bson| field(answer, &["accessToken"]).and_then(Bson::as_str).expect("a token").to_owned();
    let before = token(&signed);
    assert!(super::person_of_token(&app, &before).await.is_ok());

    // The password is saved again, as the page of the people saves one : it is kept sealed from then on.
    let saved = |password: &str| {
        let mut person = doc! { "password": password };
        super::hooks::simple::reencrypt_for_database(&app, true, &mut person, "password");
        person.get_str("password").expect("kept").to_owned()
    };
    let sealed = saved("the admin password");
    assert!(am_crypto::v2::is(&sealed), "{sealed}");
    change_person(&app, &email, doc! { "password": &sealed }).await;
    let signed = try_as(&app, &email, "the admin password", &here).await.expect("signed in");
    assert!(is_signed_in(&signed));
    // A sign in which is refused says nothing, or an error : it never signs in.
    let signs_in = |answer: Result<Bson, Thrown>| answer.is_ok_and(|answer| is_signed_in(&answer));
    assert!(!signs_in(try_as(&app, &email, "another password", &here).await));
    // The token of before is of a password which is kept otherwise now : its person signs in once more, as after
    // any change of a password. Saved again unchanged, the password is the same text, and the tokens stay good.
    assert!(super::person_of_token(&app, &before).await.is_err());
    let after = token(&signed);
    assert!(super::person_of_token(&app, &after).await.is_ok());
    assert_eq!(saved("the admin password"), sealed);
    change_person(&app, &email, doc! { "password": saved("the admin password") }).await;
    assert!(super::person_of_token(&app, &after).await.is_ok());

    // A sealed password which was changed in the database is the password of nobody, whatever is tried.
    let swapped = if sealed.ends_with('A') { "B" } else { "A" };
    let changed = format!("{}{swapped}", &sealed[..sealed.len() - 1]);
    change_person(&app, &email, doc! { "password": changed }).await;
    for password in ["the admin password", "", "undefined"] {
        assert!(!signs_in(try_as(&app, &email, password, &here).await), "{password:?}");
    }
    assert!(super::person_of_token(&app, &after).await.is_err());
    crate::testing::drop_database(&app).await;
}

/// The status of an answer of a route of the panel, and its body.
fn answered(handled: crate::instance::Handled) -> (u16, String) {
    match handled {
        crate::instance::Handled::Answer(answer) => (answer.status, String::from_utf8_lossy(&answer.body).into_owned()),
        _ => panic!("an answer"),
    }
}

/// The default users a file of the settings names have a first password, used once : their sign in and their tokens say so, every route refuses them but choosing a password
/// of their own and reading themselves, the same password again is refused, and their own takes the mark away.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_person_with_its_first_password_chooses_its_own_before_anything_else() {
    use super::generic::Operation;
    use super::models::Model;
    let Some((app, _root)) = installation("first_password").await else { return };
    let (email, here, first_password) = (email_of("first"), address(), "i-0123456789abcdef0");
    let first = person(&app, "ADMIN", &email, first_password).await;
    // (a name and a path a save takes : the ones of `person` hold the dot of the email)
    let valid = |name: &str| doc! { "name": name, "apiPath": format!("{name}_{}", &some_letters()[..12]) };
    let mut marking = valid("first");
    marking.insert(users::MUST_CHANGE_PASSWORD, true);
    change_person(&app, &email, marking).await;
    let id = first.get_str("_id").expect("an id").to_owned();
    let text_of = |answer: &Bson, name: &str| field(answer, &[name]).and_then(Bson::as_str).expect(name).to_owned();
    let marked = || async {
        let people = app.meta.database().collection::<Document>(collection::USERS);
        let stored = people.find_one(doc! { "email": email.as_str() }).await.expect("read").expect("the person");
        stored.get_bool(users::MUST_CHANGE_PASSWORD).ok()
    };

    // The sign in says so, and so do its tokens.
    let signed = try_as(&app, &email, first_password, &here).await.expect("signed in");
    assert_eq!(field(&signed, &[users::MUST_CHANGE_PASSWORD]), Some(&Bson::Boolean(true)), "{signed}");
    let token = text_of(&signed, "accessToken");
    assert_eq!(said_by(&token)[users::MUST_CHANGE_PASSWORD], serde_json::json!(true));
    let claims = super::person_of_token(&app, &token).await.expect("its token stands");
    assert!(super::must_change_password(Some(&claims)));
    let asked = |method: &str, body: Bson, params: Document, token: &str| {
        let mut asked = request(method, body);
        asked.headers = doc! { "authorization": token };
        asked.params = params;
        asked.secure = true;
        asked
    };
    let route = |model: Model, operation: Operation| super::Route { model, operation };
    let first_please = |(status, body): (u16, String)| status == 403 && body.contains(super::CHANGE_PASSWORD_FIRST);

    // Every other route of a model refuses its token : its account, itself without a new password, another person.
    let other = person(&app, "ADMIN", &email_of("other"), "the password of another").await;
    change_person(&app, other.get_str("email").expect("an email"), valid("other")).await;
    let other_id = other.get_str("_id").expect("an id").to_owned();
    let tries = [
        (asked("POST", Bson::Document(doc! {}), doc! {}, &token), route(Model::Secrets, Operation::Query)),
        (asked("GET", Bson::Undefined, doc! { "id": &id }, &token), route(Model::Users, Operation::ById)),
        (
            asked("PUT", Bson::Document(doc! { "name": "renamed" }), doc! { "id": &id }, &token),
            route(Model::Users, Operation::Change),
        ),
        (
            asked("PUT", Bson::Document(doc! { "password": "mine" }), doc! { "id": &other_id }, &token),
            route(Model::Users, Operation::Change),
        ),
        (
            asked("PUT", Bson::Document(doc! { "password": "mine" }), doc! { "id": &id }, &token),
            route(Model::Users, Operation::Replace),
        ),
    ];
    for (asked, route) in tries {
        let answer = answered(super::handle(&app, asked, route).await);
        assert!(first_please(answer.clone()), "{route:?} : {answer:?}");
    }
    // The pages too, but the one which reads itself.
    let page = |name: users::Name, query: Document| {
        let mut request = asked("GET", Bson::Undefined, doc! {}, &token);
        request.query = Bson::Document(query);
        super::panel(&app, request, super::Panel::Page(super::router::Page::Users(name)))
    };
    let answer = answered(page(users::Name::Settings, doc! { "adminId": &id }).await);
    assert!(first_please(answer.clone()), "{answer:?}");
    let (status, body) = answered(page(users::Name::UserInfo, doc! { "id": &id }).await);
    assert_eq!(status, 200, "{body}");
    // An API called with that token too : the APIs of tables, the system APIs and the custom APIs check it so.
    let mut api_call = asked("GET", Bson::Undefined, doc! {}, &token);
    let refused = crate::instance::fill::admin_panel(&app, &mut api_call).await.expect_err("refused");
    assert_eq!(refused.by_code.status, Some(Bson::Int32(403)));
    assert!(
        am_value::json::to_string(&Bson::Document(refused.envelope.clone())).contains(super::CHANGE_PASSWORD_FIRST)
    );

    // The same password again : refused, the mark stays.
    let mine = |password: &str| asked("PUT", Bson::Document(doc! { "password": password }), doc! { "id": &id }, &token);
    let (_, body) = answered(super::handle(&app, mine(first_password), route(Model::Users, Operation::Change)).await);
    assert!(body.contains("Please choose a password other than the one you signed in with"), "{body}");
    assert_eq!(marked().await, Some(true));

    // A password of its own : the mark goes, and the token of the first password with it.
    let (status, body) =
        answered(super::handle(&app, mine("a password of my own"), route(Model::Users, Operation::Change)).await);
    assert_eq!(status, 200, "{body}");
    assert_eq!(marked().await, Some(false));
    assert_eq!(super::person_of_token(&app, &token).await.err(), Some(super::PersonRefused::Text("Password changed.")));
    assert!(!signs_in_with(&app, &email, first_password, &here).await, "the first password works once");
    // It signs in with its own as everybody does : no mark, every route of its account.
    let signed = try_as(&app, &email, "a password of my own", &here).await.expect("signed in");
    assert_eq!(field(&signed, &[users::MUST_CHANGE_PASSWORD]), None, "{signed}");
    let token = text_of(&signed, "accessToken");
    assert!(!said_by(&token).contains_key(users::MUST_CHANGE_PASSWORD));
    let (status, body) = answered(
        super::handle(
            &app,
            asked("GET", Bson::Undefined, doc! { "id": &id }, &token),
            route(Model::Users, Operation::ById),
        )
        .await,
    );
    assert_eq!(status, 200, "{body}");

    // A save never writes the mark : the root user who sends it on a person writes nothing of it.
    let root = person(&app, "ROOT", &email_of("root"), "the root password").await;
    let root_signed = try_as(&app, root.get_str("email").expect("an email"), "the root password", &here).await;
    let root_token = text_of(&root_signed.expect("signed in"), "accessToken");
    let marking = Bson::Document(doc! { users::MUST_CHANGE_PASSWORD: true, "name": "other person" });
    let (status, body) = answered(
        super::handle(
            &app,
            asked("PUT", marking, doc! { "id": &other_id }, &root_token),
            route(Model::Users, Operation::Change),
        )
        .await,
    );
    assert_eq!(status, 200, "{body}");
    let people = app.meta.database().collection::<Document>(collection::USERS);
    let stored = people.find_one(doc! { "email": other.get_str("email").expect("an email") }).await.expect("read");
    let stored = stored.expect("the person");
    assert_eq!((stored.get_str("name").ok(), stored.get(users::MUST_CHANGE_PASSWORD)), (Some("other person"), None));
    crate::testing::drop_database(&app).await;
}

/// Whether a sign in with this password gives tokens.
async fn signs_in_with(app: &Arc<App>, email: &str, password: &str, peer: &str) -> bool {
    try_as(app, email, password, peer).await.is_ok_and(|answer| is_signed_in(&answer))
}
