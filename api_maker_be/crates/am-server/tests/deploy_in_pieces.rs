//! The page of the updates takes a package in pieces (`am_core::self_update`) : the admin panel sends a package of
//! more than 100 MB as pieces of 4 MiB, a request each, then asks for the deployment of the pieces. Each piece waits in
//! the Redis of the installation, as it is ; the request which names them finds every one of them, checks that they are
//! the file and hands them to the servers, which read the package from there. Pieces which are there are not sent again :
//! an upload which stopped goes on, and a deployment which failed can be tried again without an upload.
//!
//! The test needs what a server needs (`tests/common`) : it does nothing without it.

#![expect(clippy::expect_used, reason = "a test says what it expects")]

use bytes::Bytes;
use http::Method;
use http_body_util::{BodyExt as _, Full};
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use serde_json::{Value, json};

mod common;

use common::{FORM_KIND, Installation, TOKEN, form_of, short};

/// The bytes of a piece the page sends (`PIECE_BYTES`).
const PIECE: usize = 4 * 1024 * 1024;

/// What the tickets of the encrypted channel are signed with : the `passJWT` of `tests/common`.
const PASS_JWT: &[u8] = b"jwt-of-the-git-test";

/// The message of the first error of an answer.
fn message(answer: &(u16, Value)) -> String {
    answer.1["errors"][0]["message"].as_str().unwrap_or_default().to_owned()
}

/// A session of the encrypted channel, as the admin panel has one : every request of the panel goes sealed inside it
/// (`secure-channel-c.s.ts` of the admin panel), a form with its file as much as any other.
struct Channel {
    key: am_crypto::channel::SessionKey,
    ticket: String,
    sent: u64,
    address: String,
    client: Client<HttpConnector, Full<Bytes>>,
}

impl Channel {
    fn new(port: u16) -> Self {
        let key = am_crypto::channel::SessionKey::from_bytes([5; 32]).expect("a key");
        let ends = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("a clock").as_secs() + 600;
        let ticket = am_crypto::channel::Tickets::new(PASS_JWT).expect("tickets").issue(&key, ends).expect("a ticket");
        let client = Client::builder(TokioExecutor::new()).build_http();
        Self { key, ticket, sent: 0, address: format!("http://127.0.0.1:{port}/api/secure/request"), client }
    }

    /// A request sealed as the panel seals one : its status and its answer, opened.
    async fn ask(&mut self, path: &str, kind: &str, body: &[u8]) -> (u16, Value) {
        self.sent += 1;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("a clock").as_millis();
        let nonce = am_crypto::channel::encode(&self.sent.to_be_bytes().repeat(2));
        let head = json!({
            "m": "POST", "u": path, "h": { "content-type": kind, "authorization": TOKEN },
            "t": u64::try_from(now).expect("a time"), "c": self.sent, "n": nonce, "z": 0,
        });
        let head = head.to_string().into_bytes();
        let mut plain = u32::try_from(head.len()).expect("a short head").to_be_bytes().to_vec();
        plain.extend_from_slice(&head);
        plain.extend_from_slice(body);
        let sealed = self.key.seal(b"am-sc1 request", &plain).expect("sealed");
        let request = http::Request::builder()
            .method(Method::POST)
            .uri(&self.address)
            .header("content-type", "application/octet-stream")
            .header("x-am-secure", &self.ticket)
            .body(Full::new(Bytes::from(sealed.clone())))
            .expect("a request");
        let response = self.client.request(request).await.expect("the server answers");
        assert!(response.headers().get("x-am-secure-error").is_none(), "the channel took the request");
        let answer = response.into_body().collect().await.expect("a body").to_bytes().to_vec();
        let mut aad = b"am-sc1 response".to_vec();
        aad.extend_from_slice(&sealed[..am_crypto::channel::NONCE_LEN]);
        let opened = self.key.open(&aad, answer).expect("the answer opens").plain;
        let length = u32::from_be_bytes([opened[0], opened[1], opened[2], opened[3]]) as usize;
        let head: Value = serde_json::from_slice(&opened[4..4 + length]).expect("a head");
        let status = u16::try_from(head["s"].as_u64().expect("a status")).expect("a status");
        (status, serde_json::from_slice(&opened[4 + length..]).unwrap_or(Value::Null))
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_package_sent_in_pieces_is_deployed_from_the_redis_of_the_installation() {
    let Some(installation) = Installation::start("pieces", &[]).await else { return };
    let root = installation.root().await;
    let root_id = root["_id"].as_str().expect("an id").to_owned();
    let api_path = root["apiPath"].as_str().expect("the path of the account").to_owned();
    let panel = &installation.panel;
    let route = |deploy_id: &str| format!("/api/sites/instances/{api_path}/deploy-api-maker?deployId={deploy_id}");
    let piece = |deploy_id: &'static str, at: usize, pieces: usize, bytes: Vec<u8>| {
        let route = route(deploy_id);
        async move {
            let (at, pieces) = (at.to_string(), pieces.to_string());
            let fields = [("deployId", deploy_id), ("piece", at.as_str()), ("pieces", pieces.as_str())];
            panel.form_as(Some(TOKEN), &route, &fields, Some(("package.tgz", &bytes))).await
        }
    };
    let deploy = |deploy_id: &'static str, pieces: usize, bytes: usize| {
        let route = route(deploy_id);
        async move {
            let body = json!({ "deployId": deploy_id, "uploadedPieces": pieces, "uploadedBytes": bytes });
            panel.ask_as(Some(TOKEN), Method::POST, &route, Some(&body)).await
        }
    };

