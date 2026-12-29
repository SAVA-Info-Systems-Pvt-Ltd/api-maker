//! The clients of web socket events on an installation of its own : who is let in, what each kind of client may
//! ask, which events the groups of an API user open, what is told to whom, how the registrations are kept in
//! Redis, and what happens when what a client proved changes while it is connected.
//!
//! They run when `AM_TEST_MONGODB` and `AM_TEST_REDIS` name a scratch database and a Redis
//! (`crate::testing::installation`), and do nothing otherwise. Nothing here runs code of an account, and no socket
//! is opened : a client is its outbox ([`Outbox`]), as the server of the sockets hands one over.

use std::time::Duration;

use serde_json::{Map, Value};

use super::tests::{error_of, sent};
use super::*;
use crate::testing::{installation, person};
use crate::ws::watch;

/// An account of the installation, or one of its people.
struct Account {
    id: ObjectId,
    /// Its path : what a local client and a tab of the panel name it by.
    path: String,
    /// Its person, as a token of the panel names it.
    person: Document,
}

impl Account {
    fn text(&self) -> String {
        self.id.to_hex()
    }
}

/// A person of the panel with a path of its name : an account for an administrator.
async fn account(app: &App, kind: &str, name: &str) -> Account {
    let person = person(app, kind, &format!("{name}@example.com"), &format!("the password of {name}")).await;
    let id = ObjectId::parse_str(person.get_str("_id").expect("an id")).expect("an id");
    Account { id, path: name.to_owned(), person }
}

/// A document of one of API Maker's own collections, stored behind the routes.
async fn insert(app: &App, model: Model, row: Document) {
    generic::documents(app, model).await.insert_one(row).await.expect("stored");
    crate::sites::written(app, model.spec().collection).await;
}

/// Changes a document of one of API Maker's own collections behind the routes.
async fn change(app: &App, model: Model, filter: Document, set: Document) {
    let changed = generic::documents(app, model).await.update_one(filter, doc! { "$set": set }).await.expect("changed");
    assert_eq!(changed.matched_count, 1, "a document of {} to change", model.spec().collection);
    crate::sites::written(app, model.spec().collection).await;
}

/// Signs claims as the tokens of the installation are signed.
fn signed(app: &App, claims: &Map<String, Value>, secret: &str, lifetime: f64) -> String {
    let now = bson::DateTime::now().timestamp_millis() / 1000;
    am_crypto::jwt::sign(claims, secret.as_bytes(), &crate::sites::users::sign_options(app, lifetime), now)
        .expect("signed")
}

/// The token of an API user (`get-token`) : what it says of the API user, signed with the secret of the root user.
async fn token_of(app: &App, api_user: &Document, more: &[(&str, Value)]) -> String {
    token_lasting(app, api_user, more, 3600.0).await
}

/// The same, which runs out `lifetime` seconds from now.
async fn token_lasting(app: &App, api_user: &Document, more: &[(&str, Value)], lifetime: f64) -> String {
    let secret = access::jwt_secret(app).await.expect("the settings of the root user").expect("a secret");
    let mut claims = Map::new();
    for name in ["username", "apiUserPasswordChangedAt", "user", "guid"] {
        let value = api_user.get(name).expect("a field of the API user");
        claims.insert(name.to_owned(), serde_json::from_str(&am_value::json::to_string(value)).expect("JSON"));
    }
    for (name, value) in more {
        claims.insert((*name).to_owned(), value.clone());
    }
    signed(app, &claims, &secret, lifetime)
}

/// An API user of an account with these groups, and its token.
async fn api_user(app: &App, account: &Account, name: &str, groups: &[&str]) -> (Document, String) {
    let row = doc! {
        "_id": ObjectId::new(), "guid": format!("guid-{name}-{}", account.path), "username": name, "user": account.id, "active": true,
        "groupNames": groups.iter().map(|group| Bson::String((*group).to_owned())).collect::<Vec<_>>(),
        "apiUserPasswordChangedAt": bson::DateTime::from_millis(1_791_080_503_959),
    };
    insert(app, Model::ApiUsers, row.clone()).await;
    let token = token_of(app, &row, &[]).await;
    (row, token)
}

/// A group of an account which opens every web socket event, or the ones it names.
async fn group(app: &App, account: &Account, name: &str, all: bool, names: &[&str]) {
    let row = doc! {
        "_id": ObjectId::new(), "guid": format!("guid-{name}-{}", account.path), "name": name, "user": account.id, "active": true,
        "apisRegex": { "allWebSocketEvents": all },
        "queryParams": { "webSocketEventNames": names.iter().map(|name| Bson::String((*name).to_owned())).collect::<Vec<_>>() },
    };
    insert(app, Model::Groups, row).await;
}

/// An event of WebSocket Events of an account : `more` says of what it is.
async fn ws_event(app: &App, account: &Account, more: Document) -> ObjectId {
    let id = ObjectId::new();
    let mut row = doc! { "_id": id, "guid": id.to_hex(), "user": account.id, "active": true };
    row.extend(more);
    insert(app, Model::WebSocketEvents, row).await;
    id
}

/// An event of the account's own (`CUSTOM_WS_EVENTS`).
async fn custom_event(app: &App, account: &Account, name: &str) -> ObjectId {
    ws_event(app, account, doc! { "name": name, "apiCategory": "WEB_SOCKET_EVENT" }).await
}

/// The token of a person of the panel, as a sign in gives one.
async fn person_token(app: &App, account: &Account, more: &[(&str, Value)]) -> String {
    person_token_lasting(app, account, more, 3600.0).await
}

/// The same, which runs out `lifetime` seconds from now.
async fn person_token_lasting(app: &App, account: &Account, more: &[(&str, Value)], lifetime: f64) -> String {
    let kept = app.find_one(collection::USERS, doc! { "_id": account.id }).await.expect("read").expect("the person");
    let mut claims = Map::new();
    for name in ["_id", "name", "email", "userType", "active"] {
        let value = account.person.get(name).expect("a field of the person");
        claims.insert(name.to_owned(), serde_json::from_str(&am_value::json::to_string(value)).expect("JSON"));
    }
    claims.insert("password".to_owned(), Value::String(kept.get_str("password").expect("a password").to_owned()));
    for (name, value) in more {
        claims.insert((*name).to_owned(), value.clone());
    }
    signed(app, &claims, &app.settings.am.pass_jwt, lifetime)
}

/// The sync token of an account, made as its profile makes one.
async fn sync_token(app: &App, account: &Account, token: &str) {
    let stored = am_crypto::fixed_iv::encrypt(token, &app.settings.am.pass_db_encrypt_decrypt)
        .expect("a key of the right length");
    insert(
        app,
        Model::LocalClientSyncTokens,
        doc! { "_id": ObjectId::new(), "user": account.id, "active": true, "syncToken": stored },
    )
    .await;
}

/// A client as the server of the sockets hands one over : what it is, and what it is sent.
pub(super) struct Socket {
    client: Option<Arc<Client>>,
    frames: Frames,
}

impl Socket {
    async fn open(app: &Arc<App>, query: &str) -> Self {
        let (outbox, frames) = Outbox::new();
        let client = open(app, query, outbox).await;
        Self { client, frames }
    }

    /// A client which came from somewhere : an address, inside the encrypted channel or not.
    async fn open_from(app: &Arc<App>, query: &str, peer: Peer) -> Self {
        let (outbox, frames) = Outbox::new();
        let client = open_from(app, query, outbox, peer).await;
        Self { client, frames }
    }

