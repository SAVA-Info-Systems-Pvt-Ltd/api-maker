//! The channels without a database : bindings, filters, presence, the delivery of the hub, and whole sockets talking
//! as supabase-js does (joins, broadcasts in both serializers, presence, leaves). What needs PostgreSQL (private
//! channels, `postgres_changes`, the broadcasts of the database) is checked by the conformance suite of the sample.

use super::super::{Asked, Reply};
use super::*;

/// A project whose database is not there : the feed fails at once, the channels go on.
fn context() -> (tempfile::TempDir, Arc<Context>) {
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(
        own.join("config.toml"),
        "[project]\nname = \"channels\"\n\n[db]\nurl = \"postgresql://postgres:postgres@127.0.0.1:1/postgres\"\n",
    )
    .unwrap();
    let context = Context::of_folder(&own, &|_| None).unwrap();
    (folder, Arc::new(context))
}

/// A socket of the serializer `vsn`, with the anon key of the project.
fn socket(context: &Arc<Context>, vsn: &str) -> (Socket, mpsc::Receiver<Out>) {
    let query = format!("apikey={}&vsn={vsn}", context.keys.anon_key);
    Socket::open(context, &query, &[("host".to_owned(), "127.0.0.1".to_owned())], chrono::Utc::now().timestamp())
        .unwrap()
}

/// What a socket was sent so far.
fn sent(outbox: &mut mpsc::Receiver<Out>) -> Vec<Out> {
    let mut found = Vec::new();
    while let Ok(out) = outbox.try_recv() {
        found.push(out);
    }
    found
}

fn texts(outbox: &mut mpsc::Receiver<Out>) -> Vec<String> {
    sent(outbox)
        .into_iter()
        .map(|out| match out {
            Out::Text(text) => text,
            Out::Binary(bytes) => format!("binary:{}", hex::encode(bytes)),
        })
        .collect()
}