    // A package of two pieces and a bit, whose bytes say where they are, sent out of order : a piece names its place.
    let package: Vec<u8> = (0..PIECE * 2 + 1234).map(|at| u8::try_from(at % 251).expect("below 251")).collect();
    let pieces: Vec<Vec<u8>> = package.chunks(PIECE).map(<[u8]>::to_vec).collect();
    const FIRST: &str = "9f1c2d3e-4b5a-4c6d-8e7f-0a1b2c3d4e5f";
    for at in [2, 0, 1] {
        let answer = piece(FIRST, at, 3, pieces[at].clone()).await;
        assert_eq!(answer.0, 200, "piece {at} : {}", short(&answer.1));
        assert_eq!(answer.1["data"], json!({ "piece": at, "pieces": 3, "bytes": pieces[at].len() }));
    }
    // Its deployment : every server reads it. The server of this test is a program cargo built (the test itself), which
    // is updated by building its sources, so it says why it does not update itself : once the package was gathered
    // and handed out. (`api-maker-be/tests/deploy_in_place.rs` deploys into a copy of the program, installed as servers
    // are.)
    let answer = deploy(FIRST, 3, package.len()).await;
    assert_eq!(answer.0, 200, "{}", short(&answer.1));
    let answers = answer.1["data"].as_array().expect("the answer of each server");
    assert_eq!(answers.len(), 1, "{}", short(&answer.1));
    let error = answers[0]["error"].as_str().expect("why the server did not update itself");
    assert!(error.contains("updates itself on Linux only") || error.contains("a build of cargo"), "{error}");
    let digests: Vec<String> = package.chunks(PIECE).map(am_crypto::hash::sha256_hex).collect();
    assert_eq!(answers[0]["packageDigests"], json!(digests), "what checks each piece");
    assert_eq!(answers[0]["packagePieces"], json!(3));
    assert_eq!(answers[0]["packageKey"], json!(format!("AM:temp:internal:deploy-upload:{root_id}:{FIRST}")));
    // The deployment failed : the pieces stay, so that trying again uploads nothing.
    let again = deploy(FIRST, 3, package.len()).await;
    assert_eq!(again.0, 200, "the pieces are still there : {}", short(&again.1));