    /// A client which is let in : it was told so.
    pub(super) async fn connected(app: &Arc<App>, query: &str) -> Self {
        let mut socket = Self::open(app, query).await;
        assert!(socket.client.is_some(), "refused : {:?}", sent(&mut socket.frames));
        assert_eq!(
            sent(&mut socket.frames),
            [Frame::Text(r#"{"type":"CONNECTED","response":{"connected":true}}"#.to_owned())],
            "{query}"
        );
        socket
    }

    fn client(&self) -> &Arc<Client> {
        self.client.as_ref().expect("a connected client")
    }

    /// What it was sent so far.
    pub(super) fn told(&mut self) -> Vec<Frame> {
        sent(&mut self.frames)
    }

    /// A message of the client, handled to its end.
    async fn says(&self, app: &Arc<App>, message: Document) {
        handle(app, self.client(), &keys::js_json(&Bson::Document(message))).await;
    }

    /// The next message it is sent, waited for : what the other processes publish comes through Redis. A message
    /// which goes to many clients comes as one copy of its text they share ([`Frame::Shared`]).
    async fn next(&mut self) -> Document {
        let text = match tokio::time::timeout(Duration::from_secs(10), self.frames.recv()).await {
            Ok(Some(Frame::Text(text))) => text,
            Ok(Some(Frame::Shared(bytes))) => String::from_utf8(bytes.to_vec()).expect("UTF-8"),
            other => panic!("no message : {other:?}"),
        };
        match am_value::json::parse(&text) {
            Ok(Bson::Document(message)) => message,
            other => panic!("no JSON object : {other:?} of {text}"),
        }
    }

    /// The next message which is not about the scan of the security report : it runs while a local client is there, whenever
    /// it is due.
    async fn next_but_the_scan(&mut self) -> Document {
        loop {
            let message = self.next().await;
            let told = keys::js_json(&Bson::Document(message.clone()));
            if !told.contains("LC_SECURITY_STATE") && !told.contains("\"am_security_reports\"") {
                return message;
            }
        }
    }

    /// Nothing comes for a while.
    async fn stays_quiet(&mut self) {
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(sent(&mut self.frames), [], "nothing was to be told");
    }

    /// Registers for events, and gives the answer : the valid ones and the errors of the others.
    pub(super) async fn registers(
        &mut self,
        app: &Arc<App>,
        events: Vec<Document>,
    ) -> (Vec<Document>, Vec<(Option<i32>, String)>) {
        self.says(app, doc! { "objType": "REGISTER", "onEvents": events }).await;
        let answer = self.next().await;
        assert_eq!(answer.get_str("type").ok(), Some("REGISTER"), "{answer}");
        let response = answer.get_document("response").expect("a response");
        let valid = response
            .get_array("validOnEvents")
            .expect("the valid ones")
            .iter()
            .filter_map(Bson::as_document)
            .cloned()
            .collect();
        let invalid = response
            .get_array("invalidOnEvents")
            .expect("the invalid ones")
            .iter()
            .filter_map(Bson::as_document)
            .map(error_of)
            .collect();
        (valid, invalid)
    }

    /// Registers for one event which is taken, and gives its id.
    async fn registered(&mut self, app: &Arc<App>, event: Document) -> String {
        let (valid, invalid) = self.registers(app, vec![event.clone()]).await;
        assert_eq!(invalid, [], "{event}");
        assert_eq!(valid.len(), 1, "{event}");
        valid[0].get_str("eventId").expect("an id").to_owned()
    }

    /// Why one event is refused.
    async fn refused(&mut self, app: &Arc<App>, event: Document) -> (Option<i32>, String) {
        let (valid, mut invalid) = self.registers(app, vec![event.clone()]).await;
        assert_eq!(valid, [], "{event}");
        assert_eq!(invalid.len(), 1, "{event}");
        invalid.remove(0)
    }

    pub(super) async fn leaves(self, app: &Arc<App>) {
        if let Some(client) = &self.client {
            closed(app, client).await;
        }
    }
}

/// Why a client was refused : the errors it was told, then the close.
fn refusal(mut socket: Socket) -> Vec<(Option<i32>, String)> {
    assert!(socket.client.is_none(), "let in");
    let mut told = socket.told();
    assert_eq!(told.pop(), Some(Frame::Close), "a refused client is closed");
    told.into_iter()
        .map(|frame| match frame {
            Frame::Text(text) => match am_value::json::parse(&text) {
                Ok(Bson::Document(message)) => {
                    assert_eq!(message.get_str("type").ok(), Some("TOKEN_VALIDATION"), "{text}");
                    error_of(&message)
                }
                other => panic!("no JSON object : {other:?}"),
            },
            other => panic!("no message : {other:?}"),
        })
        .collect()
}

/// The value of a key of the Redis of the installation.
async fn kept(app: &App, key: &str) -> Option<String> {
    crate::kv::get(app, key).await
}

/// Waits until something holds : what goes through Redis takes a moment.
async fn until(what: &str, mut holds: impl AsyncFnMut() -> bool) {
    let started = std::time::Instant::now();
    while !holds().await {
        assert!(started.elapsed() < Duration::from_secs(10), "not within ten seconds : {what}");
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

fn orders() -> Event {
    Event { kind: "CUSTOM_WS_EVENTS".to_owned(), api_name: "orders".to_owned(), ..Event::default() }
}

/// The event of a message of the local client or of a tab (`response.eventType`).
fn event_of(message: &Document) -> &str {
    message.get_document("response").and_then(|response| response.get_str("eventType")).unwrap_or_default()
}

/// The local clients a message of who is connected lists.
fn clients_in(message: &Document) -> Vec<Document> {
    message
        .get_document("response")
        .and_then(|response| response.get_document("eventData"))
        .and_then(|data| data.get_array("clients"))
        .map(|clients| clients.iter().filter_map(Bson::as_document).cloned().collect())
        .unwrap_or_default()
}

fn on_orders(more: Document) -> Document {
    let mut on_event = doc! { "eventType": "CUSTOM_WS_EVENTS", "apiName": "orders" };
    on_event.extend(more);
    on_event
}

// ───────────────────────────────── who is let in ─────────────────────────────────

#[tokio::test]
async fn an_api_user_is_let_in_with_its_token_as_it_is_now() {
    let Some((app, _root)) = installation("ws_api_user").await else { return };
    let shop = account(&app, "ADMIN", "shop").await;
    let (row, token) = api_user(&app, &shop, "app", &[]).await;
    let wrong = "Please provide valid 'x-am-authorization' token value.";

    let socket = Socket::connected(&app, &format!("x-am-authorization={token}")).await;
    assert_eq!(socket.client().kind(), Kind::ApiUser);
    assert_eq!(app.ws_clients.count(), 1);
    assert_eq!(socket.client().user().and_then(|user| user.get_object_id("_id").ok()), Some(shop.id));
    // What it says it is in `authTokenInfo` does not make it anything else.
    for named in ["ws-local-client-sync", "ws-browser-client-sync"] {
        let other =
            Socket::connected(&app, &format!("x-am-authorization={token}&authTokenInfo={named}&user-path=shop")).await;
        assert_eq!(other.client().kind(), Kind::ApiUser);
        other.leaves(&app).await;
    }
    socket.leaves(&app).await;
    assert_eq!(app.ws_clients.count(), 0);

    // What is no token of this installation, a token sent twice, a token which ran out.
    let other_secret = {
        let mut claims = Map::new();
        claims.insert("guid".to_owned(), Value::String(row.get_str("guid").expect("a guid").to_owned()));
        claims.insert("user".to_owned(), Value::String(shop.text()));
        claims.insert("username".to_owned(), Value::String("app".to_owned()));
        signed(&app, &claims, "the secret of another installation", 3600.0)
    };
    let ran_out = {
        let secret = access::jwt_secret(&app).await.expect("read").expect("a secret");
        let mut claims = Map::new();
        claims.insert("guid".to_owned(), Value::String(row.get_str("guid").expect("a guid").to_owned()));
        claims.insert("user".to_owned(), Value::String(shop.text()));
        claims.insert("username".to_owned(), Value::String("app".to_owned()));
        signed(&app, &claims, &secret, -60.0)
    };
    for query in [
        "x-am-authorization=no-token".to_owned(),
        format!("x-am-authorization={other_secret}"),
        format!("x-am-authorization={ran_out}"),
        format!("x-am-authorization={token}&x-am-authorization={token}"),
        format!("x-am-authorization[a]={token}"),
    ] {
        assert_eq!(refusal(Socket::open(&app, &query).await), [(None, wrong.to_owned())], "{query}");
    }
    // A refresh token is no token to be let in with.
    let refresh = token_of(&app, &row, &[("__isRefreshToken", Value::Bool(true))]).await;
    assert_eq!(
        refusal(Socket::open(&app, &format!("x-am-authorization={refresh}")).await),
        [(Some(400), "Refresh token can not be used for authorization.".to_owned())]
    );
    // A token without the id of its API user says nothing.
    let nobody = {
        let secret = access::jwt_secret(&app).await.expect("read").expect("a secret");
        let mut claims = Map::new();
        claims.insert("username".to_owned(), Value::String("app".to_owned()));
        signed(&app, &claims, &secret, 3600.0)
    };
    assert_eq!(refusal(Socket::open(&app, &format!("x-am-authorization={nobody}")).await), [(None, wrong.to_owned())]);
    // The token of an API user of another account, which names this one : it is not this one's.
    let other = account(&app, "ADMIN", "other").await;
    let (other_row, _) = api_user(&app, &other, "app", &[]).await;
    let mut forged = other_row.clone();
    forged.insert("user", shop.id);
    let forged = token_of(&app, &forged, &[]).await;
    assert_eq!(
        refusal(Socket::open(&app, &format!("x-am-authorization={forged}")).await),
        [],
        "no API user of that id in that account"
    );

    // The password of the API user changed since the token was made : the token is not its token any more.
    change(
        &app,
        Model::ApiUsers,
        doc! { "_id": row.get_object_id("_id").expect("an id") },
        doc! { "apiUserPasswordChangedAt": bson::DateTime::now() },
    )
    .await;
    assert_eq!(refusal(Socket::open(&app, &format!("x-am-authorization={token}")).await), [(None, wrong.to_owned())]);
    let (row, token) = api_user(&app, &shop, "second", &[]).await;
    Socket::connected(&app, &format!("x-am-authorization={token}")).await.leaves(&app).await;
    // An API user which is not active, an account which is not : refused without a word.
    change(&app, Model::ApiUsers, doc! { "_id": row.get_object_id("_id").expect("an id") }, doc! { "active": false })
        .await;
    assert_eq!(refusal(Socket::open(&app, &format!("x-am-authorization={token}")).await), []);
    let (_, token) = api_user(&app, &shop, "third", &[]).await;
    Socket::connected(&app, &format!("x-am-authorization={token}")).await.leaves(&app).await;
    change(&app, Model::Users, doc! { "_id": shop.id }, doc! { "active": false }).await;
    assert_eq!(refusal(Socket::open(&app, &format!("x-am-authorization={token}")).await), []);
    assert_eq!(app.ws_clients.count(), 0);
    crate::testing::drop_database(&app).await;
}

#[tokio::test]
async fn the_local_client_is_let_in_with_the_sync_token_of_its_account() {
    let Some((app, _root)) = installation("ws_local_client").await else { return };
    let shop = account(&app, "ADMIN", "shop").await;
    let other = account(&app, "ADMIN", "other").await;
    let local =
        |token: &str, path: &str| format!("authTokenInfo=ws-local-client-sync&authorization={token}&user-path={path}");

    // An account without a sync token : said, with what the Node.js backend throws next.
    assert_eq!(
        refusal(Socket::open(&app, &local("the-sync-token", "shop")).await),
        [
            (None, "Please generate sync token from user profile.".to_owned()),
            (None, "Cannot read properties of null (reading 'syncToken')".to_owned())
        ]
    );
    sync_token(&app, &shop, "the-sync-token").await;
    sync_token(&app, &other, "the-token-of-the-other").await;

    let socket = Socket::connected(&app, &local("the-sync-token", "shop")).await;
    assert_eq!(socket.client().kind(), Kind::LocalClient);
    assert_eq!(socket.client().most_received(), MOST_RECEIVED);
    socket.leaves(&app).await;

    let wrong = [(None, "Please provide valid sync token value.".to_owned())];
    for token in ["the-sync-toke", "the-sync-token-", "THE-SYNC-TOKEN", "the-token-of-the-other", "x"] {
        assert_eq!(refusal(Socket::open(&app, &local(token, "shop")).await), wrong, "{token}");
    }
    // A token sent twice is none.
    assert_eq!(
        refusal(Socket::open(&app, &format!("{}&authorization=the-sync-token", local("the-sync-token", "shop"))).await),
        wrong
    );
    // The token of an account lets in for that account : not for another one, not for one which is not there.
    assert_eq!(refusal(Socket::open(&app, &local("the-sync-token", "other")).await), wrong);
    assert_eq!(refusal(Socket::open(&app, &local("the-sync-token", "nobody")).await), []);
    // What would be a condition for the database names no account (`user-path[$ne]=nobody` would find the first one).
    for path in [
        "user-path[$ne]=nobody",
        "user-path[$gt]=",
        "user-path[$regex]=.*",
        "user-path[$in][]=shop",
        "user-path=shop&user-path=other",
    ] {
        let query = format!("authTokenInfo=ws-local-client-sync&authorization=the-sync-token&{path}");
        assert_eq!(refusal(Socket::open(&app, &query).await), [], "{path}");
    }
    // An account which is not active has no local client.
    change(&app, Model::Users, doc! { "_id": shop.id }, doc! { "active": false }).await;
    assert_eq!(refusal(Socket::open(&app, &local("the-sync-token", "shop")).await), []);
    assert_eq!(app.ws_clients.count(), 0);
    crate::testing::drop_database(&app).await;
}

/// A local client inside the encrypted channel proves that it knows the sync token without sending it : the proof is
/// bound to its session, and the server proves the token in its turn. An address which gives too many wrong sync
/// tokens is refused for a while.
#[tokio::test]
async fn a_local_client_proves_the_sync_token_inside_the_encrypted_channel() {
    let Some((app, _root)) = installation("ws_local_proof").await else { return };
    let shop = account(&app, "ADMIN", "shop").await;
    sync_token(&app, &shop, "the-sync-token").await;
    let session = [7_u8; 32];
    let proved = |token: &str, session: &[u8; 32]| {
        format!(
            "authTokenInfo=ws-local-client-sync&syncProof={}&user-path=shop",
            proof_of(token, CLIENT_PROOF, session)
        )
    };
    let from = |address: &str, session: Option<[u8; 32]>| Peer { remote: address.to_owned(), forwarded: None, session };

    // Let in, told the proof of the server : the client knows it talks to the server of the account.
    let mut socket =
        Socket::open_from(&app, &proved("the-sync-token", &session), from("203.0.113.7", Some(session))).await;
    assert!(socket.client.is_some(), "refused : {:?}", socket.told());
    let connected = match socket.told().first() {
        Some(Frame::Text(text)) => match am_value::json::parse(text) {
            Ok(Bson::Document(message)) => message,
            other => panic!("no JSON object : {other:?}"),
        },
        other => panic!("not told : {other:?}"),
    };
    assert_eq!(
        connected,
        doc! { "type": "CONNECTED", "response": { "connected": true, "syncProof": proof_of("the-sync-token", SERVER_PROOF, &session) } }
    );
    assert_ne!(proof_of("the-sync-token", SERVER_PROOF, &session), proof_of("the-sync-token", CLIENT_PROOF, &session));
    assert!(socket.client().encrypted());
    assert_eq!(socket.client().address().as_deref(), Some("203.0.113.7"));
    socket.leaves(&app).await;

    let wrong = [(None, "Please provide valid sync token value.".to_owned())];
    // The proof of another session (who stands between has a session with each side), of another token, a proof which
    // is bound to no session, a proof which is no proof.
    let other_session = [8_u8; 32];
    for (query, peer) in [
        (proved("the-sync-token", &other_session), from("203.0.113.8", Some(session))),
        (proved("another-token", &session), from("203.0.113.8", Some(session))),
        (proved("the-sync-token", &session), from("203.0.113.8", None)),
        (
            "authTokenInfo=ws-local-client-sync&syncProof=the-sync-token&user-path=shop".to_owned(),
            from("203.0.113.8", Some(session)),
        ),
    ] {
        assert_eq!(refusal(Socket::open_from(&app, &query, peer).await), wrong, "{query}");
    }
    // The sync token itself, as a localClient.js of before gives it : let in, and not encrypted.
    let legacy = "authTokenInfo=ws-local-client-sync&authorization=the-sync-token&user-path=shop";
    let socket = Socket::open_from(&app, legacy, from("203.0.113.9", None)).await;
    assert!(socket.client.is_some() && !socket.client().encrypted());
    socket.leaves(&app).await;

    // Too many wrong sync tokens from one address : refused for a while, even with the right one ; other addresses are not.
    let address = "198.51.100.23";
    for _ in 0..20 {
        let query = "authTokenInfo=ws-local-client-sync&authorization=a-guess&user-path=shop";
        assert_eq!(refusal(Socket::open_from(&app, query, from(address, None)).await), wrong);
    }
    assert_eq!(
        refusal(Socket::open_from(&app, legacy, from(address, None)).await),
        [(None, TOO_MANY_WRONG_TOKENS.to_owned())]
    );
    let elsewhere = Socket::open_from(&app, legacy, from("198.51.100.24", None)).await;
    assert!(elsewhere.client.is_some());
    elsewhere.leaves(&app).await;
    WRONG_SYNC_TOKENS.forget(&app, address).await;
    WRONG_SYNC_TOKENS.forget(&app, "203.0.113.8").await;
    assert_eq!(app.ws_clients.count(), 0);
    crate::testing::drop_database(&app).await;
}

/// Several developers sync one account with its sync token : each local client has its own key, says who it is, and
/// is told who else is connected ; the tabs of the panel too. What one of them saves goes to the others, as the
/// server writes it, with who saved it.
#[tokio::test]
async fn several_local_clients_sync_one_account() {
    let Some((app, _root)) = installation("ws_several_local").await else { return };
    let shop = account(&app, "ADMIN", "shop").await;
    sync_token(&app, &shop, "the-sync-token").await;
    let query = "authTokenInfo=ws-local-client-sync&authorization=the-sync-token&user-path=shop";
    let said = |host: &str, folder: &str| {
        doc! {
            "eventType": "LOCAL_CLIENT_SYNC_EVENTS",
            "localClient": { "name": format!("Dev of {host}"), "host": host, "user": "dev\u{1b}[31m", "folder": folder, "platform": "darwin", "mode": "sync", "version": "2", "address": "1.2.3.4", "encrypted": true },
        }
    };

    let mut first = Socket::connected(&app, query).await;
    first.registered(&app, said("laptop", "shop-api")).await;
    assert_eq!(clients_in(&first.next().await).len(), 1);
    let mut second = Socket::connected(&app, query).await;
    second.registered(&app, said("desktop", "api")).await;
    // Both are told that two sync the account, the first which came first ; what they said of themselves is kept, the
    // facts of the server are its own (address, encryption).
    for socket in [&mut first, &mut second] {
        let told = socket.next().await;
        assert_eq!(event_of(&told), "LC_LOCAL_CLIENTS", "{told}");
        let clients = clients_in(&told);
        let hosts: Vec<&str> = clients.iter().map(|client| client.get_str("host").unwrap_or_default()).collect();
        assert_eq!(hosts, ["laptop", "desktop"]);
        assert_eq!(clients[0].get_str("user").ok(), Some("dev[31m"), "no control characters");
        assert!(clients[0].get("address").is_none(), "the addresses are for the panel only");
        assert_eq!(clients[0].get_bool("encrypted").ok(), Some(false));
    }
    assert_eq!(registry::local_clients_of(&app, &shop.text()).await.len(), 2);

    // A tab of the panel : told at once, with the addresses.
    let tab_query = format!(
        "authTokenInfo=ws-browser-client-sync&authorization={}&user-path=shop",
        person_token(&app, &shop, &[]).await
    );
    let mut tab = Socket::connected(&app, &tab_query).await;
    tab.registered(&app, doc! { "eventType": "BROWSER_CLIENT_SYNC_EVENTS" }).await;
    let shown = tab.next().await;
    assert_eq!(event_of(&shown), "BROWSER_LOCAL_CLIENTS", "{shown}");
    let clients = clients_in(&shown);
    assert_eq!(clients.len(), 2);
    assert_eq!(clients[1].get_str("folder").ok(), Some("api"));
    assert!(clients.iter().all(|client| client.get_str("address").is_ok()), "{shown}");

    // What the first one saved goes to the second one, as the server writes it, and not back to the first.
    let user = Arc::new(
        app.find_one(collection::USERS, doc! { "_id": shop.id })
            .await
            .expect("read")
            .expect("the account")
            .as_ref()
            .clone(),
    );
    let origin = crate::ws::local_client::origin_of(first.client());
    assert_eq!(origin.get_str("kind").ok(), Some("local-client"));
    assert_eq!(origin.get_str("host").ok(), Some("laptop"));
    assert!(origin.get("address").is_none());
    crate::git::files::relay_to_local_clients(
        &app,
        &user,
        &[(Some(Model::Users), Bson::ObjectId(shop.id))],
        origin.clone(),
        &first.client().guid(),
    )
    .await;
    let relayed = second.next().await;
    assert_eq!(event_of(&relayed), "LC_DATA_MODIFIED_IN_DATABASE", "{relayed}");
    let data =
        relayed.get_document("response").and_then(|response| response.get_document("eventData")).expect("its data");
    assert_eq!(data.get_document("origin").ok(), Some(&origin));
    assert_eq!(data.get_bool("exact").ok(), Some(true), "the folders of the items whole");
    assert!(
        data.get_document("data").is_ok_and(|files| files.keys().any(|path| path.starts_with("/repo/src/"))),
        "{data}"
    );
    first.stays_quiet().await;

    // The second one goes : the first one and the tab are told.
    second.leaves(&app).await;
    let told = first.next().await;
    assert_eq!((event_of(&told), clients_in(&told).len()), ("LC_LOCAL_CLIENTS", 1));
    let shown = tab.next().await;
    assert_eq!((event_of(&shown), clients_in(&shown).len()), ("BROWSER_LOCAL_CLIENTS", 1));

    // No more than the most an account may have.
    let mut more = Vec::new();
    for _ in 1..MOST_LOCAL_CLIENTS {
        let mut socket = Socket::connected(&app, query).await;
        socket.registered(&app, doc! { "eventType": "LOCAL_CLIENT_SYNC_EVENTS" }).await;
        more.push(socket);
    }
    assert_eq!(registry::local_clients_of(&app, &shop.text()).await.len(), MOST_LOCAL_CLIENTS);
    let mut one_too_many = Socket::connected(&app, query).await;
    let (code, message) = one_too_many.refused(&app, doc! { "eventType": "LOCAL_CLIENT_SYNC_EVENTS" }).await;
    assert_eq!(code, Some(400));
    assert!(message.contains(&MOST_LOCAL_CLIENTS.to_string()), "{message}");
    one_too_many.leaves(&app).await;
    for socket in more {
        socket.leaves(&app).await;
    }
    first.leaves(&app).await;
    tab.leaves(&app).await;
    assert!(registry::local_clients_of(&app, &shop.text()).await.is_empty());
    assert_eq!(app.ws_clients.count(), 0);
    crate::testing::drop_database(&app).await;
}

#[tokio::test]
async fn a_tab_of_the_panel_is_let_in_for_the_account_of_its_person() {
    let Some((app, _root)) = installation("ws_browser").await else { return };
    let root = account(&app, "ROOT", "root").await;
    let ada = account(&app, "ADMIN", "ada").await;
    let bob = account(&app, "ADMIN", "bob").await;
    let dev = account(&app, "DEVELOPER", "dev").await;
    change(&app, Model::Users, doc! { "_id": dev.id }, doc! { "user": ada.id }).await;
    let tab = |token: &str, path: &str| {
        format!("authTokenInfo=ws-browser-client-sync&authorization={token}&user-path={path}")
    };
    let (as_root, as_ada, as_bob, as_dev) = (
        person_token(&app, &root, &[]).await,
        person_token(&app, &ada, &[]).await,
        person_token(&app, &bob, &[]).await,
        person_token(&app, &dev, &[]).await,
    );

    // Its own account ; a developer is an account of its own ; the root user reaches every account.
    for (token, path) in
        [(&as_ada, "ada"), (&as_bob, "bob"), (&as_dev, "dev"), (&as_root, "ada"), (&as_root, "bob"), (&as_root, "dev")]
    {
        let socket = Socket::connected(&app, &tab(token, path)).await;
        assert_eq!(socket.client().kind(), Kind::Browser, "{path}");
        assert_eq!(socket.client().most_received(), MOST_RECEIVED_OF_EVENTS);
        assert_eq!(socket.client().user().and_then(|user| user.get_str("apiPath").ok()), Some(path));
        socket.leaves(&app).await;
    }
    // The account of somebody else : a person of the panel is told what its own account saves, and no other.
    let other = [(Some(403), OTHER_ACCOUNT.to_owned())];
    for (token, path) in [
        (&as_ada, "bob"),
        (&as_bob, "ada"),
        (&as_dev, "ada"),
        (&as_ada, "dev"),
        (&as_bob, "dev"),
        (&as_dev, "bob"),
        (&as_ada, "root"),
    ] {
        assert_eq!(refusal(Socket::open(&app, &tab(token, path)).await), other, "{path}");
    }
    // An account which is not there, and what names none : refused without a word.
    assert_eq!(refusal(Socket::open(&app, &tab(&as_ada, "nobody")).await), []);
    for path in
        ["user-path[$ne]=ada", "user-path[$gt]=", "user-path[$regex]=.*", "user-path=ada&user-path=bob", "user-path="]
    {
        let query = format!("authTokenInfo=ws-browser-client-sync&authorization={as_bob}&{path}");
        assert_eq!(refusal(Socket::open(&app, &query).await), [], "{path}");
    }

    // What is no token of a person.
    let expired = "Please provide valid 'authorization' header. Provided token might be expired.";
    let ran_out = {
        let mut claims = Map::new();
        for (name, value) in &ada.person {
            claims.insert(name.clone(), serde_json::from_str(&am_value::json::to_string(value)).expect("JSON"));
        }
        signed(&app, &claims, &app.settings.am.pass_jwt, -60.0)
    };
    let (_, api_token) = api_user(&app, &ada, "app", &[]).await;
    for token in ["no-token", ran_out.as_str(), api_token.as_str()] {
        assert_eq!(refusal(Socket::open(&app, &tab(token, "ada")).await), [(None, expired.to_owned())], "{token}");
    }
    assert_eq!(
        refusal(Socket::open(&app, &format!("{}&authorization={as_ada}", tab(&as_ada, "ada"))).await),
        [(None, expired.to_owned())],
        "a token sent twice"
    );
    let refresh = person_token(&app, &ada, &[("__isRefreshToken", Value::Bool(true))]).await;
    assert_eq!(
        refusal(Socket::open(&app, &tab(&refresh, "ada")).await),
        [(Some(400), "Refresh token can not be used for authorization.".to_owned())]
    );
    // The password of the person changed since it signed in.
    let new_password =
        am_crypto::fixed_iv::encrypt("another password", &app.settings.am.pass_db_encrypt_decrypt).expect("encrypted");
    change(&app, Model::Users, doc! { "_id": bob.id }, doc! { "password": new_password }).await;
    assert_eq!(refusal(Socket::open(&app, &tab(&as_bob, "bob")).await), [(None, "Password changed.".to_owned())]);
    // A person who is not there any more.
    change(&app, Model::Users, doc! { "_id": dev.id }, doc! { "active": false }).await;
    assert_eq!(
        refusal(Socket::open(&app, &tab(&as_dev, "ada")).await),
        [(None, "Cannot read properties of null (reading 'password')".to_owned())]
    );
    assert_eq!(app.ws_clients.count(), 0);
    crate::testing::drop_database(&app).await;
}

// ───────────────────────────────── what each kind may ask ─────────────────────────────────

#[tokio::test]
async fn the_local_client_and_the_tabs_register_for_what_they_are_told() {
    // The local client of this test runs the test cases of its account, which starts a sandbox of the account : one
    // and no more (its Sandbox settings), so that none is still being started when the test removes what it started.
    let here = crate::testing::code_runs_here();
    let Some((app, _root)) = crate::testing::installation_with("ws_sync_events", here).await else {
        return;
    };
    let shop = account(&app, "ADMIN", "shop").await;
    change(&app, Model::Users, doc! { "_id": shop.id }, doc! { "settings.sandbox.sandboxCount": 1 }).await;
    sync_token(&app, &shop, "the-sync-token").await;
    group(&app, &shop, "everything", true, &[]).await;
    custom_event(&app, &shop, "orders").await;
    let (_, api_token) = api_user(&app, &shop, "app", &["everything"]).await;
    let local_query = "authTokenInfo=ws-local-client-sync&authorization=the-sync-token&user-path=shop";
    let tab_query = format!(
        "authTokenInfo=ws-browser-client-sync&authorization={}&user-path=shop",
        person_token(&app, &shop, &[]).await
    );
    let local_prefix = format!("AM:important:ws:cli:{}:ws-local-client-sync", shop.text());
    let (sync_local, sync_tab) =
        (doc! { "eventType": "LOCAL_CLIENT_SYNC_EVENTS" }, doc! { "eventType": "BROWSER_CLIENT_SYNC_EVENTS" });

    // An API user, whatever its groups open : neither of them, and nothing of them is kept.
    let mut api = Socket::connected(&app, &format!("x-am-authorization={api_token}")).await;
    assert_eq!(api.refused(&app, sync_local.clone()).await, (Some(403), SYNC_OF_LOCAL_CLIENT.to_owned()));
    assert_eq!(api.refused(&app, sync_tab.clone()).await, (Some(403), SYNC_OF_BROWSER.to_owned()));
    assert!(registry::local_clients_of(&app, &shop.text()).await.is_empty());
    assert!(registry::tabs_of(&app, &shop.text()).await.is_empty());
    assert!(!crate::sites::hooks::local_client::someone_listens(&app, &shop.text()).await);
    // The messages of the local client are not for it either.
    api.says(&app, doc! { "objType": "LC_DATA_REQ_RES", "localClientWSReqRes": { "eventType": "LC_SEND_ALL_DATA" } })
        .await;
    assert_eq!(error_of(&api.next().await), (Some(403), ONLY_LOCAL_CLIENT.to_owned()));

    // The local client : its own event, kept under a key of its client, listed among the local clients of the
    // account ; no event of an API, no event of the tabs.
    let mut local = Socket::connected(&app, local_query).await;
    let local_event = local.registered(&app, sync_local.clone()).await;
    let local_key = format!("{local_prefix}:{}", local.client().guid());
    assert_eq!(registry::local_clients_of(&app, &shop.text()).await.len(), 1);
    // What is kept under its key names its client, and what the server knows of it : a `localClient.js` of before
    // says nothing of itself, and came in the clear.
    let value = kept(&app, &local_key).await.expect("kept");
    let Ok(Bson::Document(value)) = am_value::json::parse(&value) else { panic!("JSON : {value}") };
    assert_eq!(value.get_str("wsClientId").ok(), Some(local.client().guid().as_str()));
    let presence = value.get_document("localClient").expect("who it is");
    assert_eq!(presence.get_str("id").ok(), Some(local.client().guid().as_str()));
    assert_eq!(presence.get_bool("encrypted").ok(), Some(false));
    assert!(matches!(presence.get("since"), Some(Bson::Double(since)) if *since > 0.0), "{presence}");
    assert_eq!(app.ws_clients.local_client_users().len(), 1);
    // It is told who syncs the account : itself.
    let told = local.next().await;
    assert_eq!(event_of(&told), "LC_LOCAL_CLIENTS", "{told}");
    assert_eq!(clients_in(&told).len(), 1);
    assert_eq!(local.refused(&app, sync_tab.clone()).await, (Some(403), SYNC_OF_BROWSER.to_owned()));
    assert_eq!(
        local.refused(&app, on_orders(doc! {})).await,
        (
            Some(400),
            "You can not register for this event [WebSocket Events:orders] because of access issues.".to_owned()
        )
    );
    until("the local client is listened for", async || {
        crate::sites::hooks::local_client::someone_listens(&app, &shop.text()).await
    })
    .await;
    // Once : it is registered already.
    assert_eq!(local.refused(&app, sync_local.clone()).await, (Some(400), LOCAL_CLIENT_TWICE.to_owned()));

    // A tab of the panel : its own event, listed among the tabs of the account ; not the one of the local client. It is
    // told at once who syncs the account.
    let mut tab = Socket::connected(&app, &tab_query).await;
    tab.registered(&app, sync_tab.clone()).await;
    let shown = tab.next().await;
    assert_eq!(event_of(&shown), "BROWSER_LOCAL_CLIENTS", "{shown}");
    assert_eq!(clients_in(&shown).len(), 1);
    let tab_key = format!("AM:important:ws:cli:{}:ws-browser-client-sync:{}", shop.text(), tab.client().guid);
    assert_eq!(registry::tabs_of(&app, &shop.text()).await, [tab_key.as_str()]);
    assert_eq!(tab.refused(&app, sync_local.clone()).await, (Some(403), SYNC_OF_LOCAL_CLIENT.to_owned()));
    assert_eq!(tab.refused(&app, on_orders(doc! {})).await.0, Some(400));
    tab.says(&app, doc! { "objType": "LC_DATA_REQ_RES", "localClientWSReqRes": { "eventType": "LC_FOLDERS_DELETED_ON_LOCAL_SYSTEM" } }).await;
    assert_eq!(error_of(&tab.next().await), (Some(403), ONLY_LOCAL_CLIENT.to_owned()));

    // What an account saves reaches its local client and its tabs, and nobody else.
    until("the channels are listened to", async || app.ws_hub.is_listening().await).await;
    crate::listeners::data_modified(
        &app,
        &shop.text(),
        "am_security_reports",
        "PUT",
        &[("/repo/src/report.md".to_owned(), b"x".to_vec())],
    )
    .await;
    let to_local = local.next().await;
    assert_eq!(to_local.get_str("type").ok(), Some("LC_DATA_REQ_RES"));
    assert_eq!(
        to_local
            .get_document("response")
            .and_then(|response| response.get_document("eventData"))
            .and_then(|data| data.get_document("origin"))
            .ok(),
        Some(&doc! { "kind": "server" }),
        "who saved it"
    );
    assert_eq!(
        to_local.get_document("response").ok().and_then(|response| response.get_str("eventType").ok()),
        Some("LC_DATA_MODIFIED_IN_DATABASE")
    );
    let to_tab = tab.next().await;
    assert_eq!(to_tab.get_str("type").ok(), Some("BROWSER_DATA_REQ_RES"));
    assert_eq!(
        to_tab.get_document("response").ok().and_then(|response| response.get_str("eventType").ok()),
        Some("BROWSER_DATA_MODIFIED_IN_DATABASE")
    );
    crate::git::files::publish_to_browser_tabs(&app, &shop.text(), "BROWSER_GIT_PULL_HAPPENED", Bson::Null).await;
    assert_eq!(
        tab.next().await,
        doc! { "type": "BROWSER_DATA_REQ_RES", "response": { "eventType": "BROWSER_GIT_PULL_HAPPENED", "eventData": Bson::Null } }
    );
    // The tab which made a change is not told of it.
    crate::git::files::notify_browsers(
        &app,
        &shop.text(),
        doc! { "/repo/src/x": { "encoding": "base64", "content": "eA==" } },
        Some(&tab.client().guid()),
        None,
    )
    .await;
    crate::git::files::notify_browsers(
        &app,
        &shop.text(),
        doc! { "/repo/src/y": { "encoding": "base64", "content": "eQ==" } },
        None,
        None,
    )
    .await;
    let folder = tab.next().await;
    assert!(keys::js_json(&Bson::Document(folder)).contains("/repo/src/y"), "the change of another tab");
    api.stays_quiet().await;

    // The local client asks for everything of its account, and is taken : the same message is refused above. This
    // account has no repository to write its files into, which is answered as the Node.js backend answers what goes
    // wrong with a message, and is no refusal.
    local.told();
    local
        .says(&app, doc! { "objType": "LC_DATA_REQ_RES", "localClientWSReqRes": { "eventType": "LC_SEND_ALL_DATA" } })
        .await;
    assert_eq!(
        local.next().await,
        doc! { "type": "LC_DATA_REQ_RES", "errors": [{ "message": "Please provide JSON object." }] }
    );
    // It stops a run of test cases which is not there : nothing happens, and nothing is refused.
    local.says(&app, doc! { "objType": "LC_DATA_REQ_RES", "localClientWSReqRes": { "eventType": "LC_CANCEL_TEST_RUN", "runId": "no-such-run" } }).await;
    local.stays_quiet().await;
    // The folders it changed on its disk are taken, and the tabs of the panel of the account are shown them.
    tab.told();
    let folders = doc! { "/repo/src/notes/of the local client.md": { "encoding": "base64", "content": "eA==" } };
    local.says(&app, doc! { "objType": "LC_DATA_REQ_RES", "localClientWSReqRes": { "eventType": "LC_FOLDER_CHANGED_ON_LOCAL_SYSTEM", "category": "no part of an account", "requestId": "r1", "folderChangedOnLocalSystem": folders.clone() } }).await;
    let shown = tab.next().await;
    assert_eq!(shown.get_str("type").ok(), Some("BROWSER_DATA_REQ_RES"), "{shown}");
    let response = shown.get_document("response").expect("a response");
    assert_eq!(response.get_str("eventType").ok(), Some("BROWSER_DATA_MODIFIED_IN_DATABASE"));
    assert_eq!(
        response.get_document("eventData").ok().and_then(|data| data.get_document("folderChanged").ok()),
        Some(&folders)
    );
    // The folders it deleted : a part which keeps no history is said so.
    local.told();
    local.says(&app, doc! { "objType": "LC_DATA_REQ_RES", "localClientWSReqRes": { "eventType": "LC_FOLDERS_DELETED_ON_LOCAL_SYSTEM", "category": "no part of an account", "requestId": "r2", "deletedFolders": ["x"] } }).await;
    let answered = local.next().await;
    assert_eq!(answered.get_str("type").ok(), Some("LC_DATA_REQ_RES"), "{answered}");
    assert!(
        keys::js_json(&Bson::Document(answered.clone()))
            .contains("The git history is not available for 'no part of an account'."),
        "{answered}"
    );
    // It runs the test cases of its account : every step comes back, then the result. This account has none.
    local.told();
    local.says(&app, doc! { "objType": "LC_DATA_REQ_RES", "localClientWSReqRes": { "eventType": "LC_RUN_TEST_CASES", "testRunOptions": { "runId": "run-of-the-test" } } }).await;
    let mut finished = None;
    while finished.is_none() {
        let message = local.next_but_the_scan().await;
        assert_eq!(message.get_str("type").ok(), Some("LC_DATA_REQ_RES"), "{message}");
        let response = message.get_document("response").expect("a response").clone();
        match response.get_str("eventType").ok() {
            Some("LC_TEST_RUN_FINISHED") => finished = Some(response),
            Some("LC_TEST_RUN_PROGRESS") => {}
            other => panic!("a step or the end of the run : {other:?} in {message}"),
        }
    }
    assert!(local.client().runs.lock().is_empty(), "the run which ended is not one to stop any more");
    // The run started the sandboxes of the account : they go with the test, as its database does. By the account,
    // not by their names : the sandboxes of a server of development on this machine are named alike.
    app.sandboxes.remove_account(&shop.text()).await;

    // Taking a registration back, and leaving, removes what was kept.
    local.says(&app, doc! { "objType": "UNREGISTER", "onEvents": [local_event.as_str()] }).await;
    assert_eq!(local.next_but_the_scan().await.get_str("type").ok(), Some("UNREGISTER"));
    assert_eq!(kept(&app, &local_key).await, None);
    assert!(registry::local_clients_of(&app, &shop.text()).await.is_empty());
    tab.leaves(&app).await;
    assert_eq!(kept(&app, &tab_key).await, None);
    assert!(registry::tabs_of(&app, &shop.text()).await.is_empty());
    until("nobody listens any more", async || {
        !crate::sites::hooks::local_client::someone_listens(&app, &shop.text()).await
    })
    .await;
    local.leaves(&app).await;
    api.leaves(&app).await;
    assert_eq!((app.ws_clients.count(), app.ws_hub.channels()), (0, 0));
    crate::testing::drop_database(&app).await;
}

// ───────────────────────────────── what the groups open ─────────────────────────────────

#[tokio::test]
async fn an_api_user_registers_for_the_events_its_groups_open() {
    let Some((app, _root)) = installation("ws_groups").await else { return };
    let shop = account(&app, "ADMIN", "shop").await;
    group(&app, &shop, "everything", true, &[]).await;
    group(&app, &shop, "orders only", false, &["WebSocket Events:orders", "Custom APIs:getOrders"]).await;
    group(
        &app,
        &shop,
        "the APIs",
        false,
        &["System APIs:Encrypt data", "Instance APIs:mongo:shop:orders:Get all - gen"],
    )
    .await;
    group(&app, &shop, "nothing", false, &[]).await;
    let orders_id = custom_event(&app, &shop, "orders").await;
    custom_event(&app, &shop, "payments").await;
    insert(&app, Model::CustomApis, doc! { "_id": ObjectId::new(), "guid": "api-1", "name": "getOrders", "path": "/get-orders", "requestMethod": "GET", "user": shop.id, "active": true }).await;
    insert(&app, Model::CustomApis, doc! { "_id": ObjectId::new(), "guid": "api-2", "name": "untold", "path": "/untold", "requestMethod": "GET", "user": shop.id, "active": true }).await;
    ws_event(&app, &shop, doc! { "apiCategory": "CUSTOM_APIS", "customApiName": "getOrders" }).await;
    ws_event(&app, &shop, doc! { "apiCategory": "SYSTEM_APIS", "systemApiName": "ENCRYPT_DATA" }).await;
    insert(
        &app,
        Model::Instances,
        doc! { "_id": ObjectId::new(), "guid": "instance-1", "name": "mongo", "user": shop.id, "active": true },
    )
    .await;
    ws_event(&app, &shop, doc! { "apiCategory": "INSTANCES", "instanceName": "mongo", "databaseName": "shop", "collectionName": "orders", "instanceApiName": "GEN_GET_ALL" }).await;

    let custom = on_orders(doc! {});
    let payments = doc! { "eventType": "CUSTOM_WS_EVENTS", "apiName": "payments" };
    let custom_api = doc! { "eventType": "CUSTOM_APIS", "apiName": "getOrders" };
    let system_api = doc! { "eventType": "SYSTEM_APIS", "apiName": "ENCRYPT_DATA" };
    let table_api = doc! { "eventType": "INSTANCES", "apiName": "GEN_GET_ALL", "instance": "mongo", "database": "shop", "collection": "orders" };
    let no_access =
        |id: &str| (Some(400), format!("You can not register for this event [{id}] because of access issues."));
    let of_table = no_access("mongo → shop → orders → GEN_GET_ALL");

    // Every event : a group which opens them all.
    let (_, token) = api_user(&app, &shop, "all", &["everything"]).await;
    let mut all = Socket::connected(&app, &format!("x-am-authorization={token}")).await;
    let (valid, invalid) = all
        .registers(
            &app,
            vec![custom.clone(), payments.clone(), custom_api.clone(), system_api.clone(), table_api.clone()],
        )
        .await;
    assert_eq!(invalid, []);
    assert_eq!(valid.len(), 5);
    assert_eq!(all.client().registrations(), 5);
    // What a client is answered of an event it registered for.
    let first = &valid[0];
    assert_eq!(first.get_str("wsClientId").ok(), Some(all.client().guid().as_str()));
    assert_eq!(first.get_str("apiPath").ok(), Some("shop"));
    assert_eq!(first.get_str("wsEventId").ok(), Some(orders_id.to_hex().as_str()), "{first}");
    assert_eq!(first.get_document("condition").ok(), Some(&doc! { "criteria": {} }));
    assert_eq!(first.get_document("select").ok(), Some(&Document::new()));
    let ids: crate::FastSet<&str> = valid.iter().filter_map(|event| event.get_str("eventId").ok()).collect();
    assert_eq!(ids.len(), 5, "every registration has an id of its own");
    assert_eq!(app.ws_hub.channels(), 5);
    all.leaves(&app).await;
    assert_eq!(app.ws_hub.channels(), 0);

    // The events a group names, and no others : an event of WebSocket Events is named like an API.
    let (_, token) = api_user(&app, &shop, "some", &["orders only", "nothing"]).await;
    let mut some = Socket::connected(&app, &format!("x-am-authorization={token}")).await;
    let (valid, invalid) = some
        .registers(
            &app,
            vec![custom.clone(), payments.clone(), custom_api.clone(), system_api.clone(), table_api.clone()],
        )
        .await;
    assert_eq!(
        valid.iter().filter_map(|event| event.get_str("apiName").ok()).collect::<Vec<_>>(),
        ["orders", "getOrders"]
    );
    assert_eq!(
        invalid,
        [no_access("WebSocket Events:payments"), no_access("System APIs:Encrypt data"), of_table.clone()]
    );
    some.leaves(&app).await;
    let (_, token) = api_user(&app, &shop, "apis", &["the APIs"]).await;
    let mut apis = Socket::connected(&app, &format!("x-am-authorization={token}")).await;
    let (valid, invalid) =
        apis.registers(&app, vec![custom.clone(), custom_api.clone(), system_api.clone(), table_api.clone()]).await;
    assert_eq!(
        valid.iter().filter_map(|event| event.get_str("eventType").ok()).collect::<Vec<_>>(),
        ["SYSTEM_APIS", "INSTANCES"]
    );
    assert_eq!(invalid, [no_access("WebSocket Events:orders"), no_access("Custom APIs:getOrders")]);
    apis.leaves(&app).await;

    // Groups which open nothing, no group at all, a group which is not there : no event.
    for (name, groups) in [("closed", vec!["nothing"]), ("alone", vec![]), ("lost", vec!["a group which is not there"])]
    {
        let (_, token) = api_user(&app, &shop, name, &groups).await;
        let mut none = Socket::connected(&app, &format!("x-am-authorization={token}")).await;
        let (valid, invalid) =
            none.registers(&app, vec![custom.clone(), custom_api.clone(), system_api.clone(), table_api.clone()]).await;
        assert_eq!(valid, [], "{name}");
        assert_eq!(
            invalid,
            [
                no_access("WebSocket Events:orders"),
                no_access("Custom APIs:getOrders"),
                no_access("System APIs:Encrypt data"),
                of_table.clone()
            ],
            "{name}"
        );
        assert_eq!(none.client().registrations(), 0);
        none.leaves(&app).await;
    }
    // The groups of another account with the same names open nothing here.
    let other = account(&app, "ADMIN", "other").await;
    group(&app, &other, "everything", true, &[]).await;
    custom_event(&app, &other, "orders").await;
    let (_, token) = api_user(&app, &other, "all", &["everything"]).await;
    let mut theirs = Socket::connected(&app, &format!("x-am-authorization={token}")).await;
    assert_eq!(
        theirs.refused(&app, payments.clone()).await,
        (Some(400), "Please provide valid websocket event name in [apiName] field.".to_owned()),
        "an event of the other account only"
    );
    theirs.registered(&app, custom.clone()).await;
    theirs.leaves(&app).await;
    assert_eq!((app.ws_clients.count(), app.ws_hub.channels()), (0, 0));
    crate::testing::drop_database(&app).await;
}

#[tokio::test]
async fn an_event_is_checked_before_it_is_registered() {
    let Some((app, _root)) = installation("ws_register").await else { return };
    let shop = account(&app, "ADMIN", "shop").await;
    group(&app, &shop, "everything", true, &[]).await;
    custom_event(&app, &shop, "orders").await;
    insert(&app, Model::CustomApis, doc! { "_id": ObjectId::new(), "guid": "api-1", "name": "getOrders", "path": "/get-orders", "requestMethod": "GET", "user": shop.id, "active": true }).await;
    insert(
        &app,
        Model::Instances,
        doc! { "_id": ObjectId::new(), "guid": "instance-1", "name": "mongo", "user": shop.id, "active": true },
    )
    .await;
    let (_, token) = api_user(&app, &shop, "app", &["everything"]).await;
    let mut socket = Socket::connected(&app, &format!("x-am-authorization={token}")).await;
    let bad = |message: &str| (Some(400), message.to_owned());
    let table = |more: Document| {
        let mut on_event = doc! { "eventType": "INSTANCES", "instance": "mongo", "database": "shop", "collection": "orders", "apiName": "GEN_GET_ALL" };
        on_event.extend(more);
        on_event
    };

    // What is not there.
    assert_eq!(
        socket.refused(&app, doc! { "eventType": "CUSTOM_WS_EVENTS", "apiName": "nothing" }).await,
        bad("Please provide valid websocket event name in [apiName] field.")
    );
    assert_eq!(
        socket.refused(&app, doc! { "eventType": "CUSTOM_APIS", "apiName": "nothing" }).await,
        bad("Please provide valid custom API name in [apiName] field, [nothing] is not valid custom API name.")
    );
    assert_eq!(
        socket.refused(&app, doc! { "eventType": "CUSTOM_APIS", "apiName": "getOrders" }).await,
        bad(
            "You can not register for this event [getOrders] as it is not registered in the system. You can add its entry in WebSocket Events."
        )
    );
    assert_eq!(
        socket.refused(&app, doc! { "eventType": "SYSTEM_APIS", "apiName": "HASH_DATA" }).await,
        bad(
            "You can not register for this event [HASH_DATA] as it is not registered in the system. You can add its entry in WebSocket Events."
        )
    );
    assert_eq!(
        socket.refused(&app, table(doc! { "instance": "nothing" })).await,
        bad("Unable to find instance with name [nothing].")
    );
    assert_eq!(
        socket.refused(&app, table(doc! {})).await,
        bad(
            "You can not register for this event [mongo → shop → orders → GEN_GET_ALL] as it is not registered in the system. You can add its entry in WebSocket Events."
        )
    );
    // The APIs which answer with a stream have no event.
    for stream in ["GEN_GET_ALL_STREAM", "SCHEMA_GET_ALL_STREAM", "GEN_POST_QUERY_STREAM", "SCHEMA_POST_QUERY_STREAM"] {
        assert_eq!(
            socket.refused(&app, table(doc! { "apiName": stream })).await,
            bad(&format!("You can not register for stream APIs [mongo → shop → orders → {stream}]")),
            "{stream}"
        );
    }
    // What is asked without what it needs : the words of the checks of the Node.js backend.
    assert_eq!(socket.refused(&app, doc! { "eventType": "CUSTOM_WS_EVENTS" }).await, bad("Please provide [apiName]."));
    assert_eq!(socket.refused(&app, doc! { "eventType": "CUSTOM_APIS" }).await, bad("Please provide [apiName]."));
    assert_eq!(
        socket.refused(&app, doc! { "eventType": "CUSTOM_WS_EVENTS", "apiName": { "$ne": "nothing" } }).await,
        bad("Please provide [apiName] value as string."),
        "a name is a text, never a condition"
    );
    assert_eq!(
        socket
            .refused(
                &app,
                doc! { "eventType": "INSTANCES", "apiName": "GEN_GET_ALL", "database": "shop", "collection": "orders" }
            )
            .await,
        bad("Please provide [instance] name.")
    );
    assert_eq!(
        socket.refused(&app, table(doc! { "database": { "$gt": "" } })).await,
        bad("Please provide database value as string.")
    );
    // The condition of an event is flat.
    for (criteria, message) in [
        (Bson::Document(doc! { "a": { "b": 1 } }), "Nested objects are not supported by websocket condition criteria."),
        (
            Bson::Document(doc! { "a": [{ "b": 1 }] }),
            "Objects are not supported by array in websocket condition criteria.",
        ),
        (Bson::Array(vec![Bson::Int32(1)]), "Array is not supported in websocket condition criteria."),
        (Bson::String("status".to_owned()), "Please provide websocket condition criteria as object."),
    ] {
        assert_eq!(socket.refused(&app, on_orders(doc! { "condition": { "criteria": criteria } })).await, bad(message));
    }
    // A table named as `table` is no collection for the event which is looked for, as in the Node.js backend.
    assert_eq!(
        socket.refused(&app, doc! { "eventType": "INSTANCES", "instance": "mongo", "database": "shop", "table": "orders", "apiName": "GEN_GET_ALL" }).await,
        bad("You can not register for this event [mongo → shop → undefined → GEN_GET_ALL] as it is not registered in the system. You can add its entry in WebSocket Events.")
    );
    // An event of no kind is taken, and is nothing : it has no key, and nothing is ever told for it.
    let (valid, invalid) = socket.registers(&app, vec![doc! { "eventType": "NOTHING_KNOWN" }, doc! {}]).await;
    assert_eq!((valid.len(), invalid.len()), (2, 0));
    assert_eq!(app.ws_hub.channels(), 0);
    // A condition which is a list is one without criteria.
    let listed = socket.registered(&app, on_orders(doc! { "condition": [1] })).await;
    socket.says(&app, doc! { "objType": "UNREGISTER", "onEvents": [listed.as_str()] }).await;
    assert_eq!(socket.next().await.get_str("type").ok(), Some("UNREGISTER"));
    assert_eq!(app.ws_hub.channels(), 0);
    // An event whose account went while it was checked is registered nowhere.
    let lost_id = ObjectId::new();
    let (lost, kept_of_lost) = registration_of(&app, socket.client(), &doc! { "eventType": "CUSTOM_WS_EVENTS", "apiName": "orders", "apiPath": "an account which went", "eventId": lost_id.to_hex() }, None).await;
    assert_eq!((lost.entry(), kept_of_lost, lost.event_id, lost.what), (None, None, lost_id, What::CustomWsEvents));
    // What an event goes by in the logs and in the groups : the names of its instance and of its custom API as they are kept.
    let of_table = doc! { "apiCategory": "INSTANCES", "instanceName": "mongo", "databaseName": "shop", "collectionName": "orders", "instanceApiName": "GEN_GET_ALL" };
    assert_eq!(
        id_of_event(&app, &of_table, shop.id).await.as_deref(),
        Some("Instance APIs:mongo:shop:orders:Get all - gen")
    );
    let of_gone = doc! { "apiCategory": "INSTANCES", "instanceName": "gone", "databaseName": "d", "collectionName": "c", "instanceApiName": "GEN_PUT" };
    assert_eq!(
        id_of_event(&app, &of_gone, shop.id).await.as_deref(),
        Some("Instance APIs:gone:d:c:undefined"),
        "an id which is no API has no name"
    );
    assert_eq!(
        id_of_event(
            &app,
            &doc! { "apiCategory": "CUSTOM_APIS", "customApiName": "getOrders", "user": shop.id },
            shop.id
        )
        .await
        .as_deref(),
        Some("Custom APIs:getOrders")
    );
    assert_eq!(
        id_of_event(&app, &doc! { "apiCategory": "CUSTOM_APIS", "customApiName": "gone", "user": shop.id }, shop.id)
            .await,
        None
    );
    // Valid and invalid events of one message are answered together, each in its list.
    let (valid, invalid) = socket
        .registers(
            &app,
            vec![
                on_orders(doc! { "condition": { "criteria": { "status": "paid" } } }),
                doc! { "eventType": "CUSTOM_APIS", "apiName": "nothing" },
                on_orders(doc! {}),
            ],
        )
        .await;
    assert_eq!((valid.len(), invalid.len()), (2, 1));
    assert_eq!(app.ws_hub.channels(), 2);
    assert_eq!(socket.client().registrations(), 4);
    socket.leaves(&app).await;
    assert_eq!((app.ws_clients.count(), app.ws_hub.channels()), (0, 0));
    crate::testing::drop_database(&app).await;
}

#[tokio::test]
async fn an_event_takes_the_token_of_its_authentication_provider() {
    let Some((app, _root)) = installation("ws_providers").await else { return };
    let shop = account(&app, "ADMIN", "shop").await;
    group(&app, &shop, "everything", true, &[]).await;
    custom_event(&app, &shop, "orders").await;
    ws_event(
        &app,
        &shop,
        doc! { "name": "of-staff", "apiCategory": "WEB_SOCKET_EVENT", "authProviders": ["staff", "", "staff"] },
    )
    .await;
    ws_event(&app, &shop, doc! { "name": "of-nobody", "apiCategory": "WEB_SOCKET_EVENT", "authProviders": ["gone"] })
        .await;
    let (_, token) = api_user(&app, &shop, "app", &["everything"]).await;
    let on = |name: &str| doc! { "eventType": "CUSTOM_WS_EVENTS", "apiName": name };

    // An account without providers : nothing to prove beyond the token of the API user.
    let mut socket = Socket::connected(&app, &format!("x-am-authorization={token}")).await;
    let (valid, invalid) = socket.registers(&app, vec![on("orders"), on("of-staff"), on("of-nobody")]).await;
    assert_eq!((valid.len(), invalid.len()), (3, 0));
    socket.leaves(&app).await;

    // With providers, an event takes the token of one of its own : of the first of the account when it names none.
    for (name, kind) in [("staff", "CUSTOM_TOKEN_GENERATOR"), ("Customers", "DB_TOKEN_GENERATOR")] {
        insert(&app, Model::TokenGenerators, doc! { "_id": ObjectId::new(), "guid": format!("provider-{name}"), "name": name, "generatorType": kind, "user": shop.id, "active": true }).await;
    }
    let mut socket = Socket::connected(&app, &format!("x-am-authorization={token}")).await;
    let needs = |event: &str, providers: &str, headers: &str| {
        (
            Some(400),
            format!(
                "You can not register for this event [{event}] with the token you connected with, it accepts the token of auth provider {providers} only. Please provide the token of any one of them in {headers} in your websocket connection query string."
            ),
        )
    };
    assert_eq!(
        socket.refused(&app, on("orders")).await,
        needs("orders", "[Customers]", "[x-am-user-authorization]"),
        "the first provider by its name"
    );
    assert_eq!(socket.refused(&app, on("of-staff")).await, needs("of-staff", "[staff]", "[x-custom-authorization]"));
    assert_eq!(
        socket.refused(&app, on("of-nobody")).await,
        (Some(400), "Auth provider [gone] of websocket event [of-nobody] is not found or is not active. Please select a valid auth provider for this websocket event.".to_owned())
    );
    assert_eq!(socket.client().registrations(), 0);
    socket.leaves(&app).await;

    // The providers whose tokens a connection is checked against : the ones it names, else the ones whose tokens it carries.
    insert(&app, Model::TokenGenerators, doc! { "_id": ObjectId::new(), "guid": "provider-Members", "name": "Members", "generatorType": "DB_TOKEN_GENERATOR", "user": shop.id, "active": true }).await;
    let providers =
        app.find(collection::AUTH_PROVIDERS, doc! { "user": shop.id, "active": true }).await.expect("the providers");
    let secret = access::jwt_secret(&app).await.expect("read").expect("a secret");
    let user_token = |claims: Document| {
        let mut said = Map::new();
        for (name, value) in claims {
            said.insert(name, serde_json::from_str(&am_value::json::to_string(&value)).expect("JSON"));
        }
        signed(&app, &said, &secret, 3600.0)
    };
    let names = async |query: String| names_to_validate(&app, &crate::ws::qs::parse(&query), &providers).await;
    assert_eq!(
        names("authProviders=Customers, staff ,".to_owned()).await,
        Ok(vec!["Customers".to_owned(), "staff".to_owned()])
    );
    assert_eq!(
        names("authTokenInfo=only-this&authProviders=not-this".to_owned()).await,
        Ok(vec!["only-this".to_owned()])
    );
    assert_eq!(names("authProviders=a&authProviders=b".to_owned()).await, Ok(vec!["a".to_owned(), "b".to_owned()]));
    assert_eq!(names(String::new()).await, Ok(Vec::new()));
    assert_eq!(names("x-custom-authorization=a-token".to_owned()).await, Ok(vec!["staff".to_owned()]));
    // A token of a user of a table says which provider made it : it is checked against that one, not against the
    // other providers of tables.
    let of_customers = user_token(
        doc! { providers::PROVIDER_OF_TOKEN: "Customers", providers::ACCOUNT_OF_TOKEN: shop.text(), "name": "Ada" },
    );
    assert_eq!(names(format!("x-am-user-authorization={of_customers}")).await, Ok(vec!["Customers".to_owned()]));
    assert_eq!(
        names(format!("x-am-user-authorization={of_customers}&x-custom-authorization=a-token")).await,
        Ok(vec!["staff".to_owned(), "Customers".to_owned()])
    );
    // A token made before tokens named their account names its provider in `name`.
    let older = user_token(doc! { "name": "Members" });
    assert_eq!(names(format!("x-am-user-authorization={older}")).await, Ok(vec!["Members".to_owned()]));
    // What is no token names no provider : every provider of tables is asked.
    assert_eq!(
        names("x-am-user-authorization=not-a-token".to_owned()).await,
        Ok(vec!["Customers".to_owned(), "Members".to_owned()])
    );
    // A provider which was renamed, removed or deactivated since the token was made.
    let of_nobody =
        user_token(doc! { providers::PROVIDER_OF_TOKEN: "Renamed", providers::ACCOUNT_OF_TOKEN: shop.text() });
    assert_eq!(
        names(format!("x-am-user-authorization={of_nobody}")).await,
        Err(vec![Bson::Document(
            doc! { "code": 400, "message": "Auth provider [Renamed] of the token provided in [x-am-user-authorization] is not found or is not active." }
        )])
    );
    assert_eq!(
        refusal(Socket::open(&app, &format!("x-am-authorization={token}&x-am-user-authorization={of_nobody}")).await)
            .len(),
        1
    );

    // An event takes a client which proved a token of one of its providers when it connected.
    let socket = Socket::connected(&app, &format!("x-am-authorization={token}")).await;
    let proved = |names: &[&str]| {
        let (outbox, _frames) = Outbox::new();
        let mut validated = socket.client().validated.clone();
        validated.provider_names = names.iter().map(|name| Box::from(*name)).collect();
        super::tests::made(0, outbox, validated, socket.client().groups.read().to_vec(), "", Document::new())
    };
    let account = Bson::ObjectId(shop.id);
    let event_of = async |name: &str| {
        find_one(&app, Model::WebSocketEvents, &doc! { "name": name, "user": shop.id })
            .await
            .expect("read")
            .expect("the event")
    };
    let (of_staff, orders_event) = (event_of("of-staff").await, event_of("orders").await);
    assert_eq!(check_providers_of_event(&app, &proved(&["staff"]), &on("of-staff"), &of_staff, &account).await, Ok(()));
    assert_eq!(
        check_providers_of_event(&app, &proved(&["Members", "staff"]), &on("of-staff"), &of_staff, &account).await,
        Ok(())
    );
    assert!(
        check_providers_of_event(&app, &proved(&["Customers", "Members"]), &on("of-staff"), &of_staff, &account)
            .await
            .is_err()
    );
    // An event which names no provider takes the token of the first provider of the account, by its name.
    assert_eq!(
        check_providers_of_event(&app, &proved(&["Customers"]), &on("orders"), &orders_event, &account).await,
        Ok(())
    );
    assert!(check_providers_of_event(&app, &proved(&["staff"]), &on("orders"), &orders_event, &account).await.is_err());
    // What is no event of WebSocket Events asks for no provider.
    assert_eq!(check_providers_of_event(&app, &proved(&[]), &on("orders"), &Document::new(), &account).await, Ok(()));
    socket.leaves(&app).await;

    // A client says which providers its tokens are of, or sends them : what it sends has to be one.
    let asked = Socket::open(&app, &format!("x-am-authorization={token}&authProviders=Customers")).await;
    assert_eq!(refusal(asked), [(None, "Please provide value of [x-am-user-authorization].".to_owned())]);
    let no_token = Socket::open(
        &app,
        &format!("x-am-authorization={token}&authProviders=Customers&x-am-user-authorization=not-a-token"),
    )
    .await;
    assert_eq!(
        refusal(no_token),
        [(None, "Unable to extract information from token of this header [x-am-user-authorization].".to_owned())]
    );
    let no_custom = Socket::open(&app, &format!("x-am-authorization={token}&authProviders=staff")).await;
    assert_eq!(refusal(no_custom), [(None, "Please provide value of 'x-custom-authorization'.".to_owned())]);
    // A name which is no provider of the account asks for none.
    Socket::connected(&app, &format!("x-am-authorization={token}&authProviders=nobody")).await.leaves(&app).await;
    assert_eq!(app.ws_clients.count(), 0);
    crate::testing::drop_database(&app).await;
}

// ───────────────────────────────── what is told ─────────────────────────────────

#[tokio::test]
async fn the_clients_of_an_event_are_told_what_their_conditions_pick() {
    let Some((app, _root)) = installation("ws_notify").await else { return };
    let shop = account(&app, "ADMIN", "shop").await;
    let other = account(&app, "ADMIN", "other").await;
    for owner in [&shop, &other] {
        group(&app, owner, "everything", true, &[]).await;
        custom_event(&app, owner, "orders").await;
    }
    custom_event(&app, &shop, "orders-archive").await;
    let (_, token) = api_user(&app, &shop, "app", &["everything"]).await;
    let (_, other_token) = api_user(&app, &other, "app", &["everything"]).await;
    let mut everything = Socket::connected(&app, &format!("x-am-authorization={token}")).await;
    let mut of_42 = Socket::connected(&app, &format!("x-am-authorization={token}")).await;
    let mut archive = Socket::connected(&app, &format!("x-am-authorization={token}")).await;
    let mut theirs = Socket::connected(&app, &format!("x-am-authorization={other_token}")).await;
    let all_id = everything.registered(&app, on_orders(doc! { "getEventData": true })).await;
    let quiet_id = everything.registered(&app, on_orders(doc! {})).await;
    let picked_id = of_42.registered(&app, on_orders(doc! { "getEventData": true, "select": { "total": 1 }, "condition": { "conditionType": "RESPONSE", "criteria": { "recipientId": "42" } } })).await;
    archive
        .registered(&app, doc! { "eventType": "CUSTOM_WS_EVENTS", "apiName": "orders-archive", "getEventData": true })
        .await;
    theirs.registered(&app, on_orders(doc! { "getEventData": true })).await;
    let tell = |data: Bson| {
        let app = Arc::clone(&app);
        let user = shop.text();
        async move { crate::ws::tell_now(&app, &user, &orders(), &doc! { "success": true, "data": data }).await }
    };
    let notification = |id: &str, data: Option<Bson>| {
        let mut response = doc! { "eventId": id };
        if let Some(data) = data {
            response.insert("eventData", data);
        }
        doc! { "type": "NOTIFICATION", "response": response }
    };

    // A row of person 42 : the client of that person gets what it selected, the clients without a condition all of it.
    let row = doc! { "recipientId": "42", "total": 9, "note": "for 42 only" };
    assert_eq!(tell(Bson::Document(row.clone())).await, 3, "two registrations without a condition, and the one of 42");
    let mut to_everything = vec![everything.next().await, everything.next().await];
    to_everything.sort_by_key(|message| {
        message.get_document("response").is_ok_and(|response| response.contains_key("eventData"))
    });
    assert_eq!(to_everything, [notification(&quiet_id, None), notification(&all_id, Some(Bson::Document(row)))]);
    assert_eq!(of_42.next().await, notification(&picked_id, Some(Bson::Document(doc! { "total": 9 }))));
    // A row of somebody else : not the client of 42.
    assert_eq!(tell(Bson::Document(doc! { "recipientId": "7", "total": 1 })).await, 2);
    assert_eq!(
        (everything.next().await.get_str("type").ok(), everything.next().await.get_str("type").ok()),
        (Some("NOTIFICATION"), Some("NOTIFICATION"))
    );
    of_42.stays_quiet().await;
    // A list : whoever has a row in it gets the list.
    let rows = Bson::Array(vec![
        Bson::Document(doc! { "recipientId": "7", "total": 1 }),
        Bson::Document(doc! { "recipientId": "42", "total": 2 }),
    ]);
    assert_eq!(tell(rows).await, 3);
    assert_eq!(
        of_42.next().await,
        notification(
            &picked_id,
            Some(Bson::Array(vec![Bson::Document(doc! { "total": 1 }), Bson::Document(doc! { "total": 2 })]))
        )
    );
    everything.next().await;
    everything.next().await;
    // An event whose name begins the same, and the same event of another account : not told.
    archive.stays_quiet().await;
    theirs.stays_quiet().await;
    assert_eq!(crate::ws::tell_now(&app, &other.text(), &orders(), &doc! { "data": { "recipientId": "42" } }).await, 1);
    assert_eq!(theirs.next().await.get_str("type").ok(), Some("NOTIFICATION"));
    of_42.stays_quiet().await;

    // A registration which was taken back is not told any more ; the others are.
    everything.says(&app, doc! { "objType": "UNREGISTER", "onEvents": [quiet_id.as_str()] }).await;
    assert_eq!(
        everything.next().await,
        doc! { "type": "UNREGISTER", "response": { "objType": "UNREGISTER", "onEvents": [quiet_id.as_str()] } }
    );
    assert_eq!(everything.client().registrations(), 1);
    assert_eq!(tell(Bson::Document(doc! { "recipientId": "1" })).await, 1);
    assert_eq!(everything.next().await, notification(&all_id, Some(Bson::Document(doc! { "recipientId": "1" }))));
    // A client which went is not found any more.
    everything.leaves(&app).await;
    assert_eq!(tell(Bson::Document(doc! { "recipientId": "1" })).await, 0);
    assert_eq!(tell(Bson::Document(doc! { "recipientId": "42" })).await, 1);
    of_42.next().await;
    for socket in [of_42, archive, theirs] {
        socket.leaves(&app).await;
    }
    assert_eq!(tell(Bson::Document(doc! { "recipientId": "42" })).await, 0);
    assert_eq!((app.ws_clients.count(), app.ws_hub.channels()), (0, 0));
    crate::testing::drop_database(&app).await;
}

#[tokio::test]
async fn the_clients_of_this_process_are_told_without_a_word_to_redis() {
    use futures_util::StreamExt as _;
    let Some((app, _root)) = installation("ws_told_here").await else { return };
    let shop = account(&app, "ADMIN", "shop").await;
    group(&app, &shop, "everything", true, &[]).await;
    custom_event(&app, &shop, "orders").await;
    let (_, token) = api_user(&app, &shop, "app", &["everything"]).await;
    let mut here = Socket::connected(&app, &format!("x-am-authorization={token}")).await;
    let id = here.registered(&app, on_orders(doc! { "getEventData": true })).await;
    let key = here.client().events.lock()[0].entry().expect("an entry").key;
    // A client of another server : its registration is in Redis, and its server listens on its channel.
    let elsewhere_id = ObjectId::new().to_hex();
    let mut on_event = on_orders(doc! { "getEventData": true, "condition": { "criteria": {} } });
    on_event.insert("eventId", elsewhere_id.as_str());
    let elsewhere = entry_of(&shop.text(), &ObjectId::new().to_hex(), &on_event).expect("an entry");
    assert!(registry::keep(&app, &[&elsewhere], 60).await);
    let mut other_server = app.events.subscribe(&[elsewhere.key.as_str()]).await.expect("subscribed");
    // Somebody who listens on the channel of the client of this process, next to the process.
    let mut next_to_it = app.events.subscribe(&[key.as_str()]).await.expect("subscribed");

    // One call tells both : the client of this process over its socket, the other one through Redis.
    assert_eq!(crate::ws::tell_now(&app, &shop.text(), &orders(), &doc! { "data": { "a": 1 } }).await, 2);
    assert_eq!(
        here.next().await,
        doc! { "type": "NOTIFICATION", "response": { "eventId": id.as_str(), "eventData": { "a": 1 } } }
    );
    let published = tokio::time::timeout(Duration::from_secs(10), other_server.next())
        .await
        .expect("the other server is told in time")
        .expect("a message");
    assert_eq!(
        published.get_payload::<String>().expect("a text"),
        format!(r#"{{"type":"NOTIFICATION","response":{{"eventId":"{elsewhere_id}","eventData":{{"a":1}}}}}}"#)
    );
    // Nothing was published for the client of this process : it was told here.
    assert!(tokio::time::timeout(Duration::from_millis(300), next_to_it.next()).await.is_err());
    here.stays_quiet().await;
    // What another server publishes for it still reaches it, through Redis.
    app.events.publish(&key, r#"{"type":"NOTIFICATION","response":{"eventId":"from-another-server"}}"#).await;
    assert_eq!(here.next().await, doc! { "type": "NOTIFICATION", "response": { "eventId": "from-another-server" } });
    registry::forget(&app, &[&elsewhere]).await;
    here.leaves(&app).await;
    crate::testing::drop_database(&app).await;
}

#[tokio::test]
async fn an_event_which_is_removed_lets_its_clients_go() {
    let Some((app, _root)) = installation("ws_unregister").await else { return };
    let shop = account(&app, "ADMIN", "shop").await;
    group(&app, &shop, "everything", true, &[]).await;
    custom_event(&app, &shop, "orders").await;
    let (_, token) = api_user(&app, &shop, "app", &["everything"]).await;
    let mut socket = Socket::connected(&app, &format!("x-am-authorization={token}")).await;
    let id = socket.registered(&app, on_orders(doc! {})).await;
    let key = socket.client().events.lock()[0].entry().expect("an entry").key;
    until("the channel is listened to", async || app.ws_hub.is_listening().await).await;
    // What the page of the events publishes when an event is removed (`wsEventDeleted`).
    app.events.publish(&key, r#"{"type":"UNREGISTER"}"#).await;
    assert_eq!(socket.next().await, doc! { "type": "UNREGISTER", "response": { "eventId": id.as_str() } });
    // The channel is not listened to any more : what is published on it afterwards reaches nobody.
    let subscribers = async || {
        let mut connection = app.events.connection().await.expect("Redis");
        let (_, count): (String, u64) =
            redis::cmd("PUBSUB").arg("NUMSUB").arg(&key).query_async(&mut connection).await.expect("answered");
        count
    };
    until("the channel is left", async || subscribers().await == 0).await;
    app.events.publish(&key, r#"{"type":"NOTIFICATION","response":{"eventId":"x"}}"#).await;
    socket.stays_quiet().await;
    socket.leaves(&app).await;
    crate::testing::drop_database(&app).await;
}

// ───────────────────────────────── what Redis keeps ─────────────────────────────────

#[tokio::test]
async fn the_registrations_are_found_by_their_lists() {
    let Some((app, _root)) = installation("ws_registry").await else { return };
    // Keys of this test only : the Redis is the one of every test.
    let user = ObjectId::new().to_hex();
    let prefix = |tail: &str| format!("AM:important:ws:cli:{user}:custom-ws-event:orders:{tail}");
    let entry =
        |tail: &str, member: &str| Entry::listed_under(&prefix(tail), member, format!(r#"{{"member":"{member}"}}"#));
    let (one, two, longer) = (entry("1:2", "g1:e1"), entry("1:2", "g2:e2"), entry("1:23", "g3:e3"));
    assert!(registry::keep(&app, &[&one, &two, &longer], 60).await);
    let found = registry::clients(&app, &[prefix("1:2"), prefix("1:23"), prefix("9:9")]).await;
    let keys_of = |list: &[(String, String)]| {
        let mut keys: Vec<String> = list.iter().map(|(key, _)| key.clone()).collect();
        keys.sort();
        keys
    };
    // A condition whose hash only begins the same has clients of its own : `KEYS …:1:2*` found them too.
    assert_eq!(keys_of(&found[0]), [one.key.clone(), two.key.clone()]);
    assert_eq!(keys_of(&found[1]), [longer.key.as_str()]);
    assert!(found[2].is_empty());
    assert!(found[0].iter().any(|(key, value)| *key == one.key && value == r#"{"member":"g1:e1"}"#));
    assert!(registry::clients(&app, &[]).await.is_empty());
    assert_eq!(kept(&app, &one.key).await.as_deref(), Some(r#"{"member":"g1:e1"}"#));

    // A member whose key is gone (its process ended without a word) is left out, and taken out of its list.
    crate::kv::remove(&app, &[two.key.as_str()]).await;
    let list = registry::list_of(&prefix("1:2"));
    let members = async || {
        let mut members = crate::kv::members(&app, &list).await;
        members.sort();
        members
    };
    assert_eq!(members().await, ["g1:e1", "g2:e2"]);
    assert_eq!(keys_of(&registry::clients(&app, &[prefix("1:2")]).await[0]), [one.key.as_str()]);
    assert_eq!(members().await, ["g1:e1"]);
    // Keeping it again writes it again : what Redis lost comes back.
    assert!(registry::keep(&app, &[&two], 60).await);
    assert_eq!(keys_of(&registry::clients(&app, &[prefix("1:2")]).await[0]), [one.key.clone(), two.key.clone()]);

    // The keys live as long as they are kept for, and the lists with them.
    let seconds = async |key: &str| {
        let mut connection = app.events.connection().await.expect("Redis");
        redis::cmd("TTL").arg(key).query_async::<i64>(&mut connection).await.expect("answered")
    };
    for key in [one.key.as_str(), list.as_str()] {
        let left = seconds(key).await;
        assert!((1..=60).contains(&left), "{key} : {left} s");
    }
    assert!(registry::keep(&app, &[&one], KEEP_SECONDS).await);
    assert!(seconds(&one.key).await > 10_000);
    assert!(seconds(&list).await > 10_000);

    // Forgetting removes the key and the place in the list ; a list without members is gone.
    registry::forget(&app, &[&one, &two]).await;
    assert_eq!(kept(&app, &one.key).await, None);
    assert!(registry::clients(&app, &[prefix("1:2")]).await[0].is_empty());
    assert_eq!(seconds(&list).await, -2, "no list any more");
    registry::forget(&app, &[&longer]).await;
    registry::forget(&app, &[]).await;
    assert!(registry::keep(&app, &[], 60).await);

    // The tabs of an account.
    let tab = Entry::listed_under(&registry::tabs_prefix(&user), "tab-1", "{}".to_owned());
    registry::keep(&app, &[&tab], 60).await;
    assert_eq!(registry::tabs_of(&app, &user).await, [tab.key.as_str()]);
    assert!(registry::tabs_of(&app, &ObjectId::new().to_hex()).await.is_empty());
    registry::forget(&app, &[&tab]).await;
    assert!(registry::tabs_of(&app, &user).await.is_empty());

    // The shapes of the conditions, with the time each has left ; one whose key is gone leaves the list.
    let mut shaped = entry("7:8", "g4:e4");
    let shape_key = format!("AM:important:ws:con:{user}:custom-ws-event:orders:7");
    shaped.shape = Some((shape_key.clone(), r#"{"condition":{"criteria":{"a":""}}}"#.to_owned()));
    registry::keep(&app, &[&shaped], 60).await;
    let of_test = |shapes: Vec<(String, String, i64)>| {
        shapes.into_iter().filter(|(key, ..)| *key == shape_key).collect::<Vec<_>>()
    };
    let read = of_test(registry::shapes(&app, "").await);
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].1, r#"{"condition":{"criteria":{"a":""}}}"#);
    assert!((1..=60).contains(&read[0].2), "{} s", read[0].2);
    // Those of one account only : the agent of a sandbox keeps no others.
    assert_eq!(of_test(registry::shapes(&app, &format!("AM:important:ws:con:{user}:")).await), read);
    assert!(of_test(registry::shapes(&app, "AM:important:ws:con:somebody-else:").await).is_empty());
    crate::kv::remove(&app, &[shape_key.as_str()]).await;
    assert!(of_test(registry::shapes(&app, "").await).is_empty());
    assert!(!crate::kv::members(&app, "AM:important:ws:idx:shapes").await.contains(&shape_key));
    registry::forget(&app, &[&shaped]).await;

    // Many at once : more than one round trip takes.
    let many: Vec<Entry> = (0..1200).map(|at| entry("5:5", &format!("g{at}:e{at}"))).collect();
    let listed: Vec<&Entry> = many.iter().collect();
    assert!(registry::keep(&app, &listed, 60).await);
    assert_eq!(registry::clients(&app, &[prefix("5:5")]).await[0].len(), 1200);
    let messages: Vec<(String, String)> = many.iter().map(|entry| (entry.key.clone(), "{}".to_owned())).collect();
    registry::publish(&app, &messages).await;
    registry::publish(&app, &[]).await;
    registry::forget(&app, &listed).await;
    assert!(registry::clients(&app, &[prefix("5:5")]).await[0].is_empty());
    crate::testing::drop_database(&app).await;
}

#[tokio::test]
async fn what_redis_lost_is_written_again() {
    let Some((app, _root)) = installation("ws_keep_alive").await else { return };
    let shop = account(&app, "ADMIN", "shop").await;
    group(&app, &shop, "everything", true, &[]).await;
    custom_event(&app, &shop, "orders").await;
    let (_, token) = api_user(&app, &shop, "app", &["everything"]).await;
    let mut socket = Socket::connected(&app, &format!("x-am-authorization={token}")).await;
    let id = socket
        .registered(&app, on_orders(doc! { "getEventData": true, "condition": { "criteria": { "status": "paid" } } }))
        .await;
    let entry = socket.client().events.lock()[0].entry().expect("an entry");
    let (shape_key, shape) = entry.shape.clone().expect("a shape");
    let (list, member) = entry.listed.clone().expect("a list");
    assert_eq!(kept(&app, &entry.key).await.as_deref(), Some(entry.value.as_str()));
    assert_eq!(kept(&app, &shape_key).await.as_deref(), Some(shape.as_str()));
    assert_eq!(crate::kv::members(&app, &list).await, [member.as_str()]);
    assert_eq!(app.ws_shapes.with_prefix(&shape_key), [(shape_key.clone(), shape.clone())]);
    let paid = doc! { "data": { "status": "paid", "total": 5 } };
    assert_eq!(crate::ws::tell_now(&app, &shop.text(), &orders(), &paid).await, 1);
    socket.next().await;

    // Redis comes back empty : the keys, the lists and the shapes are gone, here too.
    crate::kv::remove(&app, &[entry.key.as_str(), shape_key.as_str(), list.as_str()]).await;
    app.ws_shapes.remove_prefix(&format!("{shape_key}*"));
    assert_eq!(crate::ws::tell_now(&app, &shop.text(), &orders(), &paid).await, 0);
    // Keeping alive writes every registration of this process again.
    keep_all(&app).await;
    assert_eq!(kept(&app, &entry.key).await.as_deref(), Some(entry.value.as_str()));
    assert_eq!(kept(&app, &shape_key).await.as_deref(), Some(shape.as_str()));
    assert_eq!(crate::kv::members(&app, &list).await, [member]);
    assert_eq!(app.ws_shapes.with_prefix(&shape_key).len(), 1);
    assert_eq!(crate::ws::tell_now(&app, &shop.text(), &orders(), &paid).await, 1);
    assert_eq!(
        socket.next().await,
        doc! { "type": "NOTIFICATION", "response": { "eventId": id.as_str(), "eventData": { "status": "paid", "total": 5 } } }
    );
    // What the other processes read of the shapes when they start, and every five minutes.
    app.ws_shapes.remove_prefix(&format!("{shape_key}*"));
    crate::ws::read_shapes(&app).await;
    assert_eq!(app.ws_shapes.with_prefix(&shape_key), [(shape_key.clone(), shape)]);
    // A shape whose key never ends in Redis is kept as long here.
    let for_ever = format!("AM:important:ws:con:{}:custom-ws-event:for-ever:1", shop.text());
    assert!(crate::kv::set(&app, &for_ever, r#"{"condition":{}}"#, 0).await);
    assert!(crate::kv::add_member(&app, "AM:important:ws:idx:shapes", &for_ever).await);
    crate::ws::read_shapes(&app).await;
    assert_eq!(app.ws_shapes.with_prefix(&for_ever), [(for_ever.clone(), r#"{"condition":{}}"#.to_owned())]);
    crate::kv::remove(&app, &[for_ever.as_str()]).await;
    app.ws_shapes.remove_prefix(&for_ever);
    socket.leaves(&app).await;
    assert_eq!(kept(&app, &entry.key).await, None);
    assert!(
        kept(&app, &shape_key).await.is_some(),
        "the shape stays for the clients of the other processes, and expires"
    );
    crate::testing::drop_database(&app).await;
}

#[tokio::test]
async fn a_shape_is_said_to_the_other_processes_once_while_it_lives() {
    use futures_util::StreamExt as _;
    let Some((app, _root)) = installation("ws_shape_said_once").await else { return };
    let shop = account(&app, "ADMIN", "shop").await;
    group(&app, &shop, "everything", true, &[]).await;
    custom_event(&app, &shop, "orders").await;
    let (_, token) = api_user(&app, &shop, "app", &["everything"]).await;
    // What this process says of the shapes, as the other processes hear it.
    let mut heard = app.events.subscribe(&[SHAPES_CHANNEL]).await.expect("subscribed");
    let waits = async |criteria: Document| {
        let mut socket = Socket::connected(&app, &format!("x-am-authorization={token}")).await;
        socket.registered(&app, on_orders(doc! { "condition": { "criteria": criteria } })).await;
        let shape = socket.client().events.lock()[0].entry().expect("an entry").shape.expect("a shape");
        (socket, shape)
    };
    // The first client which waits with a condition on « status » says its shape ; the next one, which waits for
    // another status, has the same shape : nothing is said again. A condition on « total » is another shape.
    let (paid, (status, shape)) = waits(doc! { "status": "paid" }).await;
    let (sent, (again, sent_shape)) = waits(doc! { "status": "sent" }).await;
    assert_eq!(again, status);
    assert!(same_shape(&shape, &sent_shape), "{shape} and {sent_shape}");
    let (total, (other, _)) = waits(doc! { "total": 5 }).await;
    // Past half of its life here, the shape is said again with the next client which waits with it.
    app.ws_shapes.set(&status, &shape, i64::try_from(KEEP_SECONDS / 2).expect("seconds") - 60);
    let (late, _) = waits(doc! { "status": "late" }).await;
    let (_, left) = app.ws_shapes.held(&status).expect("held");
    assert!(left.expect("a time to live") > Duration::from_secs(KEEP_SECONDS - 60), "kept for its whole life again");

    // What was said, up to a word of the test : the shapes of this account only (the Redis is the one of every test).
    let end = format!("the end of {}", shop.text());
    app.events.publish(SHAPES_CHANNEL, &end).await;
    let own = format!("{}:{}:", keys::CONDITIONS, shop.text());
    let mut said = Vec::new();
    loop {
        let message = tokio::time::timeout(Duration::from_secs(10), heard.next())
            .await
            .expect("heard in time")
            .expect("a message");
        let text = message.get_payload::<String>().expect("a text");
        if text == end {
            break;
        }
        let Ok(Bson::Document(event)) = am_value::json::parse(&text) else { continue };
        let key = event.get_document("data").ok().and_then(|data| data.get_str("key").ok()).unwrap_or_default();
        if event.get_str("type").ok() == Some("ADD_KEY_WS") && key.starts_with(&own) {
            said.push(key.to_owned());
        }
    }
    assert_eq!(said, [status.clone(), other, status]);
    for socket in [paid, sent, total, late] {
        socket.leaves(&app).await;
    }
    crate::testing::drop_database(&app).await;
}

#[tokio::test]
async fn the_connection_which_listens_is_made_again_with_its_channels() {
    let Some((app, _root)) = installation("ws_hub").await else { return };
    let shop = account(&app, "ADMIN", "shop").await;
    group(&app, &shop, "everything", true, &[]).await;
    custom_event(&app, &shop, "orders").await;
    let (_, token) = api_user(&app, &shop, "app", &["everything"]).await;
    let mut socket = Socket::connected(&app, &format!("x-am-authorization={token}")).await;
    // A number of channels no other test has : the connection of this test is found by it.
    let events: Vec<Document> =
        (0..37).map(|at| on_orders(doc! { "getEventData": true, "condition": { "criteria": { "n": at } } })).collect();
    let (valid, invalid) = socket.registers(&app, events).await;
    assert_eq!((valid.len(), invalid.len()), (37, 0));
    assert_eq!(app.ws_hub.channels(), 37);
    assert!(app.ws_hub.is_listening().await);
    let entry = socket.client().events.lock().iter().find_map(Registered::entry).expect("an entry");

    // Redis drops the connection, and loses a key meanwhile.
    let mut connection = app.events.connection().await.expect("Redis");
    let listed: String = redis::cmd("CLIENT")
        .arg("LIST")
        .arg("TYPE")
        .arg("pubsub")
        .query_async(&mut connection)
        .await
        .expect("the connections");
    let ours: Vec<&str> = listed.lines().filter(|line| line.split(' ').any(|field| field == "sub=37")).collect();
    assert_eq!(ours.len(), 1, "the connection of this test : {listed}");
    let id = ours[0].split(' ').find_map(|field| field.strip_prefix("id=")).expect("an id");
    crate::kv::remove(&app, &[entry.key.as_str()]).await;
    let killed: i64 =
        redis::cmd("CLIENT").arg("KILL").arg("ID").arg(id).query_async(&mut connection).await.expect("killed");
    assert_eq!(killed, 1);

    // It is made again with its channels, and what was lost is written again.
    until("the registration is written again", async || kept(&app, &entry.key).await.is_some()).await;
    until("the connection listens again", async || app.ws_hub.is_listening().await).await;
    let subscribed = async || {
        let mut connection = app.events.connection().await.expect("Redis");
        let (_, count): (String, u64) =
            redis::cmd("PUBSUB").arg("NUMSUB").arg(&entry.key).query_async(&mut connection).await.expect("answered");
        count == 1
    };
    until("the channel is subscribed again", subscribed).await;
    assert_eq!(app.ws_hub.channels(), 37);
    socket.told();
    let n = am_value::json::parse(&entry.value)
        .ok()
        .and_then(|value| {
            value.as_document().and_then(|value| {
                value.get_document("condition").ok()?.get_document("criteria").ok()?.get("n").cloned()
            })
        })
        .expect("the value of the condition");
    assert_eq!(crate::ws::tell_now(&app, &shop.text(), &orders(), &doc! { "data": { "n": n } }).await, 1);
    assert_eq!(socket.next().await.get_str("type").ok(), Some("NOTIFICATION"));
    socket.leaves(&app).await;
    assert_eq!(app.ws_hub.channels(), 0);
    crate::testing::drop_database(&app).await;
}

#[tokio::test]
async fn the_clients_of_a_process_which_stops_are_all_forgotten() {
    let Some((app, _root)) = installation("ws_close_all").await else { return };
    let shop = account(&app, "ADMIN", "shop").await;
    group(&app, &shop, "everything", true, &[]).await;
    custom_event(&app, &shop, "orders").await;
    sync_token(&app, &shop, "the-sync-token").await;
    let (_, token) = api_user(&app, &shop, "app", &["everything"]).await;
    let mut sockets = Vec::new();
    for at in 0..20 {
        let mut socket = Socket::connected(&app, &format!("x-am-authorization={token}")).await;
        socket.registered(&app, on_orders(doc! { "condition": { "criteria": { "n": at % 3 } } })).await;
        sockets.push(socket);
    }
    let mut local =
        Socket::connected(&app, "authTokenInfo=ws-local-client-sync&authorization=the-sync-token&user-path=shop").await;
    local.registered(&app, doc! { "eventType": "LOCAL_CLIENT_SYNC_EVENTS" }).await;
    let keys: Vec<String> = sockets
        .iter()
        .chain([&local])
        .filter_map(|socket| socket.client().events.lock()[0].entry().map(|entry| entry.key))
        .collect();
    assert_eq!(keys.len(), 21);
    assert_eq!((app.ws_clients.count(), app.ws_hub.channels()), (21, 21));

    close_all(&app).await;
    assert_eq!((app.ws_clients.count(), app.ws_hub.channels()), (0, 0));
    for key in &keys {
        assert_eq!(kept(&app, key).await, None, "{key}");
    }
    for at in 0..3 {
        assert_eq!(crate::ws::tell_now(&app, &shop.text(), &orders(), &doc! { "data": { "n": at } }).await, 0);
    }
    // Each of them is told that the server goes away, which is no refusal : it comes back.
    for socket in sockets.iter_mut().chain([&mut local]) {
        assert_eq!(socket.told(), [Frame::GoingAway]);
        assert!(!socket.client().is_open());
        assert_eq!(socket.client().registrations(), 0);
    }
    // What a socket does once its client is forgotten changes nothing.
    closed(&app, sockets[0].client()).await;
    sockets[0].says(&app, doc! { "objType": "REGISTER", "onEvents": [on_orders(doc! {})] }).await;
    assert_eq!(sockets[0].told(), []);
    crate::testing::drop_database(&app).await;
}

/// A tag no process of any test has : made by chance.
fn a_tag() -> String {
    let mut tag = [0_u8; 5];
    getrandom::fill(&mut tag).expect("bytes by chance");
    watch::written(tag)
}

/// The registrations of the clients of the process of a tag, as that process keeps them in Redis : `events` clients
/// which wait for the event `orders` of an account, each with a condition of its own, and a tab of its admin panel.
async fn kept_by_the_process(app: &App, account: &Account, tag: &str, events: usize) -> Vec<Entry> {
    let mut entries = Vec::new();
    for client in 0..events {
        let guid = format!("66f0a1b2{tag}{client:06x}");
        let n = i32::try_from(client).expect("a small number");
        let mut on_event = on_orders(doc! { "getEventData": true, "condition": { "criteria": { "n": n } } });
        on_event.insert("eventId", ObjectId::new().to_hex());
        entries.push(entry_of(&account.text(), &guid, &on_event).expect("an entry"));
    }
    let tab = format!("66f0a1b2{tag}ffffff");
    entries.push(Entry::listed_under(&registry::tabs_prefix(&account.text()), &tab, "{}".to_owned()));
    assert!(registry::keep(app, &entries.iter().collect::<Vec<_>>(), 3600).await);
    let mut connection = app.events.connection().await.expect("Redis");
    let _: i64 = redis::cmd("SADD").arg(watch::PROCESSES).arg(tag).query_async(&mut connection).await.expect("added");
    entries
}

/// Whether Redis still keeps a registration : its key, or its place in the set of its condition.
async fn is_kept(app: &App, entry: &Entry) -> bool {
    let listed = match &entry.listed {
        Some((list, member)) => crate::kv::members(app, list).await.contains(member),
        None => false,
    };
    listed || kept(app, &entry.key).await.is_some()
}

#[tokio::test]
async fn what_a_process_which_was_killed_left_in_redis_is_taken_out() {
    let Some((app, _root)) = installation("ws_killed").await else { return };
    let shop = account(&app, "ADMIN", "shop").await;
    group(&app, &shop, "everything", true, &[]).await;
    custom_event(&app, &shop, "orders").await;
    let (_, token) = api_user(&app, &shop, "app", &["everything"]).await;
    let mut connection = app.events.connection().await.expect("Redis");
    let processes = async || crate::kv::members(&app, watch::PROCESSES).await;

    // A client of this process : the process says that it holds clients, and that it is alive.
    let mut here = Socket::connected(&app, &format!("x-am-authorization={token}")).await;
    here.registered(&app, on_orders(doc! { "getEventData": true, "condition": { "criteria": { "n": 1 } } })).await;
    let own = here.client().events.lock()[0].entry().expect("an entry");
    let own_tag = watch::written(app.ws_clients.tag());
    assert_eq!(here.client().guid().get(8..18), Some(own_tag.as_str()), "the id of a client names its process");
    assert!(own.key.contains(&own_tag));
    until("this process said that it holds clients", async || {
        processes().await.contains(&own_tag) && kept(&app, &watch::alive_key(&own_tag)).await.is_some()
    })
    .await;

    // A process which was killed : what it kept of its clients is still in Redis, it is still among the processes
    // which hold clients, and it says nothing any more. Another process is alive : it said so a moment ago.
    let (killed, alive) = (a_tag(), a_tag());
    // Until the calls are made the killed one still says it is alive : the other tests of this Redis look at the
    // processes too, and their look would take out what it left.
    assert!(crate::kv::set(&app, &watch::alive_key(&killed), "for now", 600).await);
    assert!(crate::kv::set(&app, &watch::alive_key(&alive), "another process", 600).await);
    let left = kept_by_the_process(&app, &shop, &killed, 3).await;
    let held = kept_by_the_process(&app, &shop, &alive, 2).await;
    // An API which is called still finds them all : the client of this process, and the ones nobody holds.
    let tell = async |n: i32| crate::ws::tell_now(&app, &shop.text(), &orders(), &doc! { "data": { "n": n } }).await;
    assert_eq!((tell(0).await, tell(1).await), (2, 3));

    // The next look of this process takes out what the killed one left, and nothing else.
    crate::kv::remove(&app, &[watch::alive_key(&killed).as_str()]).await;
    assert!(watch::look(&app, true).await);
    until("what the killed process left is taken out", async || {
        let mut any = false;
        for entry in &left {
            any |= is_kept(&app, entry).await;
        }
        !any && !processes().await.contains(&killed)
    })
    .await;
    for entry in held.iter().chain([&own]) {
        assert!(is_kept(&app, entry).await, "{} is of a process which is alive", entry.key);
        assert!(kept(&app, &entry.key).await.is_some());
    }
    assert!(processes().await.contains(&alive) && processes().await.contains(&own_tag));
    assert_eq!((tell(0).await, tell(1).await), (1, 2), "the clients of the killed process are found no more");
    assert_eq!(
        here.next().await.get_document("response").ok().and_then(|response| response.get_document("eventData").ok()),
        Some(&doc! { "n": 1 })
    );

    // The other process goes without a word too : once its word ran out, it is taken out the same.
    crate::kv::remove(&app, &[watch::alive_key(&alive).as_str()]).await;
    assert!(watch::look(&app, true).await);
    until("what the other process left is taken out", async || {
        let mut any = false;
        for entry in &held {
            any |= is_kept(&app, entry).await;
        }
        !any && !processes().await.contains(&alive)
    })
    .await;
    assert!(is_kept(&app, &own).await);

    // What is no tag is taken out of the set, and nothing is looked for with it.
    let _: i64 = redis::cmd("SADD").arg(watch::PROCESSES).arg("*").query_async(&mut connection).await.expect("added");
    assert!(watch::look(&app, true).await);
    until("what is no tag is taken out", async || !processes().await.contains(&"*".to_owned())).await;
    assert!(is_kept(&app, &own).await);

    // This process stops, and takes out what Redis keeps of its own clients : nobody has to look for it.
    close_all(&app).await;
    assert!(!is_kept(&app, &own).await);
    assert!(!processes().await.contains(&own_tag));
    assert_eq!(kept(&app, &watch::alive_key(&own_tag)).await, None);
    crate::testing::drop_database(&app).await;
}

#[tokio::test]
async fn a_process_which_was_taken_for_gone_writes_its_registrations_again() {
    let Some((app, _root)) = installation("ws_taken_for_gone").await else { return };
    let shop = account(&app, "ADMIN", "shop").await;
    group(&app, &shop, "everything", true, &[]).await;
    custom_event(&app, &shop, "orders").await;
    let (_, token) = api_user(&app, &shop, "app", &["everything"]).await;
    let mut socket = Socket::connected(&app, &format!("x-am-authorization={token}")).await;
    socket.registered(&app, on_orders(doc! { "getEventData": true })).await;
    let entry = socket.client().events.lock()[0].entry().expect("an entry");
    let own_tag = watch::written(app.ws_clients.tag());
    let mut connection = app.events.connection().await.expect("Redis");
    until("this process said that it holds clients", async || {
        crate::kv::members(&app, watch::PROCESSES).await.contains(&own_tag)
    })
    .await;

    // It did not reach Redis for a while : another process took it for gone, and took out what it kept. (Its own
    // look may say that it is alive in between : the other process then leaves it, and is asked again.)
    let other = a_tag();
    until("another process took out what it kept", async || {
        crate::kv::remove(&app, &[watch::alive_key(&own_tag).as_str()]).await;
        watch::sweep(&mut connection, &own_tag, &other).await == Some(1)
    })
    .await;
    assert!(!is_kept(&app, &entry).await);
    assert!(!crate::kv::members(&app, watch::PROCESSES).await.contains(&own_tag));
    assert_eq!(crate::ws::tell_now(&app, &shop.text(), &orders(), &doc! { "data": { "a": 1 } }).await, 0);

    // Its next look finds that out, and writes its registrations again : its clients are found again.
    assert!(watch::look(&app, true).await);
    until("its registrations are written again", async || is_kept(&app, &entry).await).await;
    assert_eq!(kept(&app, &entry.key).await.as_deref(), Some(entry.value.as_str()));
    assert!(crate::kv::members(&app, watch::PROCESSES).await.contains(&own_tag));
    until("its clients are told again", async || {
        crate::ws::tell_now(&app, &shop.text(), &orders(), &doc! { "data": { "a": 2 } }).await == 1
    })
    .await;

    // A process which is alive is not taken out : who tries finds its word, and leaves everything.
    assert_eq!(watch::sweep(&mut connection, &own_tag, &other).await, Some(0));
    assert!(is_kept(&app, &entry).await);
    assert!(crate::kv::members(&app, watch::PROCESSES).await.contains(&own_tag));
    // And one process does it at a time : while another one does, nothing is done here.
    let gone = a_tag();
    let left = kept_by_the_process(&app, &shop, &gone, 1).await;
    assert!(crate::kv::set(&app, &format!("AM:important:ws:swp:{gone}"), &other, 600).await);
    assert_eq!(watch::sweep(&mut connection, &gone, &own_tag).await, None);
    assert!(is_kept(&app, &left[0]).await);
    crate::kv::remove(&app, &[format!("AM:important:ws:swp:{gone}").as_str()]).await;
    assert_eq!(watch::sweep(&mut connection, &gone, &own_tag).await, Some(2));
    assert!(!is_kept(&app, &left[0]).await && !is_kept(&app, &left[1]).await);

    socket.leaves(&app).await;
    crate::testing::drop_database(&app).await;
}

#[tokio::test]
async fn the_key_of_a_local_client_goes_with_the_process_which_held_it() {
    let Some((app, _root)) = installation("ws_killed_local").await else { return };
    let shop = account(&app, "ADMIN", "shop").await;
    sync_token(&app, &shop, "the-sync-token").await;
    // A local client of the account, connected to this process : its key names its account and its client, and it
    // is listed among the local clients of the account.
    let mut local =
        Socket::connected(&app, "authTokenInfo=ws-local-client-sync&authorization=the-sync-token&user-path=shop").await;
    local.registered(&app, doc! { "eventType": "LOCAL_CLIENT_SYNC_EVENTS" }).await;
    let own = local.client().events.lock()[0].entry().expect("an entry");
    let prefix = registry::local_clients_prefix(&shop.text());
    assert_eq!(own.key, format!("{prefix}:{}", local.client().guid()));
    assert_eq!(own.listed, Some((registry::list_of(&prefix), local.client().guid())));
    assert_eq!(kept(&app, &own.key).await.as_deref(), Some(own.value.as_str()));
    assert_eq!(clients_in(&local.next().await).len(), 1, "it is told who syncs the account");

    // The local clients of the same account which two other processes hold : one which went without a word, one
    // which is alive.
    let (gone, alive) = (a_tag(), a_tag());
    let of = |tag: &str| registry::Entry::listed_under(&prefix, &format!("66f0a1b2{tag}000001"), "{}".to_owned());
    let (left, other) = (of(&gone), of(&alive));
    assert!(registry::keep(&app, &[&left, &other], 3600).await);
    assert_eq!(registry::local_clients_of(&app, &shop.text()).await.len(), 3);
    let mut connection = app.events.connection().await.expect("Redis");
    let _: i64 = redis::cmd("SADD").arg(watch::PROCESSES).arg(&gone).query_async(&mut connection).await.expect("added");
    assert!(watch::look(&app, true).await);
    until("the key the process which went held is removed", async || kept(&app, &left.key).await.is_none()).await;
    assert!(kept(&app, &own.key).await.is_some(), "the local client of this process keeps its key");
    assert!(kept(&app, &other.key).await.is_some(), "so does the one another process holds");
    assert_eq!(registry::local_clients_of(&app, &shop.text()).await.len(), 2);
    // The local client of the account is told who syncs it now.
    let told = local.next().await;
    assert_eq!((event_of(&told), clients_in(&told).len()), ("LC_LOCAL_CLIENTS", 2), "{told}");
    registry::forget(&app, &[&other]).await;
    local.leaves(&app).await;
    assert_eq!(kept(&app, &own.key).await, None);
    crate::testing::drop_database(&app).await;
}

#[tokio::test]
async fn the_clients_which_leave_at_the_same_moment_are_forgotten_together() {
    let Some((app, _root)) = installation("ws_leave_together").await else { return };
    let shop = account(&app, "ADMIN", "shop").await;
    group(&app, &shop, "everything", true, &[]).await;
    custom_event(&app, &shop, "orders").await;
    let (_, token) = api_user(&app, &shop, "app", &["everything"]).await;
    let mut sockets = Vec::new();
    for at in 0..300 {
        let mut socket = Socket::connected(&app, &format!("x-am-authorization={token}")).await;
        socket.registered(&app, on_orders(doc! { "condition": { "criteria": { "n": at } } })).await;
        sockets.push(socket);
    }
    let keys: Vec<String> =
        sockets.iter().filter_map(|socket| socket.client().events.lock()[0].entry().map(|entry| entry.key)).collect();
    assert_eq!(keys.len(), 300);
    assert_eq!((app.ws_clients.count(), app.ws_hub.channels()), (300, 300));

    // All of them go at once, as when a network goes : each is forgotten when its own `closed` returns, and
    // Redis was asked for all of them together.
    futures_util::future::join_all(sockets.iter().map(|socket| closed(&app, socket.client()))).await;
    assert_eq!((app.ws_clients.count(), app.ws_hub.channels()), (0, 0));
    for key in &keys {
        assert_eq!(kept(&app, key).await, None, "{key}");
    }
    for at in [0, 150, 299] {
        assert_eq!(crate::ws::tell_now(&app, &shop.text(), &orders(), &doc! { "data": { "n": at } }).await, 0);
    }
    until("nobody takes registrations out of Redis any more", async || {
        !app.ws_clients.leaving_now.load(Ordering::Acquire) && app.ws_clients.leaving.lock().is_empty()
    })
    .await;
    // A client which comes after them is kept, and forgotten in its turn.
    let mut late = Socket::connected(&app, &format!("x-am-authorization={token}")).await;
    late.registered(&app, on_orders(doc! { "condition": { "criteria": { "n": 1 } } })).await;
    assert_eq!(crate::ws::tell_now(&app, &shop.text(), &orders(), &doc! { "data": { "n": 1 } }).await, 1);
    late.leaves(&app).await;
    assert_eq!((app.ws_clients.count(), app.ws_hub.channels()), (0, 0));

    // The socket of a client which went does not wait for Redis : the client is gone from the process at once, and
    // from Redis right behind it. (A socket which waited stayed open, with what it holds of the memory of the
    // network, for as long as Redis took.)
    let mut hurried = Socket::connected(&app, &format!("x-am-authorization={token}")).await;
    hurried.registered(&app, on_orders(doc! { "condition": { "criteria": { "n": 2 } } })).await;
    let key = hurried.client().events.lock()[0].entry().map(|entry| entry.key).expect("a key");
    assert!(kept(&app, &key).await.is_some());
    left(&app, hurried.client());
    assert_eq!(app.ws_clients.count(), 0, "the process forgot it at once");
    assert_eq!(hurried.client().registrations(), 0);
    until("Redis forgot the client whose socket went", async || {
        kept(&app, &key).await.is_none() && app.ws_hub.channels() == 0
    })
    .await;
    assert_eq!(crate::ws::tell_now(&app, &shop.text(), &orders(), &doc! { "data": { "n": 2 } }).await, 0);
    // A socket which ends twice is one client which went.
    left(&app, hurried.client());
    crate::testing::drop_database(&app).await;
}

// ───────────────────────────────── when what a client proved changes ─────────────────────────────────

#[tokio::test]
async fn a_client_is_closed_when_its_token_would_not_let_it_in_any_more() {
    let Some((app, _root)) = installation("ws_check_again").await else { return };
    let shop = account(&app, "ADMIN", "shop").await;
    let other = account(&app, "ADMIN", "other").await;
    for owner in [&shop, &other] {
        group(&app, owner, "everything", true, &[]).await;
        custom_event(&app, owner, "orders").await;
    }
    let api_query = |token: &str| format!("x-am-authorization={token}");
    let closed_with = |socket: &mut Socket, why: &str| {
        let told = socket.told();
        assert_eq!(told.len(), 2, "{told:?}");
        assert_eq!(
            told[0],
            Frame::Text(keys::js_json(&Bson::Document(
                doc! { "type": "TOKEN_VALIDATION", "errors": [{ "message": why }] }
            )))
        );
        assert_eq!(told[1], Frame::Close);
        assert!(!socket.client().is_open());
        assert_eq!(socket.client().registrations(), 0);
    };
    let api_user_gone = "The API user of this connection is not active any more, or its password changed.";

    // Nothing changed : nobody is closed, whatever is looked at again.
    let (stays_row, stays_token) = api_user(&app, &shop, "stays", &["everything"]).await;
    let mut stays = Socket::connected(&app, &api_query(&stays_token)).await;
    let stays_event = stays.registered(&app, on_orders(doc! {})).await;
    let (theirs_row, theirs_token) = api_user(&app, &other, "theirs", &["everything"]).await;
    let mut theirs = Socket::connected(&app, &api_query(&theirs_token)).await;
    theirs.registered(&app, on_orders(doc! {})).await;
    check_again(&app).await;
    assert_eq!((stays.told(), theirs.told()), (vec![], vec![]));
    assert_eq!(app.ws_clients.count(), 2);

    // An API user which is deactivated : its client is told and closed, and what it registered is forgotten.
    let (row, token) = api_user(&app, &shop, "deactivated", &["everything"]).await;
    let mut socket = Socket::connected(&app, &api_query(&token)).await;
    socket.registered(&app, on_orders(doc! {})).await;
    let key = socket.client().events.lock()[0].entry().expect("an entry").key;
    assert!(kept(&app, &key).await.is_some());
    generic::documents(&app, Model::ApiUsers)
        .await
        .update_one(doc! { "_id": row.get_object_id("_id").expect("an id") }, doc! { "$set": { "active": false } })
        .await
        .expect("changed");
    app.meta.cache().invalidate(collection::API_USERS);
    check_again(&app).await;
    closed_with(&mut socket, api_user_gone);
    assert_eq!(kept(&app, &key).await, None);
    assert_eq!(app.ws_clients.count(), 2, "the others stay");
    // Looking again at a client which was closed finds nobody.
    check_again(&app).await;
    assert_eq!(socket.told(), []);

    // A password which changed, an API user which was removed.
    let (row, token) = api_user(&app, &shop, "new-password", &["everything"]).await;
    let mut socket = Socket::connected(&app, &api_query(&token)).await;
    change(
        &app,
        Model::ApiUsers,
        doc! { "_id": row.get_object_id("_id").expect("an id") },
        doc! { "apiUserPasswordChangedAt": bson::DateTime::now() },
    )
    .await;
    check_again(&app).await;
    closed_with(&mut socket, api_user_gone);
    let (row, token) = api_user(&app, &shop, "removed", &["everything"]).await;
    let mut socket = Socket::connected(&app, &api_query(&token)).await;
    generic::documents(&app, Model::ApiUsers)
        .await
        .delete_one(doc! { "_id": row.get_object_id("_id").expect("an id") })
        .await
        .expect("removed");
    app.meta.cache().invalidate(collection::API_USERS);
    check_again(&app).await;
    closed_with(&mut socket, api_user_gone);

    // The local client of an account whose sync token is made anew.
    sync_token(&app, &shop, "the-sync-token").await;
    let mut local =
        Socket::connected(&app, "authTokenInfo=ws-local-client-sync&authorization=the-sync-token&user-path=shop").await;
    local.registered(&app, doc! { "eventType": "LOCAL_CLIENT_SYNC_EVENTS" }).await;
    assert_eq!(event_of(&local.next().await), "LC_LOCAL_CLIENTS", "it is told who syncs the account");
    check_again(&app).await;
    assert_eq!(local.told(), []);
    let anew =
        am_crypto::fixed_iv::encrypt("a new sync token", &app.settings.am.pass_db_encrypt_decrypt).expect("encrypted");
    change(&app, Model::LocalClientSyncTokens, doc! { "user": shop.id }, doc! { "syncToken": anew }).await;
    check_again(&app).await;
    closed_with(&mut local, "The sync token of this connection is not the one of the account any more.");
    let local_key = format!("{}:{}", registry::local_clients_prefix(&shop.text()), local.client().guid());
    assert_eq!(kept(&app, &local_key).await, None);

    // A tab of the panel whose person changed its password, or left.
    let person_gone = "The person of this connection is not of the account any more, or its password changed.";
    let mut tab = Socket::connected(
        &app,
        &format!(
            "authTokenInfo=ws-browser-client-sync&authorization={}&user-path=other",
            person_token(&app, &other, &[]).await
        ),
    )
    .await;
    tab.registered(&app, doc! { "eventType": "BROWSER_CLIENT_SYNC_EVENTS" }).await;
    assert_eq!(event_of(&tab.next().await), "BROWSER_LOCAL_CLIENTS", "it is told who syncs the account");
    check_again(&app).await;
    assert_eq!(tab.told(), []);
    let new_password =
        am_crypto::fixed_iv::encrypt("another password", &app.settings.am.pass_db_encrypt_decrypt).expect("encrypted");
    change(&app, Model::Users, doc! { "_id": other.id }, doc! { "password": new_password }).await;
    check_again(&app).await;
    closed_with(&mut tab, person_gone);
    assert!(registry::tabs_of(&app, &other.text()).await.is_empty());
    assert_eq!(
        (stays.told(), theirs.told()),
        (vec![], vec![]),
        "a password of the panel is not the one of an API user"
    );

    // An account which is deactivated : every client of it.
    change(&app, Model::Users, doc! { "_id": other.id }, doc! { "active": false }).await;
    check_again(&app).await;
    closed_with(&mut theirs, "The account of this connection is not active any more.");
    let _ = theirs_row;

    // Many clients at once : each of them is looked at, and the others of the process get their turn meanwhile.
    let (many_row, many_token) = api_user(&app, &shop, "many", &["everything"]).await;
    let mut many = Vec::new();
    for _ in 0..300 {
        many.push(Socket::connected(&app, &api_query(&many_token)).await);
    }
    check_again(&app).await;
    assert_eq!(app.ws_clients.count(), 301, "nothing changed for them");
    change(
        &app,
        Model::ApiUsers,
        doc! { "_id": many_row.get_object_id("_id").expect("an id") },
        doc! { "active": false },
    )
    .await;
    check_again(&app).await;
    assert_eq!(app.ws_clients.count(), 1);
    for socket in &mut many {
        closed_with(socket, api_user_gone);
    }
    drop(many);

    // The same, without anybody asking : a save of an API user looks at the clients again by itself.
    assert!(stays.client().is_open());
    change(
        &app,
        Model::ApiUsers,
        doc! { "_id": stays_row.get_object_id("_id").expect("an id") },
        doc! { "active": false },
    )
    .await;
    until("the client of the API user is closed", async || !stays.client().is_open()).await;
    closed_with(&mut stays, api_user_gone);
    let _ = stays_event;
    // What it registered is forgotten behind its close.
    until("its registration is forgotten", async || app.ws_hub.channels() == 0).await;
    assert_eq!(app.ws_clients.count(), 0);
    crate::testing::drop_database(&app).await;
}

#[tokio::test]
async fn the_registrations_the_groups_do_not_open_any_more_are_taken_back() {
    let Some((app, _root)) = installation("ws_groups_change").await else { return };
    let shop = account(&app, "ADMIN", "shop").await;
    group(&app, &shop, "both", false, &["WebSocket Events:orders", "WebSocket Events:payments"]).await;
    custom_event(&app, &shop, "orders").await;
    custom_event(&app, &shop, "payments").await;
    custom_event(&app, &shop, "refunds").await;
    let (row, token) = api_user(&app, &shop, "app", &["both"]).await;
    let mut socket = Socket::connected(&app, &format!("x-am-authorization={token}")).await;
    let on = |name: &str| doc! { "eventType": "CUSTOM_WS_EVENTS", "apiName": name, "getEventData": true };
    let event = |name: &str| Event { api_name: name.to_owned(), ..orders() };
    let orders_id = socket.registered(&app, on("orders")).await;
    let payments_id = socket.registered(&app, on("payments")).await;
    assert_eq!(socket.refused(&app, on("refunds")).await.0, Some(400));
    let key_of = |socket: &Socket, id: &str| {
        socket
            .client()
            .events
            .lock()
            .iter()
            .find(|event| event.event_id.to_hex() == id)
            .and_then(|event| event.entry().map(|entry| entry.key))
            .expect("a key")
    };
    let (orders_key, payments_key) = (key_of(&socket, &orders_id), key_of(&socket, &payments_id));

    // The group loses an event : the registration for it is taken back, the client is told, and the other stays.
    change(
        &app,
        Model::Groups,
        doc! { "user": shop.id, "name": "both" },
        doc! { "queryParams": { "webSocketEventNames": ["WebSocket Events:orders", "WebSocket Events:refunds"] } },
    )
    .await;
    check_again(&app).await;
    assert_eq!(socket.next().await, doc! { "type": "UNREGISTER", "response": { "eventId": payments_id.as_str() } });
    assert!(socket.client().is_open());
    assert_eq!(socket.client().registrations(), 1);
    assert_eq!(kept(&app, &payments_key).await, None);
    assert!(kept(&app, &orders_key).await.is_some());
    assert_eq!(crate::ws::tell_now(&app, &shop.text(), &event("payments"), &doc! { "data": { "a": 1 } }).await, 0);
    assert_eq!(crate::ws::tell_now(&app, &shop.text(), &event("orders"), &doc! { "data": { "a": 1 } }).await, 1);
    assert_eq!(socket.next().await.get_str("type").ok(), Some("NOTIFICATION"));
    // What the group opens now is open to the client which is connected, without it connecting again.
    socket.registered(&app, on("refunds")).await;
    assert_eq!(socket.refused(&app, on("payments")).await.0, Some(400));

    // The API user leaves the group : nothing is open to it any more, and it stays connected.
    change(
        &app,
        Model::ApiUsers,
        doc! { "_id": row.get_object_id("_id").expect("an id") },
        doc! { "groupNames": Bson::Array(Vec::new()) },
    )
    .await;
    check_again(&app).await;
    let mut taken = vec![socket.next().await, socket.next().await];
    taken.sort_by_key(|message| {
        message.get_document("response").ok().and_then(|response| response.get_str("eventId").ok()).map(str::to_owned)
    });
    assert!(taken.iter().all(|message| message.get_str("type").ok() == Some("UNREGISTER")), "{taken:?}");
    assert!(socket.client().is_open());
    assert_eq!(socket.client().registrations(), 0);
    assert_eq!(kept(&app, &orders_key).await, None);
    assert_eq!(app.ws_hub.channels(), 0);
    assert_eq!(socket.refused(&app, on("orders")).await.0, Some(400));
    // A group which opens every event again.
    group(&app, &shop, "everything", true, &[]).await;
    change(
        &app,
        Model::ApiUsers,
        doc! { "_id": row.get_object_id("_id").expect("an id") },
        doc! { "groupNames": ["everything"] },
    )
    .await;
    until("the groups of the client are read again", async || {
        may_register(socket.client(), "WebSocket Events:payments")
    })
    .await;
    socket.registered(&app, on("payments")).await;
    socket.leaves(&app).await;
    crate::testing::drop_database(&app).await;
}

/// A tab of the panel as a sign in of today makes it : its token says a stamp of the password and names a session.
#[tokio::test]
async fn a_tab_stays_while_its_session_stands_and_is_closed_when_the_session_ends() {
    use crate::sites::users::sessions;
    let Some((app, _root)) = installation("ws_sessions").await else { return };
    let shop = account(&app, "ADMIN", "shop").await;
    let other = account(&app, "ADMIN", "other").await;
    let kept = app.find_one(collection::USERS, doc! { "_id": shop.id }).await.expect("read").expect("the person");
    let asked = crate::request::ApiRequest { remote_ip: "8.8.8.8".to_owned(), ..crate::request::ApiRequest::default() };
    let session = sessions::start(&app, &kept, &asked, sessions::PASSWORD, false, 3600.0).await.expect("a session");
    let stamp = crate::sites::password_stamp(&app, kept.get_str("password").ok()).expect("a stamp");
    let token =
        person_token(&app, &shop, &[("password", Value::String(stamp)), ("sid", Value::String(session.clone()))]).await;
    let tab_query = format!("authTokenInfo=ws-browser-client-sync&authorization={token}&user-path=shop");
    let mut tab = Socket::connected(&app, &tab_query).await;
    tab.registered(&app, doc! { "eventType": "BROWSER_CLIENT_SYNC_EVENTS" }).await;
    assert_eq!(event_of(&tab.next().await), "BROWSER_LOCAL_CLIENTS");

    // A save of a person of the installation, this one or another, leaves it : its token says the stamp of the password
    // it has. The stamp was read as an encrypted password, and every tab was closed at every save of a person.
    change(&app, Model::Users, doc! { "_id": other.id }, doc! { "name": "Other" }).await;
    change(&app, Model::Users, doc! { "_id": shop.id }, doc! { "name": "Shop" }).await;
    check_again(&app).await;
    assert_eq!(tab.told(), []);
    assert!(tab.client().is_open());

    // Another session of the person ends : this one stays.
    let elsewhere = sessions::start(&app, &kept, &asked, sessions::PASSWORD, false, 3600.0).await.expect("a session");
    assert!(sessions::end_all_of(&app, other.id, None, sessions::reason::ENDED, None).await.is_ok());
    let ended = sessions::end_all_of(&app, shop.id, Some(&session), sessions::reason::ENDED, None).await;
    assert_eq!(ended.expect("ended"), 1, "{elsewhere} ended");
    check_again(&app).await;
    assert_eq!(tab.told(), []);

    // Its own session ends : it is told why, as its requests are, and closed. A tab of it is refused from then on.
    sessions::end_all_of(&app, shop.id, None, sessions::reason::ENDED, None).await.expect("ended");
    check_again(&app).await;
    let told = tab.told();
    assert_eq!(
        told,
        [
            Frame::Text(keys::js_json(&Bson::Document(
                doc! { "type": "TOKEN_VALIDATION", "errors": [{ "message": sessions::ENDED }] }
            ))),
            Frame::Close
        ]
    );
    assert!(!tab.client().is_open());
    assert_eq!(refusal(Socket::open(&app, &tab_query).await), [(None, sessions::ENDED.to_owned())]);
    assert_eq!(app.ws_clients.count(), 0);
    crate::testing::drop_database(&app).await;
}

// ───────────────────────────────── when the secret of the tokens changes ─────────────────────────────────

#[tokio::test]
async fn a_client_is_closed_when_the_secret_its_token_is_signed_with_changes() {
    let Some((app, _root)) = installation("ws_secret_changes").await else { return };
    let root = person(&app, "ROOT", "root@example.com", "the root password").await;
    let shop = account(&app, "ADMIN", "shop").await;
    group(&app, &shop, "everything", true, &[]).await;
    custom_event(&app, &shop, "orders").await;
    sync_token(&app, &shop, "the-sync-token").await;
    let api_query = |token: &str| format!("x-am-authorization={token}");
    // The root user saves settings of the installation on their page of the panel, inside its encrypted channel.
    let saves = async |settings: Document| {
        let request = crate::request::ApiRequest {
            method: "PUT".to_owned(),
            body: Bson::Document(settings),
            secure: true,
            ..crate::request::ApiRequest::default()
        };
        crate::sites::settings::handle(&app, &request, crate::sites::settings::Name::Set, Some(&root))
            .await
            .expect("saved");
    };
    let secret_now = async || access::jwt_secret(&app).await.expect("read").expect("a secret");
    let signed_before = |token: &str| {
        let message =
            format!("The secret the token of '{token}' is signed with changed : connect again with a new token.");
        [
            Frame::Text(keys::js_json(&Bson::Document(
                doc! { "type": "TOKEN_VALIDATION", "errors": [{ "code": 401, "message": message }] },
            ))),
            Frame::Close,
        ]
    };
    let refused = [(None, "Please provide valid 'x-am-authorization' token value.".to_owned())];

    // Two API users, the local client and a tab of the panel of an account.
    let first = secret_now().await;
    let (row, token) = api_user(&app, &shop, "app", &["everything"]).await;
    let mut socket = Socket::connected(&app, &api_query(&token)).await;
    socket.registered(&app, on_orders(doc! {})).await;
    let key = socket.client().events.lock()[0].entry().expect("an entry").key;
    assert!(kept(&app, &key).await.is_some());
    let (_, other_token) = api_user(&app, &shop, "other", &["everything"]).await;
    let mut other = Socket::connected(&app, &api_query(&other_token)).await;
    other.registered(&app, on_orders(doc! {})).await;
    let mut local =
        Socket::connected(&app, "authTokenInfo=ws-local-client-sync&authorization=the-sync-token&user-path=shop").await;
    local.registered(&app, doc! { "eventType": "LOCAL_CLIENT_SYNC_EVENTS" }).await;
    assert_eq!(event_of(&local.next().await), "LC_LOCAL_CLIENTS", "it is told who syncs the account");
    let mut tab = Socket::connected(
        &app,
        &format!(
            "authTokenInfo=ws-browser-client-sync&authorization={}&user-path=shop",
            person_token(&app, &shop, &[]).await
        ),
    )
    .await;
    tab.registered(&app, doc! { "eventType": "BROWSER_CLIENT_SYNC_EVENTS" }).await;
    assert_eq!(event_of(&tab.next().await), "BROWSER_LOCAL_CLIENTS", "it is told who syncs the account");
    assert_eq!(app.ws_clients.count(), 4);

    // Settings which are saved with the secret as it is, or with the same secret again : nobody is closed.
    saves(doc! { "jwtTokenExpiresInSeconds": 7200 }).await;
    check_again(&app).await;
    saves(doc! { "passJWTOfAPIUsers": first.as_str() }).await;
    assert_eq!(secret_now().await, first);
    check_again(&app).await;
    assert_eq!((socket.told(), other.told(), local.told(), tab.told()), (vec![], vec![], vec![], vec![]));
    assert_eq!(app.ws_clients.count(), 4);

    // The root user changes the secret : the clients of the API users are told that it changed and closed, and
    // what they registered is forgotten.
    saves(doc! { "passJWTOfAPIUsers": "another secret of the root user" }).await;
    assert_eq!(secret_now().await, "another secret of the root user");
    check_again(&app).await;
    for closed in [&mut socket, &mut other] {
        assert_eq!(closed.told(), signed_before("x-am-authorization"));
        assert!(!closed.client().is_open());
        assert_eq!(closed.client().registrations(), 0);
    }
    assert_eq!(kept(&app, &key).await, None);
    assert_eq!(crate::ws::tell_now(&app, &shop.text(), &orders(), &doc! { "data": { "a": 1 } }).await, 0);
    // The sync token of the local client and the token of the person of the tab are not signed with it : they stay.
    assert!(local.client().is_open() && tab.client().is_open());
    assert_eq!((local.client().registrations(), tab.client().registrations()), (1, 1));
    assert_eq!((local.told(), tab.told()), (vec![], vec![]));
    assert_eq!(app.ws_clients.count(), 2);
    // Looking again at clients which were closed finds nobody.
    check_again(&app).await;
    assert_eq!((socket.told(), other.told()), (vec![], vec![]));

    // A token of the secret before lets nobody in any more ; one of the secret of now does, and its client
    // registers again.
    assert_eq!(refusal(Socket::open(&app, &api_query(&token)).await), refused);
    let anew = token_of(&app, &row, &[]).await;
    let mut back = Socket::connected(&app, &api_query(&anew)).await;
    back.registered(&app, on_orders(doc! {})).await;
    assert_eq!(crate::ws::tell_now(&app, &shop.text(), &orders(), &doc! { "data": { "a": 2 } }).await, 1);
    assert_eq!(back.next().await.get_str("type").ok(), Some("NOTIFICATION"));
    // It stays when the settings are saved again, and when the clients are looked at for something else.
    saves(doc! { "jwtTokenExpiresInSeconds": 3600 }).await;
    check_again(&app).await;
    change(
        &app,
        Model::Groups,
        doc! { "user": shop.id, "name": "everything" },
        doc! { "description": "opens everything" },
    )
    .await;
    check_again(&app).await;
    assert_eq!(back.told(), []);
    assert_eq!(app.ws_clients.count(), 3);

    // The same, without anybody asking : a save of the settings looks at the clients again by itself. The secret
    // is the first one again, and so are the tokens it lets in.
    saves(doc! { "passJWTOfAPIUsers": first.as_str() }).await;
    until("the client of the API user is closed", async || !back.client().is_open()).await;
    assert_eq!(back.told(), signed_before("x-am-authorization"));
    assert_eq!(refusal(Socket::open(&app, &api_query(&anew)).await), refused);
    let mut first_again = Socket::connected(&app, &api_query(&token)).await;
    first_again.registered(&app, on_orders(doc! {})).await;
    check_again(&app).await;
    assert_eq!(first_again.told(), []);

    first_again.leaves(&app).await;
    local.leaves(&app).await;
    tab.leaves(&app).await;
    until("every registration is forgotten", async || app.ws_hub.channels() == 0).await;
    assert_eq!(app.ws_clients.count(), 0);
    crate::testing::drop_database(&app).await;
}

// ───────────────────────────────── when a token runs out ─────────────────────────────────

#[tokio::test]
async fn a_client_is_closed_when_its_token_runs_out() {
    let Some((app, _root)) = installation("ws_token_runs_out").await else { return };
    let shop = account(&app, "ADMIN", "shop").await;
    group(&app, &shop, "everything", true, &[]).await;
    custom_event(&app, &shop, "orders").await;
    sync_token(&app, &shop, "the-sync-token").await;
    let (row, lasting) = api_user(&app, &shop, "app", &["everything"]).await;
    let api_query = |token: &str| format!("x-am-authorization={token}");
    let tab_query = |token: &str| format!("authTokenInfo=ws-browser-client-sync&authorization={token}&user-path=shop");
    // When a token says it runs out (`exp`), in milliseconds.
    let end_of = |token: &str| {
        am_crypto::jwt::payload_of(token)
            .and_then(|payload| payload["exp"].as_i64())
            .expect("a token which says its end")
            * 1000
    };
    let ran_out = |token: &str| {
        let message = format!("The token of '{token}' expired : connect again with a new token.");
        [
            Frame::Text(keys::js_json(&Bson::Document(
                doc! { "type": "TOKEN_VALIDATION", "errors": [{ "code": 401, "message": message }] },
            ))),
            Frame::Close,
        ]
    };

    // A client is connected until its token runs out : an API user and a tab of the panel by the `exp` of theirs.
    let mut stays = Socket::connected(&app, &api_query(&lasting)).await;
    assert_eq!(stays.client().validated.ends, Some(End { at: end_of(&lasting), token: "x-am-authorization" }));
    stays.registered(&app, on_orders(doc! {})).await;
    let person_lasting = person_token(&app, &shop, &[]).await;
    let mut tab_stays = Socket::connected(&app, &tab_query(&person_lasting)).await;
    assert_eq!(tab_stays.client().validated.ends, Some(End { at: end_of(&person_lasting), token: "authorization" }));
    tab_stays.registered(&app, doc! { "eventType": "BROWSER_CLIENT_SYNC_EVENTS" }).await;
    assert_eq!(clients_in(&tab_stays.next().await).len(), 0, "it is told who syncs the account : nobody");
    // The sync token of a local client has no end, and neither has a token which says none.
    let mut local =
        Socket::connected(&app, "authTokenInfo=ws-local-client-sync&authorization=the-sync-token&user-path=shop").await;
    assert_eq!(local.client().validated.ends, None);
    local.registered(&app, doc! { "eventType": "LOCAL_CLIENT_SYNC_EVENTS" }).await;
    assert_eq!(event_of(&local.next().await), "LC_LOCAL_CLIENTS");
    assert_eq!(clients_in(&tab_stays.next().await).len(), 1, "the tab is told that a local client came");
    let endless = {
        let secret = access::jwt_secret(&app).await.expect("read").expect("a secret");
        let mut claims = Map::new();
        for name in ["username", "apiUserPasswordChangedAt", "user", "guid"] {
            claims.insert(
                name.to_owned(),
                serde_json::from_str(&am_value::json::to_string(row.get(name).expect("a field of the API user")))
                    .expect("JSON"),
            );
        }
        let options = am_crypto::jwt::SignOptions { expires_in: None, ..crate::sites::users::sign_options(&app, 0.0) };
        am_crypto::jwt::sign(&claims, secret.as_bytes(), &options, bson::DateTime::now().timestamp_millis() / 1000)
            .expect("signed")
    };
    assert_eq!(am_crypto::jwt::payload_of(&endless).and_then(|payload| payload.get("exp").cloned()), None);
    let mut without_end = Socket::connected(&app, &api_query(&endless)).await;
    assert_eq!(without_end.client().validated.ends, None);
    without_end.registered(&app, on_orders(doc! {})).await;
    assert_eq!((app.ws_clients.count(), app.ws_clients.ending()), (4, 2));

    // Two clients whose tokens run out in a few seconds.
    let short = token_lasting(&app, &row, &[], 4.0).await;
    let mut socket = Socket::connected(&app, &api_query(&short)).await;
    assert_eq!(socket.client().validated.ends, Some(End { at: end_of(&short), token: "x-am-authorization" }));
    socket.registered(&app, on_orders(doc! {})).await;
    let key = socket.client().events.lock()[0].entry().expect("an entry").key;
    assert!(kept(&app, &key).await.is_some());
    let person_short = person_token_lasting(&app, &shop, &[], 4.0).await;
    let mut tab = Socket::connected(&app, &tab_query(&person_short)).await;
    tab.registered(&app, doc! { "eventType": "BROWSER_CLIENT_SYNC_EVENTS" }).await;
    assert_eq!(event_of(&tab.next().await), "BROWSER_LOCAL_CLIENTS");
    assert_eq!((app.ws_clients.count(), app.ws_clients.ending()), (6, 4));
    assert_eq!(registry::tabs_of(&app, &shop.text()).await.len(), 2);
    assert_eq!(crate::ws::tell_now(&app, &shop.text(), &orders(), &doc! { "data": { "a": 1 } }).await, 3);
    for told in [&mut stays, &mut without_end, &mut socket] {
        assert_eq!(told.next().await.get_str("type").ok(), Some("NOTIFICATION"));
    }

    // Nobody asks : each is closed when its own token ran out, not before, told which token it was, and what it
    // registered is forgotten.
    until("the client of the API user is closed", async || !socket.client().is_open()).await;
    assert!(crate::instance::now_millis() >= end_of(&short), "closed before its token ran out");
    until("the tab is closed", async || !tab.client().is_open()).await;
    assert!(crate::instance::now_millis() >= end_of(&person_short), "closed before its token ran out");
    assert_eq!(socket.told(), ran_out("x-am-authorization"));
    assert_eq!(tab.told(), ran_out("authorization"));
    assert_eq!((socket.client().registrations(), tab.client().registrations()), (0, 0));
    until("the registration of the API user is forgotten", async || kept(&app, &key).await.is_none()).await;
    until("the tab is forgotten", async || registry::tabs_of(&app, &shop.text()).await.len() == 1).await;
    assert_eq!((app.ws_clients.count(), app.ws_clients.ending()), (4, 2));

    // The clients whose tokens last, or have no end, stay and are told.
    for staying in [&stays, &tab_stays, &local, &without_end] {
        assert!(staying.client().is_open());
    }
    assert_eq!((tab_stays.told(), local.told()), (vec![], vec![]));
    assert_eq!(crate::ws::tell_now(&app, &shop.text(), &orders(), &doc! { "data": { "a": 2 } }).await, 2);
    for told in [&mut stays, &mut without_end] {
        assert_eq!(told.next().await.get_str("type").ok(), Some("NOTIFICATION"));
    }

    // The token which ran out lets nobody in any more ; a new one does, and the client registers again.
    assert_eq!(
        refusal(Socket::open(&app, &api_query(&short)).await),
        [(None, "Please provide valid 'x-am-authorization' token value.".to_owned())]
    );
    assert_eq!(
        refusal(Socket::open(&app, &tab_query(&person_short)).await),
        [(None, "Please provide valid 'authorization' header. Provided token might be expired.".to_owned())]
    );
    let anew = token_of(&app, &row, &[]).await;
    let mut back = Socket::connected(&app, &api_query(&anew)).await;
    assert_eq!(back.client().registrations(), 0);
    back.registered(&app, on_orders(doc! {})).await;
    assert_eq!(crate::ws::tell_now(&app, &shop.text(), &orders(), &doc! { "data": { "a": 3 } }).await, 3);

    // A client which leaves, or is closed for something else, is not waited for any more.
    back.leaves(&app).await;
    stays.leaves(&app).await;
    assert_eq!((app.ws_clients.count(), app.ws_clients.ending()), (3, 1));
    change(&app, Model::Users, doc! { "_id": shop.id }, doc! { "active": false }).await;
    check_again(&app).await;
    assert_eq!((app.ws_clients.count(), app.ws_clients.ending()), (0, 0));
    assert_eq!(run_out(&app).await, None);
    crate::testing::drop_database(&app).await;
}