fn join(topic: &str, config: &str) -> String {
    format!(r#"["1","1","{topic}","phx_join",{{"config":{config}}}]"#)
}

/// A client joined to a topic, as the tests of the hub alone make it.
fn member(socket: u64, out: mpsc::Sender<Out>, vsn: Vsn, private: bool) -> Member {
    Member { socket, out, vsn, private, hears: true, presence: false, replayed: Arc::default() }
}

const PLAIN: &str = r#"{"broadcast":{"ack":false,"self":false},"presence":{"key":"","enabled":false},"postgres_changes":[],"private":false}"#;

#[test]
fn presence_is_kept_and_told_as_realtime_does() {
    let hub = Hub::default();
    let (joins, leaves) = hub.track(
        "realtime:p",
        false,
        1,
        "alice",
        json!({ "user": "alice", "status": "online" }).as_object().unwrap().clone(),
    );
    assert_eq!(leaves, json!({}));
    let meta = &joins["alice"]["metas"][0];
    // What was tracked and phx_ref, in the order of their names.
    let names: Vec<&String> = meta.as_object().unwrap().keys().collect();
    assert_eq!(names, ["phx_ref", "status", "user"]);
    assert_eq!(meta["phx_ref"].as_str().unwrap().len(), 16);
    // Tracking again changes the meta : the old one leaves, the new one names it.
    let (joins_again, leaves_again) = hub.track(
        "realtime:p",
        false,
        1,
        "alice",
        json!({ "user": "alice", "status": "away" }).as_object().unwrap().clone(),
    );
    assert_eq!(joins_again["alice"]["metas"][0]["phx_ref_prev"], meta["phx_ref"]);
    assert_eq!(leaves_again["alice"]["metas"][0]["phx_ref"], meta["phx_ref"]);
    hub.track("realtime:p", false, 2, "bob", Map::new());
    let state: Value = serde_json::from_str(&hub.presence_state("realtime:p", false)).unwrap();
    assert_eq!(state.as_object().unwrap().keys().collect::<Vec<_>>(), ["alice", "bob"]);
    assert_eq!(state["alice"]["metas"].as_array().unwrap().len(), 1);
    // The private channel of the same name has its own presence.
    assert_eq!(hub.presence_state("realtime:p", true), "{}");
    let gone = hub.untrack("realtime:p", false, 1).unwrap();
    assert_eq!(gone["alice"]["metas"][0]["status"], "away");
    assert!(hub.untrack("realtime:p", false, 1).is_none());
    hub.untrack("realtime:p", false, 2);
    assert!(hub.presence.lock().is_empty());
}

#[test]
fn changes_go_to_the_channels_of_their_subscriptions() {
    let hub = Hub::default();
    let (one, mut one_box) = mpsc::channel(8);
    let (two, mut two_box) = mpsc::channel(8);
    let (first, mut first_box) = mpsc::channel(8);
    hub.add("realtime:a", member(1, one, Vsn::V2, false));
    hub.add("realtime:b", member(2, two, Vsn::V1, false));
    hub.add("realtime:public:t", member(3, first, Vsn::V1, false));
    for (id, socket, topic, binding, is_an_event) in [
        ("s1", 1, "realtime:a", 11, false),
        ("s2", 1, "realtime:a", 12, false),
        ("s3", 2, "realtime:b", 21, false),
        ("s4", 3, "realtime:public:t", 31, true),
    ] {
        hub.routes.lock().insert(id.to_owned(), Route { socket, topic: topic.to_owned(), binding, is_an_event });
    }
    hub.deliver_change(&["s1".to_owned(), "s2".to_owned(), "s3".to_owned(), "unknown".to_owned()], r#"{"table":"t"}"#);
    // One message a channel, with every binding which sees the change.
    assert_eq!(
        texts(&mut one_box),
        [r#"[null,null,"realtime:a","postgres_changes",{"data":{"table":"t"},"ids":[11,12]}]"#]
    );
    assert_eq!(
        texts(&mut two_box),
        [r#"{"event":"postgres_changes","payload":{"data":{"table":"t"},"ids":[21]},"ref":null,"topic":"realtime:b"}"#]
    );
    hub.deliver_change(&["unknown".to_owned()], "{}");
    assert!(sent(&mut one_box).is_empty());
    // A client of supabase-js 1, whose topic names its table : the change is an event of its own.
    hub.deliver_change(&["s4".to_owned()], r#"{"table":"t","type":"INSERT"}"#);
    assert_eq!(
        texts(&mut first_box),
        [r#"{"event":"INSERT","payload":{"table":"t","type":"INSERT"},"ref":null,"topic":"realtime:public:t"}"#]
    );
}

#[test]
fn database_broadcasts_go_to_their_channel_kind() {
    let hub = Hub::default();
    let (public, mut public_box) = mpsc::channel(8);
    let (private, mut private_box) = mpsc::channel(8);
    let (old, mut old_box) = mpsc::channel(8);
    let (sees, mut sees_box) = mpsc::channel(8);
    let (told, mut told_box) = mpsc::channel(8);
    hub.add("realtime:team:1", member(1, public, Vsn::V2, false));
    hub.add("realtime:team:1", member(2, private, Vsn::V2, true));
    hub.add("realtime:team:1", member(3, old, Vsn::V1, true));
    // One who may only see who is there, and one who was told this very message as it joined.
    hub.add("realtime:team:1", Member { hears: false, presence: true, ..member(4, sees, Vsn::V2, true) });
    let before: Arc<[String]> = Arc::from(["953f9385-9525-4e75-ab2c-af4aadbb1078".to_owned()]);
    hub.add("realtime:team:1", Member { replayed: before, ..member(5, told, Vsn::V2, true) });
    let message = feed::Message {
        id: "953f9385-9525-4e75-ab2c-af4aadbb1078".to_owned(),
        topic: "team:1".to_owned(),
        event: "announcement".to_owned(),
        private: true,
        payload: Payload::Json(
            r#"{"by": "b", "id": "953f9385-9525-4e75-ab2c-af4aadbb1078", "text": "Launch moved to Friday"}"#.to_owned(),
        ),
    };
    let Payload::Json(json) = &message.payload else { unreachable!() };
    hub.deliver_database_broadcast(&message);
    assert!(sent(&mut public_box).is_empty() && sent(&mut sees_box).is_empty() && sent(&mut told_box).is_empty());
    // As Realtime sends it (recorded, with a shorter topic) : kind 4, the id as meta, the payload as written.
    let frame = frames::user_broadcast(
        "realtime:team:1",
        "announcement",
        br#"{"id":"953f9385-9525-4e75-ab2c-af4aadbb1078"}"#,
        true,
        json.as_bytes(),
    )
    .unwrap();
    assert_eq!(sent(&mut private_box), [Out::Binary(frame)]);
    assert_eq!(
        texts(&mut old_box),
        [
            r#"{"event":"broadcast","payload":{"event":"announcement","meta":{"id":"953f9385-9525-4e75-ab2c-af4aadbb1078"},"payload":{"by": "b", "id": "953f9385-9525-4e75-ab2c-af4aadbb1078", "text": "Launch moved to Friday"},"type":"broadcast"},"ref":null,"topic":"realtime:team:1"}"#
        ]
    );
    // Bytes : a client of the serializer 1.0.0 can not be told them.
    hub.deliver_database_broadcast(&feed::Message {
        id: "1".to_owned(),
        payload: Payload::Bytes(vec![0, 1, 254, 255]),
        ..message
    });
    let frame =
        frames::user_broadcast("realtime:team:1", "announcement", br#"{"id":"1"}"#, false, &[0, 1, 254, 255]).unwrap();
    assert_eq!(sent(&mut private_box), [Out::Binary(frame.clone())]);
    assert_eq!(sent(&mut told_box), [Out::Binary(frame)]);
    assert!(sent(&mut old_box).is_empty() && sent(&mut sees_box).is_empty());
}

#[tokio::test]
async fn a_socket_needs_a_key_of_the_project() {
    let (_folder, context) = context();
    let now = chrono::Utc::now().timestamp();
    let refused = Socket::open(&context, "vsn=2.0.0", &[], now).err().unwrap();
    assert_eq!(refused.status, 401);
    let refused = Socket::open(&context, "apikey=nope&vsn=2.0.0", &[], now).err().unwrap();
    assert_eq!(refused.status, 401);
    assert!(Socket::open(&context, &format!("apikey={}", context.keys.publishable[0]), &[], now).is_ok());
    // The key may come as a header.
    let headers = [("apikey".to_owned(), context.keys.anon_key.clone())];
    assert!(Socket::open(&context, "vsn=2.0.0", &headers, now).is_ok());
}

#[tokio::test]
async fn heartbeats_joins_and_leaves() {
    let (_folder, context) = context();
    let (mut socket, mut outbox) = socket(&context, "2.0.0");
    socket.text(r#"[null,"3","phoenix","heartbeat",{}]"#).await;
    assert_eq!(texts(&mut outbox), [r#"[null,"3","phoenix","phx_reply",{"status":"ok","response":{}}]"#]);
    // A push to a topic not joined.
    socket.text(r#"["9","10","realtime:x","broadcast",{"type":"broadcast","event":"e","payload":{}}]"#).await;
    assert_eq!(
        texts(&mut outbox),
        [r#"[null,"10","realtime:x","phx_reply",{"status":"error","response":{"reason":"unmatched topic"}}]"#]
    );
    socket.text(&join("realtime:room:1", PLAIN)).await;
    assert_eq!(
        texts(&mut outbox),
        [r#"["1","1","realtime:room:1","phx_reply",{"status":"ok","response":{"postgres_changes":[]}}]"#]
    );
    assert_eq!(context.realtime.joined(), 1);
    socket.text(r#"["1","2","realtime:room:1","phx_leave",{}]"#).await;
    assert_eq!(
        texts(&mut outbox),
        [
            r#"["1","2","realtime:room:1","phx_reply",{"status":"ok","response":{}}]"#,
            r#"["1","1","realtime:room:1","phx_close",{}]"#
        ]
    );
    assert!(context.realtime.is_empty());
    // Leaving what was not joined (a refused join) : only the reply.
    socket.text(r#"["5","6","realtime:room:2","phx_leave",{}]"#).await;
    assert_eq!(texts(&mut outbox), [r#"["5","6","realtime:room:2","phx_reply",{"status":"ok","response":{}}]"#]);
}

#[tokio::test]
async fn a_bad_token_is_refused_at_join() {
    let (_folder, context) = context();
    let (mut socket, mut outbox) = socket(&context, "2.0.0");
    socket
        .text(r#"["1","1","realtime:room:1","phx_join",{"config":{},"access_token":"eyJhbGciOiJIUzI1NiJ9.e30.bad"}]"#)
        .await;
    assert_eq!(
        texts(&mut outbox),
        [
            r#"["1","1","realtime:room:1","phx_reply",{"status":"error","response":{"reason":"JwtSignatureError: Failed to validate JWT signature"}}]"#
        ]
    );
    let claims = json!({ "role": "authenticated", "exp": chrono::Utc::now().timestamp() - 40 });
    let expired = am_crypto::jws::sign_hs256(claims.as_object().unwrap(), context.keys.jwt_secret.as_bytes());
    socket
        .text(&format!(r#"["1","1","realtime:room:1","phx_join",{{"config":{{}},"access_token":"{expired}"}}]"#))
        .await;
    let said = texts(&mut outbox).remove(0);
    assert!(said.contains(r#""reason":"InvalidJWTToken: Token has expired 4"#), "{said}");
    // A key is no token : the key of the socket decides who asks. Neither is a number.
    for token in [r#""sb_publishable_nobody""#, "5", "null"] {
        socket
            .text(&format!(r#"["2","2","realtime:room:2","phx_join",{{"config":{{}},"access_token":{token}}}]"#))
            .await;
        assert!(texts(&mut outbox)[0].contains(r#""status":"ok""#), "{token}");
    }
    socket.text(r#"["2","3","realtime:room:2","phx_leave",{}]"#).await;
    sent(&mut outbox);
    assert!(context.realtime.is_empty());
}

#[tokio::test]
async fn binary_broadcasts_reach_the_others_and_are_acknowledged() {
    let (_folder, context) = context();
    let (mut sender, mut sender_box) = socket(&context, "2.0.0");
    let (mut hearer, mut hearer_box) = socket(&context, "2.0.0");
    let (mut old, mut old_box) = socket(&context, "1.0.0");
    let topic = "realtime:room:rocket-lobby";
    sender.text(&join(topic, r#"{"broadcast":{"self":false,"ack":true},"private":false}"#)).await;
    hearer.text(&join(topic, PLAIN)).await;
    old.text(&format!(r#"{{"topic":"{topic}","event":"phx_join","payload":{{"config":{{}}}},"ref":"1"}}"#)).await;
    sent(&mut sender_box);
    sent(&mut hearer_box);
    sent(&mut old_box);
    // The broadcast supabase-js sent (recorded) : `cursor`, refs 27 and 28.
    let mut push = hex::decode("0302021a060001323732387265616c74696d653a726f6f6d3a726f636b65742d6c6f626279637572736f727b2278223a31302c2279223a32307d").unwrap();
    sender.binary(&push).await;
    assert_eq!(
        texts(&mut sender_box),
        [r#"["27","28","realtime:room:rocket-lobby","phx_reply",{"status":"ok","response":{}}]"#]
    );
    // What Realtime sent the other client (recorded).
    assert_eq!(
        sent(&mut hearer_box),
        [Out::Binary(hex::decode("041a0600017265616c74696d653a726f6f6d3a726f636b65742d6c6f626279637572736f727b2278223a31302c2279223a32307d").unwrap())]
    );
    // A client of the serializer 1.0.0 hears it as JSON.
    assert_eq!(
        texts(&mut old_box),
        [
            r#"{"event":"broadcast","payload":{"event":"cursor","payload":{"x":10,"y":20},"type":"broadcast"},"ref":null,"topic":"realtime:room:rocket-lobby"}"#
        ]
    );
    // A broadcast to a topic not joined is refused.
    push[23] = b'X';
    sender.binary(&push).await;
    assert!(texts(&mut sender_box)[0].contains("unmatched topic"));
    for socket in [sender, hearer, old] {
        socket.closed().await;
    }
    assert!(context.realtime.is_empty());
}

#[tokio::test]
async fn json_broadcasts_and_self() {
    let (_folder, context) = context();
    let (mut sender, mut sender_box) = socket(&context, "2.0.0");
    let (mut hearer, mut hearer_box) = socket(&context, "2.0.0");
    sender.text(&join("realtime:r", r#"{"broadcast":{"self":true,"ack":false}}"#)).await;
    hearer.text(&join("realtime:r", PLAIN)).await;
    sent(&mut sender_box);
    sent(&mut hearer_box);
    sender.text(r#"["1","5","realtime:r","broadcast",{"type":"broadcast","event":"e","payload":{"b":2,"a":1}}]"#).await;
    // The sender hears itself (`self`), no reply without `ack`, fields in order.
    let heard = r#"[null,null,"realtime:r","broadcast",{"event":"e","payload":{"a":1,"b":2},"type":"broadcast"}]"#;
    assert_eq!(texts(&mut sender_box), [heard]);
    assert_eq!(texts(&mut hearer_box), [heard]);
}

#[tokio::test]
async fn presence_on_track_as_realtime_does() {
    let (_folder, context) = context();
    let (mut alice, mut alice_box) = socket(&context, "2.0.0");
    let (mut bob, mut bob_box) = socket(&context, "2.0.0");
    let topic = "realtime:presence:rocket";
    alice.text(&join(topic, r#"{"presence":{"key":"alice","enabled":false}}"#)).await;
    bob.text(&join(topic, r#"{"presence":{"key":"bob","enabled":true}}"#)).await;
    sent(&mut alice_box);
    // A client which asked for presence is told it on join.
    assert_eq!(texts(&mut bob_box)[1], r#"["1",null,"realtime:presence:rocket","presence_state",{}]"#);
    alice.text(r#"["1","2","realtime:presence:rocket","presence",{"type":"presence","event":"track","payload":{"user":"alice","status":"online"}}]"#).await;
    let said = texts(&mut alice_box);
    assert_eq!(said[0], r#"["1","2","realtime:presence:rocket","phx_reply",{"status":"ok","response":{}}]"#);
    // Alice did not ask for presence : she is told the whole of it once she tracks, then the diff.
    assert!(
        said[1].starts_with(r#"["1",null,"realtime:presence:rocket","presence_state",{"alice":{"metas":[{"phx_ref":""#),
        "{}",
        said[1]
    );
    assert!(
        said[2].starts_with(r#"[null,null,"realtime:presence:rocket","presence_diff",{"joins":{"alice":"#),
        "{}",
        said[2]
    );
    let to_bob = texts(&mut bob_box);
    assert_eq!(to_bob.len(), 1);
    assert!(to_bob[0].contains(r#""status":"online","user":"alice"}]}},"leaves":{}}"#), "{}", to_bob[0]);
    // Alice goes : Bob is told she left.
    alice.closed().await;
    let to_bob = texts(&mut bob_box);
    assert!(
        to_bob[0]
            .starts_with(r#"[null,null,"realtime:presence:rocket","presence_diff",{"joins":{},"leaves":{"alice":"#),
        "{}",
        to_bob[0]
    );
    assert_eq!(context.realtime.presence_state(topic, false), "{}");
    bob.text(r#"["1","3","realtime:presence:rocket","presence",{"type":"presence","event":"untrack"}]"#).await;
    assert_eq!(
        texts(&mut bob_box),
        [r#"["1","3","realtime:presence:rocket","phx_reply",{"status":"ok","response":{}}]"#]
    );
}

#[tokio::test]
async fn changes_without_a_database_say_why() {
    let (_folder, context) = context();
    let (mut socket, mut outbox) = socket(&context, "2.0.0");
    let config = r#"{"postgres_changes":[{"event":"INSERT","schema":"public","table":"tasks"}],"private":false}"#;
    socket.text(&join("realtime:tasks", config)).await;
    let said = texts(&mut outbox);
    let asked = json!({ "event": "INSERT", "schema": "public", "table": "tasks" });
    let id = join::Binding::of(asked.as_object().unwrap().clone()).id;
    assert_eq!(
        said[0],
        format!(
            r#"["1","1","realtime:tasks","phx_reply",{{"status":"ok","response":{{"postgres_changes":[{{"id":{id},"event":"INSERT","schema":"public","table":"tasks"}}]}}}}]"#
        )
    );
    // The system message says it could not subscribe.
    assert!(said[1].starts_with(r#"["1",null,"realtime:tasks","system",{"message":"#), "{}", said[1]);
    assert!(said[1].ends_with(r#""status":"error","extension":"postgres_changes","channel":"tasks"}]"#), "{}", said[1]);
}

/// A request to Realtime over HTTP, with the secret key of the project.
fn request(context: &Context, path: &str, query: &str, kind: &str, body: &[u8]) -> Asked {
    Asked {
        method: "POST".to_owned(),
        path: format!("/realtime/v1/api/{path}"),
        query: query.to_owned(),
        headers: vec![
            ("apikey".to_owned(), context.keys.secret[0].clone()),
            ("content-type".to_owned(), kind.to_owned()),
        ],
        body: bytes::Bytes::copy_from_slice(body),
        remote: std::net::IpAddr::from([127, 0, 0, 1]),
    }
}

async fn answered(context: &Arc<Context>, asked: &Asked) -> (u16, String) {
    let reply: Reply = over_http::handle(context, asked, chrono::Utc::now().timestamp()).await;
    (reply.status, String::from_utf8_lossy(&reply.body).into_owned())
}

#[tokio::test]
async fn broadcasts_over_http_reach_the_public_channel() {
    const JSON: &str = "application/json; charset=utf-8";
    let (_folder, context) = context();
    let (mut socket, mut outbox) = socket(&context, "2.0.0");
    let (mut old, mut old_box) = self::socket(&context, "1.0.0");
    socket.text(&join("realtime:room:rocket-news", PLAIN)).await;
    old.text(&join("realtime:room:rocket-news", PLAIN)).await;
    sent(&mut outbox);
    sent(&mut old_box);
    let body = br#"{"messages":[{"topic":"room:rocket-news","event":"notice","payload":{"text":"From the server"}}]}"#;
    let many = request(&context, "broadcast", "", JSON, body);
    assert_eq!(answered(&context, &many).await, (202, String::new()));
    // As Realtime sent it (recorded).
    assert_eq!(
        texts(&mut outbox),
        [
            r#"[null,null,"realtime:room:rocket-news","broadcast",{"event":"notice","payload":{"text":"From the server"},"type":"broadcast"}]"#
        ]
    );
    sent(&mut old_box);
    // One wrong message : nothing is sent, not the good ones either.
    let body =
        br#"{"messages":[{"topic":"room:rocket-news","event":"notice","payload":{}},{"topic":"room:rocket-news"}]}"#;
    let wrong = request(&context, "broadcast", "", JSON, body);
    let faults = r#"{"errors":{"messages":[{},{"event":["can't be blank"],"payload":["can't be blank"]}]}}"#;
    assert_eq!(answered(&context, &wrong).await, (422, faults.to_owned()));
    assert!(sent(&mut outbox).is_empty());
    for (asked, status, said) in [
        (Asked { headers: Vec::new(), ..many.clone() }, 401, r#"{"message":"Unauthorized"}"#),
        (request(&context, "broadcast", "", JSON, b"{"), 400, "Bad Request"),
        (Asked { method: "GET".to_owned(), ..many.clone() }, 404, "Not Found"),
        (request(&context, "nothing", "", JSON, b"{}"), 404, "Not Found"),
    ] {
        assert_eq!(answered(&context, &asked).await, (status, said.to_owned()));
    }
    let ping = Asked { method: "GET".to_owned(), headers: Vec::new(), ..request(&context, "ping", "", "", b"") };
    assert_eq!(answered(&context, &ping).await, (200, r#"{"message":"Success"}"#.to_owned()));

    // One message whose address names its topic and its event : any JSON, or bytes.
    let one =
        |kind: &str, body: &[u8]| request(&context, "broadcast/room%3Arocket-news/events/a%2Fb%20c", "", kind, body);
    let frame = |json: bool, payload: &[u8]| {
        Out::Binary(frames::user_broadcast("realtime:room:rocket-news", "a/b c", b"", json, payload).unwrap())
    };
    for (body, payload) in [(r#"{"b":1,"a":2}"#, r#"{"a":2,"b":1}"#), ("[1]", "[1]"), ("null", "null"), ("", "{}")] {
        assert_eq!(answered(&context, &one(JSON, body.as_bytes())).await, (202, String::new()));
        assert_eq!(sent(&mut outbox), [frame(true, payload.as_bytes())]);
        let said = format!(
            r#"{{"event":"broadcast","payload":{{"event":"a/b c","payload":{payload},"type":"broadcast"}},"ref":null,"topic":"realtime:room:rocket-news"}}"#
        );
        assert_eq!(texts(&mut old_box), [said]);
    }
    assert_eq!(answered(&context, &one("application/octet-stream", &[1, 254])).await.0, 202);
    assert_eq!(sent(&mut outbox), [frame(false, &[1, 254])]);
    assert!(sent(&mut old_box).is_empty());
    let (status, said) = answered(&context, &one("text/plain", b"x")).await;
    assert_eq!((status, said.contains("Unsupported Media Type")), (415, true), "{said}");
    let kept = request(&context, "broadcast/t/events/e", "persist=true", JSON, b"{}");
    let faults = r#"{"errors":{"persist":["can only be used on private channels"]}}"#;
    assert_eq!(answered(&context, &kept).await, (422, faults.to_owned()));
    let never = request(&context, "broadcast/t/events/e", "private=true&persist[ttl]=0", JSON, b"{}");
    let (status, said) = answered(&context, &never).await;
    assert_eq!((status, said.contains("from 1 to 259200")), (422, true), "{said}");
}

/// The meta of a client's message is for Realtime : the others are not sent it, and a client of 1.0.0 is not told bytes.
#[tokio::test]
async fn the_meta_of_a_message_is_not_passed_on() {
    let (_folder, context) = context();
    let (mut sender, mut sender_box) = socket(&context, "2.0.0");
    let (mut hearer, mut hearer_box) = socket(&context, "2.0.0");
    let (mut old, mut old_box) = socket(&context, "1.0.0");
    for one in [&mut sender, &mut hearer, &mut old] {
        one.text(&join("realtime:r", r#"{"broadcast":{"ack":"true"}}"#)).await;
    }
    for one in [&mut sender_box, &mut hearer_box, &mut old_box] {
        sent(one);
    }
    let push = |json: bool, meta: &str, payload: &[u8]| {
        let mut bytes = vec![3, 1, 1, 10, 1, u8::try_from(meta.len()).unwrap(), u8::from(json)];
        bytes.extend_from_slice(b"12realtime:re");
        bytes.extend_from_slice(meta.as_bytes());
        bytes.extend_from_slice(payload);
        bytes
    };
    // (`persist` means nothing on a public topic, not even one which is none.)
    sender.binary(&push(true, r#"{"persist":{"ttl":0},"mine":1}"#, br#"{"a":1}"#)).await;
    assert_eq!(texts(&mut sender_box), [r#"["1","2","realtime:r","phx_reply",{"status":"ok","response":{}}]"#]);
    let frame = frames::user_broadcast("realtime:r", "e", b"", true, br#"{"a":1}"#).unwrap();
    assert_eq!(sent(&mut hearer_box), [Out::Binary(frame)]);
    assert_eq!(
        texts(&mut old_box),
        [
            r#"{"event":"broadcast","payload":{"event":"e","payload":{"a":1},"type":"broadcast"},"ref":null,"topic":"realtime:r"}"#
        ]
    );
    for (json, payload) in [(false, &[1_u8, 255][..]), (true, b"no json")] {
        sender.binary(&push(json, "", payload)).await;
        sent(&mut sender_box);
        let frame = frames::user_broadcast("realtime:r", "e", b"", json, payload).unwrap();
        assert_eq!(sent(&mut hearer_box), [Out::Binary(frame)]);
        assert!(sent(&mut old_box).is_empty());
    }
}

/// What a join can not ask for, and a topic which is joined twice.
#[tokio::test]
async fn joins_are_refused_and_taken_over_as_realtime_does() {
    let (_folder, context) = context();
    let (mut one, mut outbox) = socket(&context, "2.0.0");
    let refused = |topic: &str, why: &str| {
        format!(r#"["1","1","{topic}","phx_reply",{{"status":"error","response":{{"reason":"{why}"}}}}]"#)
    };
    for (topic, config, why) in [
        ("realtime:", "{}", "TopicNameRequired: You must provide a topic name"),
        ("realtime:a", r#""x""#, "Unknown Error on Channel"),
        (
            "realtime:a",
            r#"{"broadcast":{"replay":{}}}"#,
            "UnableToReplayMessages: Replay is not allowed for public channels",
        ),
        // (The database of these tests is not there.)
        (
            "realtime:a",
            r#"{"private":true}"#,
            "UnableToConnectToProject: Realtime was unable to connect to the project database",
        ),
        (
            "realtime:a",
            r#"{"postgres_changes":[{"schema":"public"}],"postgres_changes_options":{"wait":true,"timeout":50}}"#,
            "PostgresChangesSubscribeTimeout: Timed out after 50ms waiting for the postgres_changes subscription",
        ),
    ] {
        one.text(&join(topic, config)).await;
        assert_eq!(texts(&mut outbox), [refused(topic, why)]);
        assert!(context.realtime.is_empty(), "{why}");
    }
    one.text(&join("other:a", "{}")).await;
    assert!(texts(&mut outbox)[0].contains("unmatched topic"));

    one.text(&join("realtime:a", PLAIN)).await;
    sent(&mut outbox);
    one.text(&format!(r#"["2","2","realtime:a","phx_join",{{"config":{PLAIN}}}]"#)).await;
    assert_eq!(
        texts(&mut outbox),
        [
            r#"["2","2","realtime:a","phx_reply",{"status":"ok","response":{"postgres_changes":[]}}]"#,
            r#"["1","1","realtime:a","phx_close",{}]"#
        ]
    );
    assert_eq!(context.realtime.joined(), 1);
    // It asks to be told that the broadcasts of the database are heard : they are not.
    one.text(&join("realtime:b", r#"{"broadcast":{"replication_ready":true}}"#)).await;
    let said = texts(&mut outbox);
    assert!(
        said[1].contains(r#""message":"Replication connection was not established in time","status":"error""#),
        "{said:?}"
    );
    assert_eq!(said[2], r#"["1","1","realtime:b","phx_close",{}]"#);
}

/// A channel lives as long as its token : it is closed as the token ends, and lives on when a new one came before.
#[tokio::test]
async fn a_channel_ends_with_its_token() {
    let (_folder, context) = context();
    let token = |more: i64, n: i64| {
        let claims =
            json!({ "sub": "u", "role": "authenticated", "n": n, "exp": chrono::Utc::now().timestamp() + more });
        am_crypto::jws::sign_hs256(claims.as_object().unwrap(), context.keys.jwt_secret.as_bytes())
    };
    let (mut socket, mut outbox) = socket(&context, "2.0.0");
    assert_eq!(socket.due(), None, "nothing to do");
    for (topic, token) in
        [("realtime:short", token(1, 1)), ("realtime:renewed", token(1, 2)), ("realtime:long", token(600, 3))]
    {
        socket.text(&format!(r#"["1","1","{topic}","phx_join",{{"config":{{}},"access_token":"{token}"}}]"#)).await;
    }
    socket.text(&join("realtime:key", PLAIN)).await;
    let renewed = token(600, 4);
    socket.text(&format!(r#"["1","2","realtime:renewed","access_token",{{"access_token":"{renewed}"}}]"#)).await;
    sent(&mut outbox);
    until(socket.due()).await;
    socket.on_time().await;
    assert_eq!(
        texts(&mut outbox),
        [
            r#"["1",null,"realtime:short","system",{"message":"Token has expired 0 seconds ago","status":"error","extension":"system","channel":"short"}]"#,
            r#"["1","1","realtime:short","phx_close",{}]"#
        ]
    );
    assert_eq!(context.realtime.joined(), 3, "the others are there");
    let due = socket.due().unwrap() - tokio::time::Instant::now();
    assert!((500..=600).contains(&due.as_secs()), "{due:?}");
    // A token which is refused closes its channel.
    socket.text(r#"["1","3","realtime:long","access_token",{"access_token":"a.b.c"}]"#).await;
    let said = texts(&mut outbox);
    assert!(said[0].contains(r#""message":"The token provided is not a valid JWT""#), "{said:?}");
    assert_eq!(said[1], r#"["1","1","realtime:long","phx_close",{}]"#);
    // What is no token changes nothing.
    for token in ["null", "5", r#""sb_publishable_x""#, &format!("{renewed:?}")] {
        socket.text(&format!(r#"["1","4","realtime:renewed","access_token",{{"access_token":{token}}}]"#)).await;
    }
    assert!(sent(&mut outbox).is_empty());
    assert_eq!(context.realtime.joined(), 2);
}

/// A project of a name of its own : two of them with the same name are two processes of one project.
fn context_named(name: &str) -> (tempfile::TempDir, Arc<Context>) {
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(
        own.join("config.toml"),
        format!(
            "[project]\nname = \"{name}\"\n\n[db]\nurl = \"postgresql://postgres:postgres@127.0.0.1:1/postgres\"\n"
        ),
    )
    .unwrap();
    (folder, Arc::new(Context::of_folder(&own, &|_| None).unwrap()))
}

/// Waits until a socket was sent a message which holds `what`, for at most three seconds : what it was sent.
async fn waits_for(outbox: &mut mpsc::Receiver<Out>, what: &str) -> Vec<String> {
    let mut seen = Vec::new();
    for _ in 0..60 {
        seen.extend(texts(outbox));
        if seen.iter().any(|text| text.contains(what)) {
            return seen;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("never sent {what} : {seen:?}");
}

/// Two processes of one project on one Redis (`AM_TEST_REDIS`) : a broadcast of a client of one reaches the clients of
/// the other, presence is told across and read whole at a join, one process holds the feed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_processes_share_broadcasts_presence_and_one_feed() {
    let Some(redis) = crate::supabase::test_services::redis() else { return };
    let Some((host, port)) = redis.split_once(':') else { return };
    let nodes = format!(r#"{{nodes: [{{port: {port}, host: "{host}", pass: ""}}]}}"#);
    let (app_a, _root_a) = crate::testing::app_with(&[("am__redisInternal", &nodes)]).await;
    let (app_b, _root_b) = crate::testing::app_with(&[("am__redisInternal", &nodes)]).await;
    assert_ne!(app_a.settings.identity.unique_process_id, app_b.settings.identity.unique_process_id);
    let name = format!("cluster{}", &uuid::Uuid::new_v4().simple().to_string()[..10]);
    let (_folder_a, a) = context_named(&name);
    let (_folder_b, b) = context_named(&name);
    a.realtime.attach(&app_a, &a);
    b.realtime.attach(&app_b, &b);
    // The listening connections are made.
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;

    const WITH_PRESENCE: &str = r#"{"broadcast":{"ack":false,"self":false},"presence":{"key":"","enabled":true},"postgres_changes":[],"private":false}"#;
    let (mut on_a, mut out_a) = socket(&a, "1.0.0");
    on_a.text(&join("realtime:room", WITH_PRESENCE)).await;
    let (mut on_b, mut out_b) = socket(&b, "1.0.0");
    on_b.text(&join("realtime:room", WITH_PRESENCE)).await;
    sent(&mut out_a);
    sent(&mut out_b);

    // A broadcast of the client of B reaches the client of A, its payload as A's clients get one.
    on_b.text(r#"{"topic":"realtime:room","event":"broadcast","payload":{"type":"broadcast","event":"hi","payload":{"z":1,"a":2}},"ref":"2","join_ref":"1"}"#).await;
    let seen = waits_for(&mut out_a, r#""event":"hi""#).await;
    assert!(seen.iter().any(|text| text.contains(r#""payload":{"a":2,"z":1}"#)), "{seen:?}");
    assert!(texts(&mut out_b).iter().all(|text| !text.contains(r#""event":"hi""#)), "B's client does not hear itself");

    // A REST broadcast made on A reaches the client of B.
    let asked = Asked {
        method: "POST".to_owned(),
        path: "/realtime/v1/api/broadcast".to_owned(),
        query: String::new(),
        headers: vec![("apikey".to_owned(), a.keys.service_role_key.clone())],
        body: bytes::Bytes::from(r#"{"messages":[{"topic":"room","event":"from-rest","payload":{"n":1}}]}"#),
        remote: std::net::IpAddr::from([127, 0, 0, 1]),
    };
    assert_eq!(answered(&a, &asked).await.0, 202);
    waits_for(&mut out_b, "from-rest").await;

    // The client of B tracks : A's client is told, and a client which joins A later gets B's presence.
    on_b.text(r#"{"topic":"realtime:room","event":"presence","payload":{"type":"presence","event":"track","payload":{"user":"bob"}},"ref":"3","join_ref":"1"}"#).await;
    let seen = waits_for(&mut out_a, "presence_diff").await;
    assert!(seen.iter().any(|text| text.contains(r#""user":"bob""#)), "{seen:?}");
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let (mut later, mut out_later) = socket(&a, "1.0.0");
    later.text(&join("realtime:room", WITH_PRESENCE)).await;
    let seen = waits_for(&mut out_later, "presence_state").await;
    let state = seen.iter().find(|text| text.contains("presence_state")).unwrap();
    assert!(state.contains(r#""user":"bob""#), "{state}");

    // B's client goes : A's clients are told it left, and its presence is no more in Redis.
    on_b.closed().await;
    let seen = waits_for(&mut out_a, r#""leaves":{"#).await;
    assert!(seen.iter().any(|text| text.contains("presence_diff") && text.contains("bob")), "{seen:?}");
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let bus = a.realtime.bus().unwrap();
    assert!(bus.presence_of_others("realtime:room").await.is_empty(), "nothing of B's client is left");

    // One process holds the feed of the project : the other takes it once it is let go.
    let bus_b = b.realtime.bus().unwrap();
    bus.release_feed().await;
    bus_b.release_feed().await;
    assert!(bus.hold_feed().await);
    assert!(bus.hold_feed().await, "renewed by its holder");
    assert!(!bus_b.hold_feed().await);
    bus.release_feed().await;
    assert!(bus_b.hold_feed().await);
    bus_b.release_feed().await;
    on_a.closed().await;
    later.closed().await;
}

/// A process which stops lets the feed go at once : another process of the project takes it without waiting for the
/// lock to run out ([`cluster::FEED_LOCK`]), the one which stopped no longer counts as a process with clients, and
/// nothing starts its feed again. Needs `AM_TEST_REDIS`.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_process_which_stops_lets_the_feed_go_at_once() {
    let Some(redis) = crate::supabase::test_services::redis() else { return };
    let Some((host, port)) = redis.split_once(':') else { return };
    let nodes = format!(r#"{{nodes: [{{port: {port}, host: "{host}", pass: ""}}]}}"#);
    let (app_a, _root_a) = crate::testing::app_with(&[("am__redisInternal", &nodes)]).await;
    let (app_b, _root_b) = crate::testing::app_with(&[("am__redisInternal", &nodes)]).await;
    let name = format!("leave{}", &uuid::Uuid::new_v4().simple().to_string()[..10]);
    let (_folder_a, a) = context_named(&name);
    let (_folder_b, b) = context_named(&name);
    a.realtime.attach(&app_a, &a);
    b.realtime.attach(&app_b, &b);
    let (bus_a, bus_b) = (a.realtime.bus().unwrap(), b.realtime.bus().unwrap());
    // A holds the feed and has clients : B can not take the feed.
    assert!(bus_a.hold_feed().await);
    bus_a.note_demand(true, false).await;
    assert!(!bus_b.hold_feed().await);
    assert!(bus_b.others_have_clients().await);
    // A stops : B takes the feed at once, and A counts no more.
    a.realtime.leave().await;
    assert!(a.realtime.is_leaving());
    assert!(bus_b.hold_feed().await, "the feed is taken without waiting for the lock of A to run out");
    assert!(!bus_b.others_have_clients().await);
    // Nothing starts the feed of A again : it neither runs nor takes the lock back.
    assert_eq!(a.realtime.feed.ensure(&a).await, Err("The server stops.".to_owned()));
    assert!(!a.realtime.feed.runs_here().await);
    assert!(bus_b.hold_feed().await, "renewed by B, its holder");
    bus_b.release_feed().await;
}

/// A listener of HTTP on this machine which keeps the bodies it is sent and answers `200 ok`.
async fn listener() -> (u16, Arc<parking_lot::Mutex<Vec<String>>>) {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = socket.local_addr().unwrap().port();
    let bodies = Arc::new(parking_lot::Mutex::new(Vec::new()));
    let kept = Arc::clone(&bodies);
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = socket.accept().await {
            let kept = Arc::clone(&kept);
            tokio::spawn(async move {
                let mut read = Vec::new();
                let mut buffer = [0_u8; 4096];
                loop {
                    let Ok(count) = stream.read(&mut buffer).await else { return };
                    if count == 0 {
                        return;
                    }
                    read.extend_from_slice(&buffer[..count]);
                    let text = String::from_utf8_lossy(&read).into_owned();
                    let Some(end) = text.find("\r\n\r\n") else { continue };
                    let length = text[..end]
                        .lines()
                        .find_map(|line| {
                            line.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .map(|n| n.trim().parse::<usize>().unwrap_or(0))
                        })
                        .unwrap_or(0);
                    if read.len() < end + 4 + length {
                        continue;
                    }
                    kept.lock().push(String::from_utf8_lossy(&read[end + 4..end + 4 + length]).into_owned());
                    let _ =
                        stream.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok").await;
                    return;
                }
            });
        }
    });
    (port, bodies)
}

/// The changes of a table reach its database webhooks, whoever wrote them : read from the change feed (a table which
/// is not in the publication), sent with Supabase's payload, the old row whole for an update, each delivery logged.
/// Needs a database with Supabase's schemas and logical replication (`AM_TEST_SUPABASE_DB`).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_change_of_a_table_reaches_its_webhooks() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let _slots = SLOTS.lock().await;
    let (port, bodies) = listener().await;
    let table = format!("am_hooked_{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(own.join("webhooks")).unwrap();
    std::fs::write(own.join("config.toml"), format!("[project]\nname = \"hooks\"\n\n[db]\nurl = \"{url}\"\n")).unwrap();
    let webhook = serde_json::json!({
        "name": "hooked", "table": format!("public.{table}"), "events": ["INSERT", "UPDATE"],
        "url": format!("http://127.0.0.1:{port}/hook?from=test"), "method": "POST",
        "headers": { "Content-Type": "application/json", "x-secret": "s1" }, "params": { "n": "1" }, "timeoutMs": 3000,
    });
    std::fs::write(own.join("webhooks/hooked.json"), webhook.to_string()).unwrap();
    let context = Arc::new(Context::of_folder(&own, &|_| None).unwrap());
    context.sql(&format!("CREATE TABLE public.{table} (id int PRIMARY KEY, n int, label text)"), &[]).await.unwrap();
    super::super::webhooks::enforce(&context).await;
    context.realtime.wake(&context).await;
    assert!(context.realtime.feed.runs_here().await, "the feed runs for the webhooks");
    context.sql(&format!("INSERT INTO public.{table} VALUES (1, 10, 'first')"), &[]).await.unwrap();
    context.sql(&format!("UPDATE public.{table} SET n = 11 WHERE id = 1"), &[]).await.unwrap();
    // A delete is no event of the webhook : nothing is sent for it.
    context.sql(&format!("DELETE FROM public.{table} WHERE id = 1"), &[]).await.unwrap();
    for _ in 0..100 {
        if bodies.lock().len() >= 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let sent = bodies.lock().clone();
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert_eq!(
        sent[0],
        format!(
            r#"{{"type": "INSERT", "table": "{table}", "record": {{"n": 10, "id": 1, "label": "first"}}, "schema": "public", "old_record": null}}"#
        )
    );
    assert_eq!(
        sent[1],
        format!(
            r#"{{"type": "UPDATE", "table": "{table}", "record": {{"n": 11, "id": 1, "label": "first"}}, "schema": "public", "old_record": {{"n": 10, "id": 1, "label": "first"}}}}"#
        )
    );
    let log = context.webhooks.log();
    assert_eq!(log.len(), 2, "{log:?}");
    assert!(log.iter().all(|entry| entry["status"] == 200 && entry["webhook"] == "hooked"), "{log:?}");
    // The server stops : the feed ends with it (its connection, and the temporary slots with it), and stays ended.
    context.realtime.leave().await;
    assert!(!context.realtime.feed.runs_here().await);
    context.realtime.wake(&context).await;
    assert!(!context.realtime.feed.runs_here().await, "nothing starts it again");
    context.sql(&format!("DROP TABLE public.{table}"), &[]).await.unwrap();
}

/// A client of API Maker's WebSocket events of an account which waits for an event, with a condition on its data.
async fn waiting(
    app: &App,
    user: &str,
    name: &str,
    criteria: bson::Document,
    member: &str,
) -> crate::ws::registry::Entry {
    use crate::ws::keys::{self, CLIENTS, CONDITIONS};
    let event =
        keys::Event { kind: "CUSTOM_WS_EVENTS".to_owned(), api_name: name.to_owned(), ..keys::Event::default() };
    let criteria = bson::Bson::Document(criteria);
    let (without, with_values) = (keys::hash(&keys::without_values(&criteria)), keys::hash(&criteria));
    let mut entry = crate::ws::registry::Entry::listed_under(
        &keys::key(CLIENTS, user, &event, &without, &with_values, "", ""),
        member,
        r#"{"condition":{},"select":{},"getEventData":true}"#.to_owned(),
    );
    let shape = keys::js_json(&bson::Bson::Document(bson::doc! { "condition": { "criteria": criteria } }));
    let shape_key = keys::key(CONDITIONS, user, &event, &without, "", "", "");
    app.ws_shapes.set(&shape_key, &shape, 60);
    entry.shape = Some((shape_key, shape));
    assert!(crate::ws::registry::keep(app, &[&entry], 60).await);
    entry
}

/// Notes in the Redis of a project that another process (`process`) has API Maker clients which wait for the events
/// of the changes, as its [`cluster::Bus::note_demand`] would : `false` takes the note out.
async fn another_process_listens(app: &App, project: &str, process: &str, listens: bool) {
    let mut connection = app.events.connection().await.unwrap();
    let (hash, field) = (format!("AM:supabase:{project}:realtime:demand"), format!("{process}|listeners"));
    let until = chrono::Utc::now().timestamp_millis() + 30_000;
    let _: i64 = if listens {
        redis::cmd("HSET").arg(&hash).arg(&field).arg(until).query_async(&mut connection).await.unwrap()
    } else {
        redis::cmd("HDEL").arg(&hash).arg(&field).query_async(&mut connection).await.unwrap()
    };
}

/// A change of a table of the publication is told as the WebSocket event `supabase/realtime/<schema>/<table>` of the
/// project's account, with the payload supabase-js gives : API Maker's clients which wait for it hear it, by their
/// conditions on it. The shapes of their conditions outlive them : a change is told while a client which waits is
/// connected to a process of the project, this one or another. Needs `AM_TEST_REDIS`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_change_is_told_to_the_websocket_clients_of_its_table() {
    let Some((app, _root)) = crate::testing::installation("realtime_ws_events").await else { return };
    let (_folder, context) = context_named(&format!("events{}", &uuid::Uuid::new_v4().simple().to_string()[..8]));
    context.realtime.attach(&app, &context);
    assert!(context.realtime.bus().is_some(), "the processes of the project share a Redis");
    let account = bson::oid::ObjectId::new();
    context.set_account(account);
    let user = account.to_hex();
    let raw = feed::Raw {
        kind: "INSERT".to_owned(),
        schema: "public".to_owned(),
        table: "tasks".to_owned(),
        record: Some(r#"{"id": 7, "status": "todo"}"#.to_owned()),
        old_record: None,
        commit_timestamp: Some("2026-12-15T10:00:00.000Z".to_owned()),
    };
    let wants = context.realtime.wants(&context).await;
    assert!(!wants.tables && !wants.webhooks, "{wants:?}");
    assert_eq!(context.realtime.tell_event(&context, &raw, &wants).await, 0, "nobody waits");
    let name = event_name("public", "tasks");
    assert_eq!(name, "supabase/realtime/public/tasks");
    assert_eq!(event_name("my.schema", "a table!"), "supabase/realtime/my_schema/a table_");
    assert_eq!(super::super::webhooks::event_name("task.hook"), "supabase/webhooks/task_hook");
    let entries = [
        waiting(&app, &user, &name, bson::doc! {}, "g1:e1").await,
        waiting(&app, &user, &name, bson::doc! { "eventType": "INSERT" }, "g2:e2").await,
        waiting(&app, &user, &name, bson::doc! { "eventType": "DELETE" }, "g3:e3").await,
        waiting(&app, &user, "supabase/realtime/public/comments", bson::doc! {}, "g4:e4").await,
    ];
    // Their shapes are kept, but no process says that a client which waits is connected to it : nothing is told, and
    // the changes of the tables are not read raw for them.
    let wants = context.realtime.wants(&context).await;
    assert!(!wants.tables, "{wants:?}");
    assert_eq!(context.realtime.tell_event(&context, &raw, &wants).await, 0);
    // Another process of the project says it has some.
    let project = context.project.name.clone();
    another_process_listens(&app, &project, "another-process", true).await;
    let wants = context.realtime.wants(&context).await;
    assert!(wants.tables, "{wants:?}");
    assert!(wants.waits_for(&name) && wants.waits_for("supabase/realtime/public/comments"));
    assert!(!wants.waits_for("supabase/realtime/public/users") && !wants.waits_for("supabase/webhooks/hook"));
    assert_eq!(context.realtime.tell_event(&context, &raw, &wants).await, 2, "every change, and the inserts");
    another_process_listens(&app, &project, "another-process", false).await;
    assert!(!context.realtime.wants(&context).await.tables);
    // One is connected to this process.
    context.realtime.listening.lock().on = true;
    let wants = context.realtime.wants(&context).await;
    let deleted = feed::Raw {
        kind: "DELETE".to_owned(),
        record: None,
        old_record: Some(r#"{"id": 7}"#.to_owned()),
        ..raw.clone()
    };
    assert_eq!(context.realtime.tell_event(&context, &deleted, &wants).await, 2, "every change, and the deletes");
    // The payload is the one supabase-js gives its callbacks.
    let payload = raw.payload();
    assert_eq!(payload["eventType"], "INSERT");
    assert_eq!(payload["new"]["status"], "todo");
    assert_eq!(payload["old"], json!({}));
    assert_eq!(deleted.payload()["new"], json!({}));
    assert_eq!(deleted.payload()["old"]["id"], 7);
    crate::ws::registry::forget(&app, &entries.iter().collect::<Vec<_>>()).await;
}

/// A subscription the database refuses is told as Supabase's Realtime tells it (CLI 3.6.0) : the parameters as its
/// Elixir code prints them, the error as Postgrex prints it. Midday's notifications subscribe with
/// `user_id=eq.undefined` before the person is known ; a table out of the publication is refused too. Needs a database
/// with Supabase's schemas (`AM_TEST_SUPABASE_DB`).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_subscription_the_database_refuses_is_told_as_realtime_tells_it() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let _slots = SLOTS.lock().await;
    let table = format!("am_refused_{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("config.toml"), format!("[project]\nname = \"refused\"\n\n[db]\nurl = \"{url}\"\n"))
        .unwrap();
    let context = Arc::new(Context::of_folder(&own, &|_| None).unwrap());
    context.sql(&format!("CREATE TABLE public.{table} (id uuid PRIMARY KEY, user_id uuid)"), &[]).await.unwrap();
    context.sql(&format!("GRANT SELECT ON public.{table} TO anon"), &[]).await.unwrap();
    let system = |said: &str| -> String {
        let frame: Value = serde_json::from_str(said).unwrap();
        assert_eq!(frame[3], "system", "{said}");
        assert_eq!(frame[4]["status"], "error", "{said}");
        frame[4]["message"].as_str().unwrap().to_owned()
    };
    let config = |filter: &str| {
        format!(
            r#"{{"postgres_changes":[{{"event":"INSERT","schema":"public","table":"{table}","filter":"{filter}"}}],"private":false}}"#
        )
    };

    // Out of the publication : Realtime says it is not enabled for it.
    let (mut first, mut first_box) = socket(&context, "2.0.0");
    first.text(&join("realtime:refused-1", &config("id=eq.0a000000-0000-4000-8000-000000000001"))).await;
    let said = texts(&mut first_box);
    assert_eq!(
        system(&said[1]),
        format!(
            r#"Unable to subscribe to changes with given parameters. Please check Realtime is enabled for the given connect parameters: [event: INSERT, schema: public, table: {table}, filters: [{{"id", "eq", "0a000000-0000-4000-8000-000000000001", false}}], select: nil]"#
        )
    );

    // In the publication, a value PostgreSQL refuses for the column.
    context.sql(&format!("ALTER PUBLICATION supabase_realtime ADD TABLE public.{table}"), &[]).await.unwrap();
    let (mut second, mut second_box) = socket(&context, "2.0.0");
    second.text(&join("realtime:refused-2", &config("user_id=eq.undefined"))).await;
    let said = texts(&mut second_box);
    assert_eq!(
        system(&said[1]),
        format!(
            r#"Unable to subscribe to changes with given parameters. An exception happened so please check your connect parameters: [event: INSERT, schema: public, table: {table}, filters: [{{"user_id", "eq", "undefined", false}}], select: nil]. Exception: ERROR 22P02 (invalid_text_representation) invalid input syntax for type uuid: "undefined""#
        )
    );
    context.realtime.leave().await;
    context.sql(&format!("DROP TABLE public.{table}"), &[]).await.unwrap();
}

/// A project folder whose database is not there, with `more` in its `config.toml`, and a database webhook of
/// `public.tasks` when `hooked`.
fn context_with(more: &str, hooked: bool) -> (tempfile::TempDir, Arc<Context>) {
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(own.join("webhooks")).unwrap();
    std::fs::write(
        own.join("config.toml"),
        format!(
            "[project]\nname = \"needs\"\n\n[db]\nurl = \"postgresql://postgres:postgres@127.0.0.1:1/postgres\"\n{more}"
        ),
    )
    .unwrap();
    if hooked {
        let webhook = json!({
            "name": "hooked", "table": "public.tasks", "events": ["INSERT"], "url": "http://127.0.0.1:1/hook",
            "method": "POST", "headers": {}, "params": {}, "timeoutMs": 1000,
        });
        std::fs::write(own.join("webhooks/hooked.json"), webhook.to_string()).unwrap();
    }
    (folder, Arc::new(Context::of_folder(&own, &|_| None).unwrap()))
}

/// What needs the feed of the database : a client of the channels, an API Maker client of the WebSocket events of the
/// changes, the webhooks the engine delivers. The events of the tables need nothing by themselves, and the webhooks
/// nothing when the database sends them (`[webhooks] mode = "database"`).
#[tokio::test]
async fn the_feed_is_needed_by_clients_listeners_and_webhooks() {
    let (_folder, context) = context_with("", false);
    let hub = &context.realtime;
    assert!(!hub.needed_here(&context), "nothing needs it");
    // A client joins a channel, then goes.
    let (mut socket, mut outbox) = socket(&context, "2.0.0");
    socket.text(&join("realtime:room", PLAIN)).await;
    sent(&mut outbox);
    assert!(hub.needed_here(&context));
    socket.closed().await;
    assert!(!hub.needed_here(&context));
    // An API Maker client registers for an event of the changes : it counts until a look finds no such client
    // connected to this process.
    hub.listener_came(&context).await;
    assert!(hub.listening() && hub.needed_here(&context));
    hub.refresh_listening(&context);
    assert!(!hub.listening() && !hub.needed_here(&context));
    // The webhooks the engine delivers need it, whoever listens ; the ones the database sends, nothing.
    let (_hooked_folder, hooked) = context_with("", true);
    assert!(super::super::webhooks::delivered_by_engine(&hooked));
    assert!(hooked.realtime.needed_here(&hooked));
    assert!(hooked.realtime.wants(&hooked).await.webhooks);
    let (_sent_folder, by_database) = context_with("\n[webhooks]\nmode = \"database\"\n", true);
    assert_eq!(by_database.webhooks.list().len(), 1);
    assert!(!super::super::webhooks::delivered_by_engine(&by_database));
    assert!(!by_database.realtime.needed_here(&by_database));
    let wants = by_database.realtime.wants(&by_database).await;
    assert!(!wants.webhooks && !wants.tables, "{wants:?}");
}

/// An API Maker client which registers for WebSocket events counts for the feed when it waits for an event of the
/// changes (`supabase/…`) of the project's account : not for another event, another kind of event, another account.
#[tokio::test]
async fn a_client_of_the_events_of_the_changes_of_the_account_counts() {
    let (app, _root) = crate::testing::app().await;
    let (_folder, context) = context();
    app.supabase.set(Arc::clone(&context));
    let account = bson::oid::ObjectId::new();
    let user = account.to_hex();
    let event = |kind: &str, name: &str| bson::doc! { "eventType": kind, "apiName": name };
    let table = event("CUSTOM_WS_EVENTS", "supabase/realtime/public/tasks");
    // Before the project's account is known, nobody is its client.
    registered(&app, &user, std::slice::from_ref(&table)).await;
    assert!(!context.realtime.listening());
    context.set_account(account);
    registered(
        &app,
        &user,
        &[event("CUSTOM_WS_EVENTS", "orders"), event("CUSTOM_APIS", "supabase/realtime/public/tasks")],
    )
    .await;
    registered(&app, &bson::oid::ObjectId::new().to_hex(), std::slice::from_ref(&table)).await;
    assert!(!context.realtime.listening(), "another event, another kind, another account");
    registered(
        &app,
        &user,
        &[event("CUSTOM_WS_EVENTS", "orders"), event("CUSTOM_WS_EVENTS", "supabase/webhooks/hooked")],
    )
    .await;
    assert!(context.realtime.listening(), "the event of a webhook");
    context.realtime.refresh_listening(&context);
    assert!(!context.realtime.listening(), "no such client is connected to this process");
    registered(&app, &user, &[table]).await;
    assert!(context.realtime.listening(), "the event of a table");
}

/// Each process says what it needs the feed for : its clients of the channels, its API Maker clients of the events of
/// the changes. The others read it, not their own notes. A process which gets such a client says so before it asks for
/// the feed : the one which holds it keeps it. Needs `AM_TEST_REDIS`.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn each_process_says_what_it_needs_the_feed_for() {
    let Some(redis) = crate::supabase::test_services::redis() else { return };
    let Some((host, port)) = redis.split_once(':') else { return };
    let nodes = format!(r#"{{nodes: [{{port: {port}, host: "{host}", pass: ""}}]}}"#);
    let (app_a, _root_a) = crate::testing::app_with(&[("am__redisInternal", &nodes)]).await;
    let (app_b, _root_b) = crate::testing::app_with(&[("am__redisInternal", &nodes)]).await;
    let name = format!("demand{}", &uuid::Uuid::new_v4().simple().to_string()[..10]);
    let (_folder_a, a) = context_named(&name);
    let (_folder_b, b) = context_named(&name);
    a.realtime.attach(&app_a, &a);
    b.realtime.attach(&app_b, &b);
    let (bus_a, bus_b) = (a.realtime.bus().unwrap(), b.realtime.bus().unwrap());
    let none = cluster::Demand::default();
    assert_eq!(bus_b.others_demand().await, none);
    bus_a.note_demand(false, true).await;
    assert_eq!(bus_b.others_demand().await, cluster::Demand { clients: false, listeners: true });
    assert!(bus_b.others_have_clients().await);
    assert_eq!(bus_a.others_demand().await, none, "its own notes are no other's");
    bus_a.note_demand(true, false).await;
    assert_eq!(bus_b.others_demand().await, cluster::Demand { clients: true, listeners: false });
    bus_a.note_demand(false, false).await;
    assert_eq!(bus_b.others_demand().await, none);
    assert!(!bus_b.others_have_clients().await);
    // B reads for the project ; an API Maker client of A registers for an event of the changes.
    assert!(bus_b.hold_feed().await);
    a.realtime.listener_came(&a).await;
    assert_eq!(bus_b.others_demand().await, cluster::Demand { clients: false, listeners: true }, "said before");
    assert!(!a.realtime.feed.runs_here().await, "B reads for both");
    a.realtime.leave().await;
    assert_eq!(bus_b.others_demand().await, none, "a process which stops needs nothing");
    bus_b.release_feed().await;
    b.realtime.leave().await;
}

/// The feed of the database runs only while something needs it, and does for the changes only what is needed (needs
/// `AM_TEST_SUPABASE_DB` and `AM_TEST_REDIS`). The WebSocket event of a table, and the shape
/// of the condition of a client which registered once, do not start it. An API Maker client connected to this process
/// which registers for the event starts it before it is told that it is registered, and hears the next change. Once
/// no such client is connected, the changes are not told, even while a client of the channels keeps the feed ; when
/// that one goes too, the feed stops.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_feed_runs_while_something_needs_the_changes() {
    use futures_util::StreamExt as _;
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let _slots = SLOTS.lock().await;
    let Some((app, _root)) = crate::testing::installation("realtime_feed_needs").await else { return };
    let tag = &uuid::Uuid::new_v4().simple().to_string()[..8];
    let table = format!("am_waited_{tag}");
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("config.toml"), format!("[project]\nname = \"needs{tag}\"\n\n[db]\nurl = \"{url}\"\n"))
        .unwrap();
    let context = Arc::new(Context::of_folder(&own, &|_| None).unwrap());
    context.sql(&format!("CREATE TABLE public.{table} (id int PRIMARY KEY, label text)"), &[]).await.unwrap();
    context.sql(&format!("ALTER PUBLICATION supabase_realtime ADD TABLE public.{table}"), &[]).await.unwrap();
    app.supabase.set(Arc::clone(&context));
    context.realtime.attach(&app, &context);
    let account = bson::oid::ObjectId::new();
    context.set_account(account);
    let user = account.to_hex();
    let name = event_name("public", &table);

    // A client registered once : its registration and the shape of its condition are kept in Redis, but it is
    // connected to no process. Nothing needs the changes.
    let entry = waiting(&app, &user, &name, bson::doc! {}, "g1:e1").await;
    context.realtime.wake(&context).await;
    assert!(!context.realtime.feed.runs_here().await, "nothing needs the changes");
    let mut heard = app.events.subscribe(&[entry.key.as_str()]).await.unwrap();

    // A client of the event connects to this process and registers : the feed reads before it is told it is
    // registered, and the next change reaches the client.
    let here: Arc<str> = Arc::from(format!("{}/here:client:event", events_key(crate::ws::keys::CLIENTS, &user, &name)));
    let listener =
        crate::ws::hub::Listener { client: std::sync::Weak::new(), event: bson::oid::ObjectId::new(), logged: false };
    app.ws_hub.listen_all(&app, vec![(Arc::clone(&here), listener)]).await;
    let event = bson::doc! { "eventType": "CUSTOM_WS_EVENTS", "apiName": &name };
    registered(&app, &user, std::slice::from_ref(&event)).await;
    assert!(context.realtime.feed.runs_here().await, "started before the client is answered");
    context.sql(&format!("INSERT INTO public.{table} VALUES (1, 'first')"), &[]).await.unwrap();
    let told = tokio::time::timeout(std::time::Duration::from_secs(10), heard.next()).await.unwrap().unwrap();
    let told: String = told.get_payload().unwrap();
    assert!(told.contains("NOTIFICATION") && told.contains("first"), "{told}");

    // The client goes. A client of the channels keeps the feed : the changes are read, not told.
    app.ws_hub.forget_all(&[&*here]).await;
    context.realtime.refresh_listening(&context);
    assert!(!context.realtime.listening());
    let (mut socket, mut outbox) = socket(&context, "2.0.0");
    socket.text(&join("realtime:room", PLAIN)).await;
    sent(&mut outbox);
    context.sql(&format!("INSERT INTO public.{table} VALUES (2, 'second')"), &[]).await.unwrap();
    let nothing = tokio::time::timeout(std::time::Duration::from_secs(2), heard.next()).await;
    assert!(nothing.is_err(), "told nobody : {nothing:?}");
    assert!(context.realtime.feed.runs_here().await, "the client of the channels keeps it");

    // That one goes too : the feed stops.
    socket.closed().await;
    let started = std::time::Instant::now();
    while context.realtime.feed.runs_here().await {
        assert!(started.elapsed() < std::time::Duration::from_secs(15), "the feed stops once nothing needs it");
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    crate::ws::registry::forget(&app, &[&entry]).await;
    context.realtime.leave().await;
    context.sql(&format!("DROP TABLE public.{table}"), &[]).await.unwrap();
}