    // Which pieces the servers have, for the file the page is about to send.
    let kept = |deploy_id: &'static str, pieces: usize, bytes: usize| {
        let route = route(deploy_id);
        async move {
            let body =
                json!({ "deployId": deploy_id, "askKept": true, "uploadedPieces": pieces, "uploadedBytes": bytes });
            panel.data(Method::POST, &route, Some(&body)).await["kept"].clone()
        }
    };
    assert_eq!(kept(FIRST, 3, package.len()).await, json!([0, 1, 2]));
    assert_eq!(
        kept(FIRST, 3, package.len() + 1).await,
        json!([0, 1]),
        "the last piece of another file has other bytes"
    );

    // A piece which never arrived : said. Only it is sent again.
    const SECOND: &str = "1729580000000-k3j4h5g6f7";
    assert_eq!(kept(SECOND, 3, package.len()).await, json!([]));
    for at in [0, 2] {
        assert_eq!(piece(SECOND, at, 3, pieces[at].clone()).await.0, 200);
    }
    assert_eq!(kept(SECOND, 3, package.len()).await, json!([0, 2]));
    let missing = deploy(SECOND, 3, package.len()).await;
    assert!(message(&missing).starts_with("Piece 2 of 3 of the bundle is not on the servers"), "{}", short(&missing.1));
    assert_eq!(kept(SECOND, 3, package.len()).await, json!([0, 2]), "the others stay");
    assert_eq!(piece(SECOND, 1, 3, pieces[1].clone()).await.0, 200);
    assert_eq!(deploy(SECOND, 3, package.len()).await.0, 200, "the piece which was missing was all it took");

    // Pieces named by the file, not by the deployment : a new deployment of the same file finds them.
    const THE_FILE: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";
    const ANOTHER_DEPLOYMENT: &str = "7c9e6679-7425-40de-944b-e07fc1f90ae7";
    let fields = [("deployId", FIRST), ("bundleId", THE_FILE), ("piece", "0"), ("pieces", "1")];
    let answer = panel.form_as(Some(TOKEN), &route(FIRST), &fields, Some(("package.tgz", b"0123456789"))).await;
    assert_eq!(answer.0, 200, "{}", short(&answer.1));
    let body =
        json!({ "deployId": ANOTHER_DEPLOYMENT, "bundleId": THE_FILE, "uploadedPieces": 1, "uploadedBytes": 10 });
    let answer = panel.ask_as(Some(TOKEN), Method::POST, &route(ANOTHER_DEPLOYMENT), Some(&body)).await;
    assert_eq!(answer.0, 200, "{}", short(&answer.1));
    assert_eq!(
        answer.1["data"][0]["packageKey"],
        json!(format!("AM:temp:internal:deploy-upload:{root_id}:{THE_FILE}"))
    );

    // A file of another size than the one which arrived.
    const THIRD: &str = "0a1b2c3d-third-upload";
    assert_eq!(piece(THIRD, 0, 1, b"0123456789".to_vec()).await.0, 200);
    let other_size = deploy(THIRD, 1, 11).await;
    assert_eq!(
        message(&other_size),
        "The bundle arrived with 10 bytes, the file has 11 : upload it again.",
        "{}",
        short(&other_size.1)
    );

    // What a piece is not : refused, and nothing of it kept.
    const FOURTH: &str = "0a1b2c3d-fourth-upload";
    for (deploy_id, at, pieces, why) in [
        ("x:y:z", "0", "1", "deployId"),
        ("0a1b2c3d-fourth-upload", "1", "1", "each one named by its place"),
        ("0a1b2c3d-fourth-upload", "0", "129", "each one named by its place"),
        ("0a1b2c3d-fourth-upload", "-1", "2", "each one named by its place"),
        ("0a1b2c3d-fourth-upload", "0.5", "2", "each one named by its place"),
    ] {
        let fields = [("deployId", deploy_id), ("piece", at), ("pieces", pieces)];
        let refused = panel.form_as(Some(TOKEN), &route(deploy_id), &fields, Some(("package.tgz", b"x"))).await;
        assert_eq!(refused.0, 400, "{deploy_id} {at}/{pieces} : {}", short(&refused.1));
        assert!(message(&refused).contains(why), "{deploy_id} {at}/{pieces} : {}", short(&refused.1));
    }
    let too_large = piece(FOURTH, 0, 1, vec![7; PIECE + 1]).await;
    assert_eq!(too_large.0, 400, "{}", short(&too_large.1));
    assert!(message(&too_large).contains("4194304 bytes at most"), "{}", short(&too_large.1));
    let fields = [("deployId", FOURTH), ("piece", "0"), ("pieces", "1")];
    let no_file = panel.form_as(Some(TOKEN), &route(FOURTH), &fields, None).await;
    assert_eq!((no_file.0, message(&no_file).as_str()), (400, "A piece of a bundle is the file of its form."));
    // Nobody : not even read.
    let nobody = panel.form_as(None, &route(FOURTH), &fields, Some(("package.tgz", b"x"))).await;
    assert_eq!(nobody.0, 401, "{}", short(&nobody.1));
    assert!(message(&deploy(FOURTH, 1, 1).await).starts_with("Piece 1 of 1"), "no piece of the fourth was kept");
    // The deployment of pieces names how many and how large.
    let no_count = panel
        .ask_as(Some(TOKEN), Method::POST, &route(FOURTH), Some(&json!({ "deployId": FOURTH, "uploadedPieces": 0 })))
        .await;
    assert!(message(&no_count).contains("'uploadedPieces'"), "{}", short(&no_count.1));
    let no_bytes = panel
        .ask_as(Some(TOKEN), Method::POST, &route(FOURTH), Some(&json!({ "deployId": FOURTH, "uploadedPieces": 1 })))
        .await;
    assert!(message(&no_bytes).contains("'uploadedBytes'"), "{}", short(&no_bytes.1));

    // As the admin panel sends them : sealed, each piece a form read from the memory of the channel.
    const SEALED: &str = "5e6f7a8b-sealed-upload";
    let mut channel = Channel::new(installation.port);
    let sealed_route = route(SEALED);
    let package: Vec<u8> = (0..PIECE + 77).map(|at| u8::try_from(at % 241).expect("below 241")).collect();
    for (at, bytes) in package.chunks(PIECE).enumerate() {
        let at_text = at.to_string();
        let form = form_of(&[("deployId", SEALED), ("piece", &at_text), ("pieces", "2")], Some(("package.tgz", bytes)));
        let answer = channel.ask(&sealed_route, FORM_KIND, &form).await;
        assert_eq!(answer.0, 200, "sealed piece {at} : {}", short(&answer.1));
        assert_eq!(answer.1["data"], json!({ "piece": at, "pieces": 2, "bytes": bytes.len() }));
    }
    let body = json!({ "deployId": SEALED, "uploadedPieces": 2, "uploadedBytes": package.len() }).to_string();
    let answer = channel.ask(&sealed_route, "application/json", body.as_bytes()).await;
    assert_eq!(answer.0, 200, "{}", short(&answer.1));
    let digests: Vec<String> = package.chunks(PIECE).map(am_crypto::hash::sha256_hex).collect();
    assert_eq!(answer.1["data"][0]["packageDigests"], json!(digests));

    // The whole file in one form, as a program which calls the route sends it : handed out under a key of its own, and
    // gone once the servers answered, since who sent it can not ask again for what is there.
    const WHOLE: &str = "6a7b8c9d-whole-file";
    let whole_route = route(WHOLE);
    let whole = panel.form_as(Some(TOKEN), &whole_route, &[("deployId", WHOLE)], Some(("package.tgz", &package))).await;
    assert_eq!(whole.0, 200, "{}", short(&whole.1));
    let handed_out = &whole.1["data"][0];
    assert_eq!(handed_out["packageDigests"], json!(digests), "{}", short(&whole.1));
    let key = handed_out["packageKey"].as_str().expect("the key of the pieces");
    assert!(key.starts_with("AM:temp:internal:deploy-package:"), "{key}");
    let mut redis = redis_of_the_test().await;
    let length: i64 = redis::cmd("STRLEN").arg(format!("{key}:0")).query_async(&mut redis).await.expect("a length");
    assert_eq!(length, 0, "the pieces of a form go with its answer");

    // A server of an older version in the installation can not read the pieces as they are kept : nothing starts, and the
    // message names it. Gone from the installation, the same deployment goes on : the pieces waited.
    let older = am_core::servers::Server {
        id: "older-server-of-the-test".to_owned(),
        name: "the older one".to_owned(),
        version: "3.4.0".to_owned(),
        ..am_core::servers::Server::default()
    };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("a time").as_millis();
    let now = i64::try_from(now).expect("a time");
    let info = am_core::servers::info_key(&older.id);
    let () =
        redis::cmd("SET").arg(&info).arg(older.to_json()).arg("EX").arg(60).query_async(&mut redis).await.expect("set");
    let () = redis::cmd("ZADD")
        .arg(am_core::servers::SERVERS)
        .arg(now)
        .arg(&older.id)
        .query_async(&mut redis)
        .await
        .expect("a beat of the older server");
    let package_of_first = 2 * PIECE + 1234;
    let refused = deploy(FIRST, 3, package_of_first).await;
    assert!(refused.0 != 200, "{}", short(&refused.1));
    let said = message(&refused);
    assert!(
        said.contains("the older one") && said.contains("3.4.0") && said.contains("deploy a version from NPM"),
        "{said}"
    );

    let () =
        redis::cmd("ZREM").arg(am_core::servers::SERVERS).arg(&older.id).query_async(&mut redis).await.expect("gone");
    let () = redis::cmd("DEL").arg(&info).query_async(&mut redis).await.expect("gone");
    let again = deploy(FIRST, 3, package_of_first).await;
    assert_eq!(again.0, 200, "the pieces waited : {}", short(&again.1));

    installation.end().await;
}

/// A connection to the Redis of the test.
async fn redis_of_the_test() -> redis::aio::MultiplexedConnection {
    let address = std::env::var("AM_TEST_REDIS").expect("the Redis of the test");
    let client = redis::Client::open(format!("redis://{address}")).expect("a Redis");
    client.get_multiplexed_async_connection().await.expect("a connection to Redis")
}
